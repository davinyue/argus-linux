use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env, fs,
    io::{self, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use serde_json::{Map, Value};

use crate::services::is_root;

const NOTE_MAX_CHARS: usize = 80;
const KILL_TERM_POLL_ATTEMPTS: usize = 10;
const KILL_RECHECK_ATTEMPTS: usize = 5;
const KILL_POLL_INTERVAL: Duration = Duration::from_millis(30);

const SS_CANDIDATES: [&str; 4] = ["/usr/bin/ss", "/usr/sbin/ss", "/sbin/ss", "/bin/ss"];
const KILL_CANDIDATES: [&str; 2] = ["/usr/bin/kill", "/bin/kill"];

// POSIX sh script executed via pkexec to terminate multiple processes in one elevation prompt.
// Arguments: arg0 = "argus-end", $@ = "<pid>:<start_time>..."
const END_PROCESSES_SCRIPT: &str = r#"
set -f
unset IFS
read_stat() {
    p="$1"
    [ -r "/proc/$p/stat" ] || return 1
    s=$(cat "/proc/$p/stat" 2>/dev/null) || return 1
    r=${s##*\)}
    [ "$r" != "$s" ] || return 1
    set -- $r
    [ $# -ge 20 ] || return 1
    st=$1
    shift 19
    cur=$1
    return 0
}
for spec in "$@"; do
    pid=${spec%%:*}
    exp=${spec#*:}
    case "$pid" in
        ''|*[!0-9]*)
            printf 'ERR:%s:无效的进程参数\n' "$pid"
            continue
            ;;
    esac
    case "$exp" in
        ''|*[!0-9]*)
            printf 'ERR:%s:无效的进程参数\n' "$pid"
            continue
            ;;
    esac
    if [ "$pid" -le 1 ] || [ "$pid" -eq "$$" ]; then
        printf 'ERR:%s:refused\n' "$pid"
        continue
    fi
    if ! read_stat "$pid"; then
        printf 'NOTFOUND:%s\n' "$pid"
        continue
    fi
    if [ "$st" = "Z" ] || [ "$st" = "X" ]; then
        if [ "$exp" != "0" ] && [ "$cur" != "$exp" ]; then
            printf 'STALE:%s\n' "$pid"
        else
            printf 'OK:%s\n' "$pid"
        fi
        continue
    fi
    if [ "$exp" != "0" ] && [ "$cur" != "$exp" ]; then
        printf 'STALE:%s\n' "$pid"
        continue
    fi
    [ "$exp" = "0" ] && exp="$cur"
    err=$(kill -TERM "$pid" 2>&1)
    rc=$?
    if [ "$rc" -ne 0 ]; then
        if ! read_stat "$pid" || [ "$cur" != "$exp" ] || [ "$st" = "Z" ] || [ "$st" = "X" ]; then
            printf 'OK:%s\n' "$pid"
        else
            err=$(printf '%s' "$err" | tr '\r\n' '  ')
            printf 'ERR:%s:%s\n' "$pid" "${err:-kill failed}"
        fi
        continue
    fi
    i=0
    dead=0
    while [ "$i" -lt 10 ]; do
        sleep 0.03 2>/dev/null || sleep 1
        if ! read_stat "$pid" || [ "$cur" != "$exp" ] || [ "$st" = "Z" ] || [ "$st" = "X" ]; then
            dead=1
            break
        fi
        i=$((i + 1))
    done
    if [ "$dead" -eq 1 ]; then
        printf 'OK:%s\n' "$pid"
        continue
    fi
    if ! read_stat "$pid"; then
        printf 'OK:%s\n' "$pid"
        continue
    fi
    if [ "$cur" != "$exp" ]; then
        printf 'OK:%s\n' "$pid"
        continue
    fi
    err=$(kill -KILL "$pid" 2>&1)
    rc=$?
    if [ "$rc" -ne 0 ]; then
        if ! read_stat "$pid" || [ "$cur" != "$exp" ] || [ "$st" = "Z" ] || [ "$st" = "X" ]; then
            printf 'OK:%s\n' "$pid"
        else
            err=$(printf '%s' "$err" | tr '\r\n' '  ')
            printf 'ERR:%s:%s\n' "$pid" "${err:-kill -KILL failed}"
        fi
        continue
    fi
    i=0
    dead=0
    while [ "$i" -lt 5 ]; do
        if ! read_stat "$pid" || [ "$cur" != "$exp" ] || [ "$st" = "Z" ] || [ "$st" = "X" ]; then
            dead=1
            break
        fi
        sleep 0.03 2>/dev/null || sleep 1
        i=$((i + 1))
    done
    if [ "$dead" -eq 1 ]; then
        printf 'OK:%s\n' "$pid"
    else
        printf 'ERR:%s:发送强制结束信号后进程仍在运行\n' "$pid"
    fi
done
"#;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }

    pub fn display_upper(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }

    pub fn copy_label(self, ipv6: bool) -> &'static str {
        match (self, ipv6) {
            (Self::Tcp, false) => "TCP",
            (Self::Tcp, true) => "TCPv6",
            (Self::Udp, false) => "UDP",
            (Self::Udp, true) => "UDPv6",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProtocolFilter {
    All,
    Tcp,
    Tcp6,
    Udp,
    Udp6,
}

impl ProtocolFilter {
    pub fn matches(self, protocol: Protocol, ipv6: bool) -> bool {
        match self {
            Self::All => true,
            Self::Tcp => protocol == Protocol::Tcp && !ipv6,
            Self::Tcp6 => protocol == Protocol::Tcp && ipv6,
            Self::Udp => protocol == Protocol::Udp && !ipv6,
            Self::Udp6 => protocol == Protocol::Udp && ipv6,
        }
    }

    pub fn locale_key(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Tcp => Some("tcp"),
            Self::Tcp6 => Some("tcp6"),
            Self::Udp => Some("udp"),
            Self::Udp6 => Some("udp6"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TcpState {
    Established,
    SynSent,
    SynReceived,
    FinWait1,
    FinWait2,
    TimeWait,
    Closed,
    CloseWait,
    LastAck,
    Listen,
    Closing,
}

impl TcpState {
    pub fn from_proc_hex(hex: &str) -> Option<Self> {
        match hex.trim().to_ascii_uppercase().as_str() {
            "01" => Some(Self::Established),
            "02" => Some(Self::SynSent),
            "03" | "0C" => Some(Self::SynReceived),
            "04" => Some(Self::FinWait1),
            "05" => Some(Self::FinWait2),
            "06" => Some(Self::TimeWait),
            "07" => Some(Self::Closed),
            "08" => Some(Self::CloseWait),
            "09" => Some(Self::LastAck),
            "0A" => Some(Self::Listen),
            "0B" => Some(Self::Closing),
            _ => None,
        }
    }

    pub fn locale_key(self) -> &'static str {
        match self {
            Self::Established => "established",
            Self::SynSent => "synSent",
            Self::SynReceived => "synReceived",
            Self::FinWait1 => "finWait1",
            Self::FinWait2 => "finWait2",
            Self::TimeWait => "timeWait",
            Self::Closed => "closed",
            Self::CloseWait => "closeWait",
            Self::LastAck => "lastAck",
            Self::Listen => "listen",
            Self::Closing => "closing",
        }
    }

    pub fn sort_key(self) -> &'static str {
        self.locale_key()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StateFilter {
    All,
    Listen,
    Established,
}

impl StateFilter {
    pub fn matches(self, state: Option<TcpState>) -> bool {
        match self {
            Self::All => true,
            Self::Listen => state == Some(TcpState::Listen),
            Self::Established => state == Some(TcpState::Established),
        }
    }

    pub fn locale_key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Listen => "listen",
            Self::Established => "established",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectionView {
    Apps,
    List,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionItem {
    pub protocol: Protocol,
    pub ipv6: bool,
    pub local_address: String,
    pub local_port: u16,
    pub remote_address: Option<String>,
    pub remote_port: Option<u16>,
    pub state: Option<TcpState>,
    pub pid: u32,
    pub start_time: u64,
    pub uid: u32,
    pub inode: u64,
    pub process_name: String,
    pub executable: String,
    pub is_system: bool,
    pub row_key: String,
    pub app_key: String,
    pub mark_key: Option<String>,
}

impl ConnectionItem {
    pub fn format_local_endpoint(&self) -> String {
        format_endpoint(&self.local_address, self.local_port, self.ipv6)
    }

    pub fn format_remote_endpoint(&self) -> Option<String> {
        let addr = self.remote_address.as_deref()?;
        let port = self.remote_port?;
        Some(format_endpoint(addr, port, self.ipv6))
    }

    pub fn can_close(&self) -> bool {
        self.protocol == Protocol::Tcp
            && self.state == Some(TcpState::Established)
            && self.remote_address.is_some()
            && self.remote_port.is_some()
    }

    pub fn can_end_process(&self) -> bool {
        self.pid > 1 && self.pid != std::process::id() && !self.process_name.is_empty()
    }

    pub fn icon_lookup_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        if !self.executable.is_empty() {
            let clean = self
                .executable
                .strip_suffix(" (deleted)")
                .unwrap_or(&self.executable);
            if let Some(name) = Path::new(clean).file_name().and_then(|s| s.to_str()) {
                let lower = name.to_lowercase();
                if !lower.is_empty() {
                    keys.push(lower);
                }
            }
        }
        if !self.process_name.is_empty() {
            let lower = self.process_name.to_lowercase();
            if !lower.is_empty() && !keys.contains(&lower) {
                keys.push(lower);
            }
        }
        keys
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionCounts {
    pub listen: usize,
    pub established: usize,
    pub udp: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ConnectionSnapshot {
    pub items: Vec<ConnectionItem>,
    pub counts: ConnectionCounts,
    pub loaded: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawSocket {
    pub protocol: Protocol,
    pub ipv6: bool,
    pub local_address: String,
    pub local_port: u16,
    pub remote_address: Option<String>,
    pub remote_port: Option<u16>,
    pub state: Option<TcpState>,
    pub uid: u32,
    pub inode: u64,
}

pub fn format_endpoint(addr: &str, port: u16, ipv6: bool) -> String {
    if ipv6 {
        format!("[{addr}]:{port}")
    } else {
        format!("{addr}:{port}")
    }
}

pub fn parse_proc_net_ipv4(hex: &str) -> Option<Ipv4Addr> {
    if hex.len() != 8 || !hex.is_ascii() {
        return None;
    }
    let raw = u32::from_str_radix(hex, 16).ok()?;
    Some(Ipv4Addr::from(raw.to_ne_bytes()))
}

pub fn parse_proc_net_ipv6(hex: &str) -> Option<Ipv6Addr> {
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0u8; 16];
    for (i, dst) in bytes.chunks_exact_mut(4).enumerate() {
        let word = u32::from_str_radix(&hex[i * 8..(i + 1) * 8], 16).ok()?;
        dst.copy_from_slice(&word.to_ne_bytes());
    }
    Some(Ipv6Addr::from(bytes))
}

fn parse_proc_net_endpoint(raw: &str, ipv6: bool) -> Option<(IpAddr, u16)> {
    let (addr_hex, port_hex) = raw.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let ip = if ipv6 {
        IpAddr::V6(parse_proc_net_ipv6(addr_hex)?)
    } else {
        IpAddr::V4(parse_proc_net_ipv4(addr_hex)?)
    };
    Some((ip, port))
}

pub fn parse_proc_net_table(content: &str, protocol: Protocol, ipv6: bool) -> Vec<RawSocket> {
    let mut out = Vec::new();
    for line in content.lines() {
        let mut fields = line.split_whitespace();
        let Some(sl) = fields.next() else {
            continue;
        };
        if !sl.ends_with(':') {
            continue;
        }
        let Some(local_raw) = fields.next() else {
            continue;
        };
        let Some(remote_raw) = fields.next() else {
            continue;
        };
        let Some(state_hex) = fields.next() else {
            continue;
        };
        // Skip tx_queue:rx_queue, tr:tm->when, retrnsmt to reach uid.
        let Some(uid_raw) = fields.nth(3) else {
            continue;
        };
        // Skip timeout to reach inode.
        let Some(inode_raw) = fields.nth(1) else {
            continue;
        };

        let Some((local_ip, local_port)) = parse_proc_net_endpoint(local_raw, ipv6) else {
            continue;
        };
        let Some((rem_ip, rem_port)) = parse_proc_net_endpoint(remote_raw, ipv6) else {
            continue;
        };
        let Ok(uid) = uid_raw.parse::<u32>() else {
            continue;
        };
        let Ok(inode) = inode_raw.parse::<u64>() else {
            continue;
        };

        let (state, remote_address, remote_port) = match protocol {
            Protocol::Tcp => {
                let Some(tcp_state) = TcpState::from_proc_hex(state_hex) else {
                    continue;
                };
                if tcp_state == TcpState::Listen || (rem_port == 0 && rem_ip.is_unspecified()) {
                    (Some(tcp_state), None, None)
                } else {
                    (Some(tcp_state), Some(rem_ip.to_string()), Some(rem_port))
                }
            }
            Protocol::Udp => {
                if rem_port == 0 && rem_ip.is_unspecified() {
                    (None, None, None)
                } else {
                    (None, Some(rem_ip.to_string()), Some(rem_port))
                }
            }
        };

        out.push(RawSocket {
            protocol,
            ipv6,
            local_address: local_ip.to_string(),
            local_port,
            remote_address,
            remote_port,
            state,
            uid,
            inode,
        });
    }
    out
}

pub fn parse_socket_inode(link_target: &str) -> Option<u64> {
    let trimmed = link_target.trim();
    if let Some(rest) = trimmed.strip_prefix("socket:[")
        && let Some(num) = rest.strip_suffix(']')
    {
        return num.parse().ok();
    }
    if let Some(rest) = trimmed.strip_prefix("[0000]:") {
        return rest.parse().ok();
    }
    None
}

pub fn parse_stat_comm_and_start(stat: &str) -> Option<(String, u64)> {
    let (comm, _, start) = parse_stat_details(stat)?;
    Some((comm, start))
}

fn parse_stat_details(stat: &str) -> Option<(String, char, u64)> {
    let (_, rest) = stat.split_once('(')?;
    let (name, rest) = rest.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let start = fields.nth(18)?.parse().ok()?;
    Some((name.replace(char::is_control, " "), state, start))
}

fn parse_status_real_uid(status: &str) -> Option<u32> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn current_real_uid() -> u32 {
    fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| parse_status_real_uid(&text))
        .unwrap_or(0)
}

#[derive(Clone, Debug, Default)]
struct ProcessMeta {
    comm: String,
    start_time: u64,
    uid: Option<u32>,
    executable: String,
    is_system_cgroup: bool,
}

fn read_process_meta(pid: u32) -> ProcessMeta {
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let (comm, start_time) = fs::read(proc_dir.join("stat"))
        .ok()
        .and_then(|bytes| parse_stat_comm_and_start(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default();
    let uid = fs::read_to_string(proc_dir.join("status"))
        .ok()
        .and_then(|text| parse_status_real_uid(&text));
    let executable = fs::read_link(proc_dir.join("exe"))
        .map(|p| {
            let raw = p.to_string_lossy();
            raw.strip_suffix(" (deleted)").unwrap_or(&raw).to_owned()
        })
        .unwrap_or_default();
    let is_system_cgroup = fs::read_to_string(proc_dir.join("cgroup"))
        .map(|text| {
            text.lines()
                .any(|line| line.contains("/system.slice/") || line.contains("/init.scope"))
        })
        .unwrap_or(false);

    ProcessMeta {
        comm,
        start_time,
        uid,
        executable,
        is_system_cgroup,
    }
}

fn scan_socket_inodes(target_inodes: &HashSet<u64>) -> HashMap<u64, u32> {
    let mut inode_to_pid: HashMap<u64, u32> = HashMap::new();
    if target_inodes.is_empty() {
        return inode_to_pid;
    }

    let Ok(proc_entries) = fs::read_dir("/proc") else {
        return inode_to_pid;
    };

    for entry in proc_entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(fd_entries) = fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd_entry in fd_entries.flatten() {
            let Ok(target) = fs::read_link(fd_entry.path()) else {
                continue;
            };
            let Some(inode) = parse_socket_inode(&target.to_string_lossy()) else {
                continue;
            };
            if target_inodes.contains(&inode) {
                inode_to_pid
                    .entry(inode)
                    .and_modify(|existing| *existing = (*existing).min(pid))
                    .or_insert(pid);
            }
        }
    }

    inode_to_pid
}

#[derive(Default)]
pub struct ConnectionCollector;

impl ConnectionCollector {
    pub fn new() -> Self {
        Self
    }

    pub fn collect(&mut self) -> ConnectionSnapshot {
        const TABLES: [(&str, Protocol, bool); 4] = [
            ("/proc/net/tcp", Protocol::Tcp, false),
            ("/proc/net/tcp6", Protocol::Tcp, true),
            ("/proc/net/udp", Protocol::Udp, false),
            ("/proc/net/udp6", Protocol::Udp, true),
        ];

        let mut raw_sockets = Vec::new();
        let mut read_ok_count = 0usize;
        let mut last_error: Option<String> = None;

        for (path, protocol, ipv6) in TABLES {
            match fs::read_to_string(path) {
                Ok(content) => {
                    read_ok_count += 1;
                    raw_sockets.extend(parse_proc_net_table(&content, protocol, ipv6));
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    last_error.get_or_insert_with(|| format!("无法读取 {path}：{err}"));
                }
                Err(err) => {
                    last_error = Some(format!("无法读取 {path}：{err}"));
                }
            }
        }

        if read_ok_count == 0 {
            return ConnectionSnapshot {
                items: Vec::new(),
                counts: ConnectionCounts::default(),
                loaded: true,
                error: Some(last_error.unwrap_or_else(|| "无法读取网络连接信息".to_owned())),
            };
        }

        let target_inodes: HashSet<u64> = raw_sockets
            .iter()
            .filter_map(|s| (s.inode != 0).then_some(s.inode))
            .collect();
        let inode_to_pid = scan_socket_inodes(&target_inodes);

        let hit_pids: HashSet<u32> = inode_to_pid.values().copied().collect();
        let mut proc_cache: HashMap<u32, ProcessMeta> = HashMap::with_capacity(hit_pids.len());
        for pid in hit_pids {
            proc_cache.insert(pid, read_process_meta(pid));
        }

        let mut listening_ports: HashSet<(u32, u16)> = HashSet::new();
        for raw in &raw_sockets {
            if raw.state == Some(TcpState::Listen)
                && raw.inode != 0
                && let Some(&pid) = inode_to_pid.get(&raw.inode)
            {
                listening_ports.insert((pid, raw.local_port));
            }
        }

        let current_uid = current_real_uid();
        let mut counts = ConnectionCounts::default();
        let mut items = Vec::with_capacity(raw_sockets.len());
        let mut seen_row_keys: HashSet<String> = HashSet::with_capacity(raw_sockets.len());
        let mut dup_counter = 0usize;

        for raw in raw_sockets {
            let pid = if raw.inode == 0 {
                0
            } else {
                inode_to_pid.get(&raw.inode).copied().unwrap_or(0)
            };

            let meta = if pid != 0 { proc_cache.get(&pid) } else { None };

            let process_name = meta.map(|m| m.comm.clone()).unwrap_or_default();
            let start_time = meta.map(|m| m.start_time).unwrap_or(0);
            let uid = meta.and_then(|m| m.uid).unwrap_or(raw.uid);
            let executable = meta.map(|m| m.executable.clone()).unwrap_or_default();
            let is_system_cgroup = meta.is_some_and(|m| m.is_system_cgroup);
            let is_system = pid == 0
                || pid <= 1
                || (uid < 1000 && (uid == 0 || uid != current_uid))
                || is_system_cgroup;

            let app_key = if pid == 0 {
                "|unowned".to_owned()
            } else if !executable.is_empty() {
                executable.clone()
            } else if !process_name.is_empty() {
                process_name.to_lowercase()
            } else {
                "|exited".to_owned()
            };

            let mark_key = compute_mark_key(
                pid,
                &process_name,
                raw.protocol,
                raw.local_port,
                raw.remote_address.as_deref(),
                raw.remote_port,
                listening_ports.contains(&(pid, raw.local_port)),
            );

            let row_key = assign_unique_row_key(
                &mut seen_row_keys,
                &mut dup_counter,
                raw.protocol,
                raw.ipv6,
                pid,
                &raw.local_address,
                raw.local_port,
                raw.remote_address.as_deref(),
                raw.remote_port,
                raw.inode,
            );

            if raw.protocol == Protocol::Udp {
                counts.udp += 1;
            }
            match raw.state {
                Some(TcpState::Listen) => counts.listen += 1,
                Some(TcpState::Established) => counts.established += 1,
                _ => {}
            }

            items.push(ConnectionItem {
                protocol: raw.protocol,
                ipv6: raw.ipv6,
                local_address: raw.local_address,
                local_port: raw.local_port,
                remote_address: raw.remote_address,
                remote_port: raw.remote_port,
                state: raw.state,
                pid,
                start_time,
                uid,
                inode: raw.inode,
                process_name,
                executable,
                is_system,
                row_key,
                app_key,
                mark_key,
            });
        }

        ConnectionSnapshot {
            items,
            counts,
            loaded: true,
            error: None,
        }
    }
}

fn compute_mark_key(
    pid: u32,
    process_name: &str,
    protocol: Protocol,
    local_port: u16,
    remote_address: Option<&str>,
    remote_port: Option<u16>,
    is_listening_port: bool,
) -> Option<String> {
    if pid == 0 || process_name.is_empty() {
        return None;
    }
    let proc_lower = process_name.to_lowercase();
    if remote_address.is_none() || is_listening_port {
        Some(format!(
            "{}|{}|local|{}",
            protocol.as_str(),
            proc_lower,
            local_port
        ))
    } else if let (Some(rem_addr), Some(rem_port)) = (remote_address, remote_port) {
        Some(format!(
            "{}|{}|remote|{}|{}",
            protocol.as_str(),
            proc_lower,
            rem_addr,
            rem_port
        ))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn assign_unique_row_key(
    seen_row_keys: &mut HashSet<String>,
    dup_counter: &mut usize,
    protocol: Protocol,
    ipv6: bool,
    pid: u32,
    local_address: &str,
    local_port: u16,
    remote_address: Option<&str>,
    remote_port: Option<u16>,
    inode: u64,
) -> String {
    let base_row_key = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        protocol.as_str(),
        ipv6,
        pid,
        local_address,
        local_port,
        remote_address.unwrap_or(""),
        remote_port.map(|p| p.to_string()).unwrap_or_default()
    );
    if seen_row_keys.insert(base_row_key.clone()) {
        return base_row_key;
    }
    let with_inode = format!("{base_row_key}|{inode}");
    if seen_row_keys.insert(with_inode.clone()) {
        return with_inode;
    }
    loop {
        *dup_counter += 1;
        let candidate = format!("{base_row_key}#{}", *dup_counter);
        if seen_row_keys.insert(candidate.clone()) {
            return candidate;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseConnectionError {
    Unsupported,
    AccessDenied(String),
    AuthCancelled,
    NotFound,
    NotSupportedByKernel,
    Failed(String),
}

impl CloseConnectionError {
    pub fn localized_message(
        &self,
        common: &serde_json::Value,
        connections: &serde_json::Value,
    ) -> String {
        let str_or_dash = |v: &serde_json::Value| v.as_str().unwrap_or("—").to_owned();
        match self {
            Self::Unsupported => str_or_dash(&connections["closeError"]["unsupported"]),
            Self::AccessDenied(detail) => {
                if detail.is_empty() {
                    str_or_dash(&common["errors"]["permissionDenied"])
                } else {
                    str_or_dash(&common["errors"]["permissionDeniedDetail"])
                        .replace("{detail}", detail)
                }
            }
            Self::AuthCancelled => str_or_dash(&common["errors"]["authCancelled"]),
            Self::NotFound => str_or_dash(&connections["closeError"]["notFound"]),
            Self::NotSupportedByKernel => {
                str_or_dash(&connections["closeError"]["kernelUnsupported"])
            }
            Self::Failed(detail) => {
                if detail.is_empty() {
                    str_or_dash(&connections["closeError"]["failed"])
                } else {
                    detail.clone()
                }
            }
        }
    }
}

fn parse_kill_endpoints(
    item: &ConnectionItem,
) -> Result<(IpAddr, IpAddr, u16), CloseConnectionError> {
    if !item.can_close() {
        return Err(CloseConnectionError::Unsupported);
    }
    let local_ip: IpAddr = item
        .local_address
        .parse()
        .map_err(|_| CloseConnectionError::Unsupported)?;
    let remote_str = item
        .remote_address
        .as_deref()
        .ok_or(CloseConnectionError::Unsupported)?;
    let remote_ip: IpAddr = remote_str
        .parse()
        .map_err(|_| CloseConnectionError::Unsupported)?;
    let rport = item.remote_port.ok_or(CloseConnectionError::Unsupported)?;

    match (item.ipv6, local_ip, remote_ip) {
        (false, IpAddr::V4(_), IpAddr::V4(_)) | (true, IpAddr::V6(_), IpAddr::V6(_)) => {
            Ok((local_ip, remote_ip, rport))
        }
        _ => Err(CloseConnectionError::Unsupported),
    }
}

fn build_ss_kill_args_from(
    local_ip: IpAddr,
    local_port: u16,
    remote_ip: IpAddr,
    remote_port: u16,
) -> Vec<String> {
    match (local_ip, remote_ip) {
        (IpAddr::V4(_), IpAddr::V4(_)) => vec![
            "-K".to_owned(),
            "-t".to_owned(),
            "-4".to_owned(),
            "-H".to_owned(),
            "-n".to_owned(),
            "src".to_owned(),
            local_ip.to_string(),
            "sport".to_owned(),
            "=".to_owned(),
            format!(":{local_port}"),
            "dst".to_owned(),
            remote_ip.to_string(),
            "dport".to_owned(),
            "=".to_owned(),
            format!(":{remote_port}"),
        ],
        (IpAddr::V6(_), IpAddr::V6(_)) => vec![
            "-K".to_owned(),
            "-t".to_owned(),
            "-6".to_owned(),
            "-H".to_owned(),
            "-n".to_owned(),
            "src".to_owned(),
            format!("[{local_ip}]"),
            "sport".to_owned(),
            "=".to_owned(),
            format!(":{local_port}"),
            "dst".to_owned(),
            format!("[{remote_ip}]"),
            "dport".to_owned(),
            "=".to_owned(),
            format!(":{remote_port}"),
        ],
        _ => unreachable!("parse_kill_endpoints guarantees matching IP address families"),
    }
}

#[cfg(test)]
pub fn build_ss_kill_args(item: &ConnectionItem) -> Result<Vec<String>, CloseConnectionError> {
    let (local_ip, remote_ip, rport) = parse_kill_endpoints(item)?;
    Ok(build_ss_kill_args_from(
        local_ip,
        item.local_port,
        remote_ip,
        rport,
    ))
}

fn find_binary(candidates: &[&'static str]) -> Option<&'static str> {
    candidates.iter().copied().find(|p| Path::new(p).is_file())
}

fn is_pkexec_cancelled(code: Option<i32>, lower_stderr: &str) -> bool {
    code == Some(126)
        || lower_stderr.contains("dismissed")
        || lower_stderr.contains("cancel")
        || lower_stderr.contains("authentication dialogue was closed")
}

fn is_pkexec_access_denied(code: Option<i32>, lower_stderr: &str, stderr: &str) -> bool {
    code == Some(127)
        && (lower_stderr.contains("not authorized")
            || lower_stderr.contains("authentication")
            || lower_stderr.contains("permission")
            || stderr.is_empty())
}

pub fn classify_ss_kill_output(
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
    privileged: bool,
) -> Result<(), CloseConnectionError> {
    let stderr_trimmed = stderr.trim();
    let lower = stderr_trimmed.to_lowercase();

    if privileged && is_pkexec_cancelled(code, &lower) {
        return Err(CloseConnectionError::AuthCancelled);
    }

    if privileged && is_pkexec_access_denied(code, &lower, stderr_trimmed) {
        return Err(CloseConnectionError::AccessDenied(
            stderr_trimmed.to_owned(),
        ));
    }

    if lower.contains("operation not supported")
        || lower.contains("not supported")
        || lower.contains("eopnotsupp")
    {
        return Err(CloseConnectionError::NotSupportedByKernel);
    }

    if lower.contains("operation not permitted")
        || lower.contains("permission denied")
        || lower.contains("not authorized")
        || lower.contains("access denied")
        || lower.contains("interactive authentication required")
    {
        return Err(CloseConnectionError::AccessDenied(
            stderr_trimmed.to_owned(),
        ));
    }

    if code == Some(0) {
        if !stdout.trim().is_empty() {
            return Ok(());
        }
        if !stderr_trimmed.is_empty() {
            return Err(CloseConnectionError::Failed(stderr_trimmed.to_owned()));
        }
        return Err(CloseConnectionError::NotFound);
    }

    if stderr_trimmed.is_empty() {
        let detail = code.map_or_else(
            || "命令执行失败".to_owned(),
            |c| format!("命令执行失败：退出码 {c}"),
        );
        Err(CloseConnectionError::Failed(detail))
    } else {
        Err(CloseConnectionError::Failed(stderr_trimmed.to_owned()))
    }
}

pub fn close_connection(item: &ConnectionItem) -> Result<(), CloseConnectionError> {
    let (local_ip, remote_ip, remote_port) = parse_kill_endpoints(item)?;
    let args = build_ss_kill_args_from(local_ip, item.local_port, remote_ip, remote_port);
    let privileged = !is_root();
    if privileged {
        let local_str = local_ip.to_string();
        let remote_str = remote_ip.to_string();
        if let Some(res) = crate::privileged::try_close_connection(
            item.ipv6,
            &local_str,
            item.local_port,
            &remote_str,
            remote_port,
        ) {
            return res;
        }
    }

    let ss_bin = find_binary(&SS_CANDIDATES)
        .ok_or_else(|| CloseConnectionError::Failed("未找到 ss 工具，无法断开连接".to_owned()))?;

    let mut cmd = if privileged {
        let mut c = Command::new("/usr/bin/pkexec");
        c.arg(ss_bin);
        c.args(&args);
        c
    } else {
        let mut c = Command::new(ss_bin);
        c.args(&args);
        c
    };

    let output = cmd
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| CloseConnectionError::Failed(format!("无法执行命令：{e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    classify_ss_kill_output(output.status.code(), &stdout, &stderr, privileged)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndProcessTarget {
    pub pid: u32,
    pub start_time: u64,
    pub name: String,
    pub uid: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndProcessError {
    Refused,
    StaleProcess,
    NotFound,
    AccessDenied(String),
    AuthCancelled,
    Failed(String),
}

impl EndProcessError {
    pub fn localized_message(
        &self,
        common: &serde_json::Value,
        actions: &serde_json::Value,
    ) -> String {
        let str_or_dash = |v: &serde_json::Value| v.as_str().unwrap_or("—").to_owned();
        match self {
            Self::Refused => str_or_dash(&actions["endError"]["refused"]),
            Self::StaleProcess => str_or_dash(&actions["endError"]["stale"]),
            Self::NotFound => str_or_dash(&actions["endError"]["notFound"]),
            Self::AccessDenied(detail) => {
                if detail.is_empty() {
                    str_or_dash(&common["errors"]["permissionDenied"])
                } else {
                    str_or_dash(&common["errors"]["permissionDeniedDetail"])
                        .replace("{detail}", detail)
                }
            }
            Self::AuthCancelled => str_or_dash(&common["errors"]["authCancelled"]),
            Self::Failed(detail) => {
                if detail.is_empty() {
                    str_or_dash(&actions["endError"]["failed"])
                } else {
                    detail.clone()
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndProcessReport {
    pub ended: usize,
    pub failed: usize,
    pub first_error: Option<EndProcessError>,
}

enum ProcessProbe {
    Alive { start_time: u64 },
    DeadOrExited,
}

fn probe_process(pid: u32) -> Result<ProcessProbe, EndProcessError> {
    let stat_path = format!("/proc/{pid}/stat");
    let bytes = match fs::read(&stat_path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(ProcessProbe::DeadOrExited);
        }
        Err(err) => {
            return Err(EndProcessError::Failed(format!("读取进程信息失败：{err}")));
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let Some((_, state, start_time)) = parse_stat_details(&text) else {
        return Ok(ProcessProbe::DeadOrExited);
    };
    if state == 'Z' || state == 'X' {
        return Ok(ProcessProbe::DeadOrExited);
    }
    Ok(ProcessProbe::Alive { start_time })
}

fn verify_target_before_kill(target: &EndProcessTarget) -> Result<u64, EndProcessError> {
    if target.pid <= 1 || target.pid == std::process::id() {
        return Err(EndProcessError::Refused);
    }
    let stat_path = format!("/proc/{}/stat", target.pid);
    let bytes = match fs::read(&stat_path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(EndProcessError::NotFound);
        }
        Err(err) => {
            return Err(EndProcessError::Failed(format!("读取进程信息失败：{err}")));
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    let Some((_, state, current_start)) = parse_stat_details(&text) else {
        return Err(EndProcessError::NotFound);
    };
    if target.start_time != 0 && current_start != target.start_time {
        return Err(EndProcessError::StaleProcess);
    }
    if state == 'Z' || state == 'X' {
        return Err(EndProcessError::NotFound);
    }
    Ok(if target.start_time != 0 {
        target.start_time
    } else {
        current_start
    })
}

fn is_process_gone_or_reused(pid: u32, expected_start: u64) -> Result<bool, EndProcessError> {
    match probe_process(pid)? {
        ProcessProbe::DeadOrExited => Ok(true),
        ProcessProbe::Alive { start_time } => Ok(start_time != expected_start),
    }
}

fn run_kill_signal(kill_bin: &str, signal: &str, pid: u32) -> Result<(), (bool, String)> {
    let pid_arg = pid.to_string();
    let output = Command::new(kill_bin)
        .args([signal, "--", &pid_arg])
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| (false, format!("无法执行 kill 命令：{e}")))?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let lower = stderr.to_lowercase();
    let perm_denied = lower.contains("operation not permitted")
        || lower.contains("permission denied")
        || lower.contains("not permitted");
    let detail = if stderr.is_empty() {
        format!("kill 命令执行失败：{}", output.status)
    } else {
        stderr
    };
    Err((perm_denied, detail))
}

fn end_process_unprivileged(pid: u32, expected_start: u64) -> Result<(), EndProcessError> {
    let kill_bin = find_binary(&KILL_CANDIDATES)
        .ok_or_else(|| EndProcessError::Failed("未找到 kill 工具".to_owned()))?;

    if let Err((perm_denied, detail)) = run_kill_signal(kill_bin, "-TERM", pid) {
        if is_process_gone_or_reused(pid, expected_start)? {
            return Ok(());
        }
        if perm_denied {
            return Err(EndProcessError::AccessDenied(detail));
        }
        return Err(EndProcessError::Failed(detail));
    }

    for _ in 0..KILL_TERM_POLL_ATTEMPTS {
        thread::sleep(KILL_POLL_INTERVAL);
        if is_process_gone_or_reused(pid, expected_start)? {
            return Ok(());
        }
    }

    match probe_process(pid)? {
        ProcessProbe::DeadOrExited => return Ok(()),
        ProcessProbe::Alive { start_time } if start_time != expected_start => {
            return Ok(());
        }
        ProcessProbe::Alive { .. } => {}
    }

    if let Err((perm_denied, detail)) = run_kill_signal(kill_bin, "-KILL", pid) {
        if is_process_gone_or_reused(pid, expected_start)? {
            return Ok(());
        }
        if perm_denied {
            return Err(EndProcessError::AccessDenied(detail));
        }
        return Err(EndProcessError::Failed(detail));
    }

    for i in 0..KILL_RECHECK_ATTEMPTS {
        if is_process_gone_or_reused(pid, expected_start)? {
            return Ok(());
        }
        if i + 1 < KILL_RECHECK_ATTEMPTS {
            thread::sleep(KILL_POLL_INTERVAL);
        }
    }

    Err(EndProcessError::Failed(
        "发送强制结束信号后进程仍在运行".to_owned(),
    ))
}

fn parse_end_script_output(stdout: &str) -> HashMap<u32, Result<(), EndProcessError>> {
    let mut results = HashMap::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(pid_str) = trimmed.strip_prefix("OK:") {
            if let Ok(pid) = pid_str.parse::<u32>() {
                results.insert(pid, Ok(()));
            }
        } else if let Some(pid_str) = trimmed.strip_prefix("NOTFOUND:") {
            if let Ok(pid) = pid_str.parse::<u32>() {
                results.insert(pid, Err(EndProcessError::NotFound));
            }
        } else if let Some(pid_str) = trimmed.strip_prefix("STALE:") {
            if let Ok(pid) = pid_str.parse::<u32>() {
                results.insert(pid, Err(EndProcessError::StaleProcess));
            }
        } else if let Some(rest) = trimmed.strip_prefix("ERR:")
            && let Some((pid_str, reason)) = rest.split_once(':')
            && let Ok(pid) = pid_str.parse::<u32>()
        {
            let lower = reason.to_lowercase();
            let err = if reason == "refused" {
                EndProcessError::Refused
            } else if lower.contains("operation not permitted")
                || lower.contains("permission denied")
                || lower.contains("not permitted")
            {
                EndProcessError::AccessDenied(reason.to_owned())
            } else {
                EndProcessError::Failed(reason.to_owned())
            };
            results.insert(pid, Err(err));
        }
    }
    results
}

fn run_privileged_end_processes(
    specs: &[(u32, u64)],
) -> Result<HashMap<u32, Result<(), EndProcessError>>, EndProcessError> {
    if specs.is_empty() {
        return Ok(HashMap::new());
    }

    if !is_root()
        && let Some(res) = crate::privileged::try_end_processes(specs)
    {
        return res.map(|items| {
            items
                .into_iter()
                .map(|item| {
                    let mapped = match item.outcome {
                        crate::privileged_proto::EndProcessOutcome::Ok => Ok(()),
                        crate::privileged_proto::EndProcessOutcome::NotFound => {
                            Err(EndProcessError::NotFound)
                        }
                        crate::privileged_proto::EndProcessOutcome::Stale => {
                            Err(EndProcessError::StaleProcess)
                        }
                        crate::privileged_proto::EndProcessOutcome::Refused => {
                            Err(EndProcessError::Refused)
                        }
                        crate::privileged_proto::EndProcessOutcome::Error => {
                            Err(EndProcessError::Failed(
                                item.message.unwrap_or_else(|| "结束进程失败".to_owned()),
                            ))
                        }
                    };
                    (item.pid, mapped)
                })
                .collect()
        });
    }

    let args: Vec<String> = specs
        .iter()
        .map(|(pid, start)| format!("{pid}:{start}"))
        .collect();

    let mut cmd = if is_root() {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", END_PROCESSES_SCRIPT, "argus-end"]);
        c.args(&args);
        c
    } else {
        let mut c = Command::new("/usr/bin/pkexec");
        c.args(["/bin/sh", "-c", END_PROCESSES_SCRIPT, "argus-end"]);
        c.args(&args);
        c
    };

    let output = cmd
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| EndProcessError::Failed(format!("无法执行授权命令：{e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed = parse_end_script_output(&stdout);

    if output.status.success() {
        return Ok(parsed);
    }

    let code = output.status.code();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let lower = stderr.to_lowercase();

    if !is_root() && is_pkexec_cancelled(code, &lower) {
        return Err(EndProcessError::AuthCancelled);
    }

    if !is_root() && is_pkexec_access_denied(code, &lower, &stderr) {
        return Err(EndProcessError::AccessDenied(stderr));
    }

    if lower.contains("not authorized")
        || lower.contains("access denied")
        || lower.contains("permission denied")
        || lower.contains("interactive authentication required")
    {
        return Err(EndProcessError::AccessDenied(stderr));
    }

    if !parsed.is_empty() {
        return Ok(parsed);
    }

    if stderr.is_empty() {
        Err(EndProcessError::Failed(format!(
            "命令执行失败：{}",
            output.status
        )))
    } else {
        Err(EndProcessError::Failed(stderr))
    }
}

pub fn end_process(target: &EndProcessTarget) -> Result<(), EndProcessError> {
    let expected_start = verify_target_before_kill(target)?;
    let current_uid = current_real_uid();

    if is_root() || target.uid == current_uid {
        match end_process_unprivileged(target.pid, expected_start) {
            Ok(()) => return Ok(()),
            Err(EndProcessError::AccessDenied(_)) if !is_root() => {}
            Err(err) => return Err(err),
        }
    }

    let results = run_privileged_end_processes(&[(target.pid, expected_start)])?;
    results
        .get(&target.pid)
        .cloned()
        .unwrap_or_else(|| Err(EndProcessError::Failed("未返回进程结束状态".to_owned())))
}

pub fn end_processes(targets: &[EndProcessTarget]) -> EndProcessReport {
    let mut report = EndProcessReport {
        ended: 0,
        failed: 0,
        first_error: None,
    };
    if targets.is_empty() {
        return report;
    }

    let current_uid = current_real_uid();
    let root = is_root();
    let mut seen_pids: HashSet<u32> = HashSet::new();
    let mut privileged_queue: Vec<(u32, u64)> = Vec::new();
    let mut queued_pids: HashSet<u32> = HashSet::new();

    for target in targets {
        if !seen_pids.insert(target.pid) {
            continue;
        }
        let expected_start = match verify_target_before_kill(target) {
            Ok(s) => s,
            Err(err) => {
                report.failed += 1;
                if report.first_error.is_none() {
                    report.first_error = Some(err);
                }
                continue;
            }
        };

        if root || target.uid == current_uid {
            match end_process_unprivileged(target.pid, expected_start) {
                Ok(()) => {
                    report.ended += 1;
                }
                Err(EndProcessError::AccessDenied(_)) if !root => {
                    if queued_pids.insert(target.pid) {
                        privileged_queue.push((target.pid, expected_start));
                    }
                }
                Err(err) => {
                    report.failed += 1;
                    if report.first_error.is_none() {
                        report.first_error = Some(err);
                    }
                }
            }
        } else if queued_pids.insert(target.pid) {
            privileged_queue.push((target.pid, expected_start));
        }
    }

    if privileged_queue.is_empty() {
        return report;
    }

    match run_privileged_end_processes(&privileged_queue) {
        Ok(results) => {
            for (pid, _) in privileged_queue {
                match results.get(&pid) {
                    Some(Ok(())) => report.ended += 1,
                    Some(Err(err)) => {
                        report.failed += 1;
                        if report.first_error.is_none() {
                            report.first_error = Some(err.clone());
                        }
                    }
                    None => {
                        report.failed += 1;
                        if report.first_error.is_none() {
                            report.first_error =
                                Some(EndProcessError::Failed("未返回进程结束状态".to_owned()));
                        }
                    }
                }
            }
        }
        Err(err) => {
            report.failed += privileged_queue.len();
            if report.first_error.is_none() {
                report.first_error = Some(err);
            }
        }
    }

    report
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ConnectionMark {
    pinned: bool,
    note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ConnectionMarks {
    path: PathBuf,
    entries: BTreeMap<String, ConnectionMark>,
    load_failed: bool,
    rev: u64,
}

impl ConnectionMarks {
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn normalize_note(raw: &str) -> Option<String> {
        let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            return None;
        }
        let truncated: String = collapsed.chars().take(NOTE_MAX_CHARS).collect();
        let trimmed = truncated.trim_end().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    pub fn default_path() -> PathBuf {
        if let Some(dir) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(dir)
                .join("argus")
                .join("connection_marks.json");
        }
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".config")
                .join("argus")
                .join("connection_marks.json");
        }
        PathBuf::from(".config/argus/connection_marks.json")
    }

    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    pub fn load_from(path: PathBuf) -> Self {
        let mut entries = BTreeMap::new();
        let mut load_failed = false;

        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => {
                    for (key, value) in map {
                        let Some(obj) = value.as_object() else {
                            continue;
                        };
                        let pinned = obj.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                        let note = obj
                            .get("note")
                            .and_then(Value::as_str)
                            .and_then(Self::normalize_note);
                        if pinned || note.is_some() {
                            entries.insert(key, ConnectionMark { pinned, note });
                        }
                    }
                }
                Ok(_) | Err(_) => {
                    load_failed = true;
                }
            },
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                load_failed = true;
            }
            Err(_) => {}
        }

        Self {
            path,
            entries,
            load_failed,
            rev: 0,
        }
    }

    fn save(&self) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有连接标记文件，已取消覆盖保存".to_owned());
        }

        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
        }

        let mut root = Map::new();
        for (key, mark) in &self.entries {
            if !mark.pinned && mark.note.is_none() {
                continue;
            }
            let mut obj = Map::new();
            obj.insert("pinned".to_owned(), Value::Bool(mark.pinned));
            if let Some(note) = &mark.note {
                obj.insert("note".to_owned(), Value::String(note.clone()));
            }
            root.insert(key.clone(), Value::Object(obj));
        }

        let mut json = serde_json::to_string_pretty(&Value::Object(root))
            .map_err(|e| format!("序列化连接标记失败：{e}"))?;
        json.push('\n');

        let file_name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("connection_marks.json");

        let mut created = None;
        for _ in 0..16 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_name = format!(".{file_name}.tmp.{}.{seq}", std::process::id());
            let candidate = self.path.with_file_name(tmp_name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate)
            {
                Ok(file) => {
                    created = Some((candidate, file));
                    break;
                }
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(format!("创建临时文件失败：{err}")),
            }
        }

        let (tmp_path, mut file) =
            created.ok_or_else(|| "无法创建临时文件保存连接标记".to_owned())?;

        let write_result = (|| -> io::Result<()> {
            file.write_all(json.as_bytes())?;
            file.flush()?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("写入连接标记失败：{err}"));
        }

        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("替换连接标记文件失败：{err}"));
        }

        Ok(())
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        self.entries.get(key).is_some_and(|mark| mark.pinned)
    }

    pub fn note(&self, key: &str) -> Option<&str> {
        self.entries.get(key).and_then(|mark| mark.note.as_deref())
    }

    pub fn toggle_pin(&mut self, key: &str) -> Result<bool, String> {
        if self.load_failed {
            return Err("无法读取原有连接标记文件，已取消覆盖保存".to_owned());
        }
        let prev = self.entries.get(key).cloned();
        let entry = self.entries.entry(key.to_owned()).or_default();
        entry.pinned = !entry.pinned;
        let new_state = entry.pinned;
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(key);
        }
        if let Err(err) = self.save() {
            if let Some(old) = prev {
                self.entries.insert(key.to_owned(), old);
            } else {
                self.entries.remove(key);
            }
            return Err(err);
        }
        self.rev += 1;
        Ok(new_state)
    }

    pub fn set_note(&mut self, key: &str, raw: &str) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有连接标记文件，已取消覆盖保存".to_owned());
        }
        let prev = self.entries.get(key).cloned();
        let normalized = Self::normalize_note(raw);
        let entry = self.entries.entry(key.to_owned()).or_default();
        entry.note = normalized;
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(key);
        }
        if let Err(err) = self.save() {
            if let Some(old) = prev {
                self.entries.insert(key.to_owned(), old);
            } else {
                self.entries.remove(key);
            }
            return Err(err);
        }
        self.rev += 1;
        Ok(())
    }

    pub fn remove_note(&mut self, key: &str) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有连接标记文件，已取消覆盖保存".to_owned());
        }
        if let Some(entry) = self.entries.get_mut(key) {
            if entry.note.is_none() {
                return Ok(());
            }
            let prev = Some(entry.clone());
            entry.note = None;
            if !entry.pinned {
                self.entries.remove(key);
            }
            if let Err(err) = self.save() {
                if let Some(old) = prev {
                    self.entries.insert(key.to_owned(), old);
                }
                return Err(err);
            }
            self.rev += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "argus-connections-test-{prefix}-{}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn sample_item() -> ConnectionItem {
        ConnectionItem {
            protocol: Protocol::Tcp,
            ipv6: false,
            local_address: "127.0.0.1".to_owned(),
            local_port: 45678,
            remote_address: Some("198.51.100.10".to_owned()),
            remote_port: Some(443),
            state: Some(TcpState::Established),
            pid: 4242,
            start_time: 123456,
            uid: 1000,
            inode: 98765,
            process_name: "Firefox".to_owned(),
            executable: "/usr/lib/firefox/firefox-bin (deleted)".to_owned(),
            is_system: false,
            row_key: "tcp|false|4242|127.0.0.1|45678|198.51.100.10|443".to_owned(),
            app_key: "/usr/lib/firefox/firefox-bin".to_owned(),
            mark_key: Some("tcp|firefox|remote|198.51.100.10|443".to_owned()),
        }
    }

    #[test]
    fn protocol_and_filters_behave_correctly() {
        assert_eq!(Protocol::Tcp.as_str(), "tcp");
        assert_eq!(Protocol::Udp.as_str(), "udp");
        assert_eq!(Protocol::Tcp.display_upper(), "TCP");
        assert_eq!(Protocol::Udp.display_upper(), "UDP");
        assert_eq!(Protocol::Tcp.copy_label(false), "TCP");
        assert_eq!(Protocol::Tcp.copy_label(true), "TCPv6");
        assert_eq!(Protocol::Udp.copy_label(false), "UDP");
        assert_eq!(Protocol::Udp.copy_label(true), "UDPv6");

        assert!(ProtocolFilter::All.matches(Protocol::Tcp, false));
        assert!(ProtocolFilter::All.matches(Protocol::Udp, true));
        assert!(ProtocolFilter::Tcp.matches(Protocol::Tcp, false));
        assert!(!ProtocolFilter::Tcp.matches(Protocol::Tcp, true));
        assert!(ProtocolFilter::Tcp6.matches(Protocol::Tcp, true));
        assert!(ProtocolFilter::Udp.matches(Protocol::Udp, false));
        assert!(ProtocolFilter::Udp6.matches(Protocol::Udp, true));
        assert_eq!(ProtocolFilter::All.locale_key(), None);
        assert_eq!(ProtocolFilter::Tcp.locale_key(), Some("tcp"));
        assert_eq!(ProtocolFilter::Tcp6.locale_key(), Some("tcp6"));
        assert_eq!(ProtocolFilter::Udp.locale_key(), Some("udp"));
        assert_eq!(ProtocolFilter::Udp6.locale_key(), Some("udp6"));

        assert!(StateFilter::All.matches(None));
        assert!(StateFilter::All.matches(Some(TcpState::Listen)));
        assert!(StateFilter::Listen.matches(Some(TcpState::Listen)));
        assert!(!StateFilter::Listen.matches(Some(TcpState::Established)));
        assert!(StateFilter::Established.matches(Some(TcpState::Established)));
        assert!(!StateFilter::Established.matches(None));
        assert_eq!(StateFilter::All.locale_key(), "all");
        assert_eq!(StateFilter::Listen.locale_key(), "listen");
        assert_eq!(StateFilter::Established.locale_key(), "established");
    }

    #[test]
    fn tcp_state_hex_and_keys() {
        let cases = [
            ("01", TcpState::Established, "established"),
            ("02", TcpState::SynSent, "synSent"),
            ("03", TcpState::SynReceived, "synReceived"),
            ("0c", TcpState::SynReceived, "synReceived"),
            ("0C", TcpState::SynReceived, "synReceived"),
            ("04", TcpState::FinWait1, "finWait1"),
            ("05", TcpState::FinWait2, "finWait2"),
            ("06", TcpState::TimeWait, "timeWait"),
            ("07", TcpState::Closed, "closed"),
            ("08", TcpState::CloseWait, "closeWait"),
            ("09", TcpState::LastAck, "lastAck"),
            ("0a", TcpState::Listen, "listen"),
            ("0A", TcpState::Listen, "listen"),
            ("0b", TcpState::Closing, "closing"),
            ("0B", TcpState::Closing, "closing"),
        ];
        for (hex, expected, key) in cases {
            let parsed = TcpState::from_proc_hex(hex).expect("valid tcp state");
            assert_eq!(parsed, expected);
            assert_eq!(parsed.locale_key(), key);
            assert_eq!(parsed.sort_key(), key);
        }
        assert_eq!(TcpState::from_proc_hex("FF"), None);
        assert_eq!(TcpState::from_proc_hex(""), None);
    }

    #[test]
    fn parse_proc_net_addresses() {
        // Test against host endianness by encoding known octets via u32::from_ne_bytes.
        let v4_hex = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
        assert_eq!(
            parse_proc_net_ipv4(&v4_hex),
            Some(Ipv4Addr::new(127, 0, 0, 1))
        );
        let lan_hex = format!("{:08X}", u32::from_ne_bytes([192, 0, 2, 15]));
        assert_eq!(
            parse_proc_net_ipv4(&lan_hex),
            Some(Ipv4Addr::new(192, 0, 2, 15))
        );
        assert_eq!(parse_proc_net_ipv4("1234"), None);
        assert_eq!(parse_proc_net_ipv4("ZZZZZZZZ"), None);

        let v6_bytes: [u8; 16] = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
        let mut v6_hex = String::new();
        for chunk in v6_bytes.chunks_exact(4) {
            let word = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            v6_hex.push_str(&format!("{word:08X}"));
        }
        assert_eq!(parse_proc_net_ipv6(&v6_hex), Some(Ipv6Addr::from(v6_bytes)));
        assert_eq!(parse_proc_net_ipv6("0000"), None);
    }

    #[test]
    fn parse_proc_net_tables_and_remote_rules() {
        let local_v4 = format!("{:08X}", u32::from_ne_bytes([127, 0, 0, 1]));
        let remote_v4 = format!("{:08X}", u32::from_ne_bytes([198, 51, 100, 10]));
        let unspec_v4 = "00000000";

        let tcp_table = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
               0: {local_v4}:0050 {remote_v4}:01BB 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 00000000 100 0 0 10 0\n\
               1: {local_v4}:A000 {remote_v4}:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 222 1 00000000 100 0 0 10 0\n\
               2: {local_v4}:A001 {unspec_v4}:0000 07 00000000:00000000 00:00000000 00000000     0        0 0 1 00000000 100 0 0 10 0\n"
        );
        let tcp_rows = parse_proc_net_table(&tcp_table, Protocol::Tcp, false);
        assert_eq!(tcp_rows.len(), 3);
        // Listen clears remote even if non-zero bytes were present.
        assert_eq!(tcp_rows[0].state, Some(TcpState::Listen));
        assert_eq!(tcp_rows[0].remote_address, None);
        assert_eq!(tcp_rows[0].remote_port, None);
        assert_eq!(tcp_rows[0].local_port, 80);
        // Established preserves remote.
        assert_eq!(tcp_rows[1].state, Some(TcpState::Established));
        assert_eq!(tcp_rows[1].remote_address.as_deref(), Some("198.51.100.10"));
        assert_eq!(tcp_rows[1].remote_port, Some(443));
        // Unspecified remote 0.0.0.0:0 maps to None.
        assert_eq!(tcp_rows[2].state, Some(TcpState::Closed));
        assert_eq!(tcp_rows[2].remote_address, None);
        assert_eq!(tcp_rows[2].remote_port, None);

        let udp_table = format!(
            "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n\
               0: {local_v4}:14E9 {unspec_v4}:0000 07 00000000:00000000 00:00000000 00000000  1000        0 333 2 00000000 0\n\
               1: {local_v4}:B000 {remote_v4}:0035 01 00000000:00000000 00:00000000 00000000  1000        0 444 2 00000000 0\n"
        );
        let udp_rows = parse_proc_net_table(&udp_table, Protocol::Udp, false);
        assert_eq!(udp_rows.len(), 2);
        assert_eq!(udp_rows[0].state, None);
        assert_eq!(udp_rows[0].remote_address, None);
        assert_eq!(udp_rows[0].remote_port, None);
        assert_eq!(udp_rows[1].state, None);
        assert_eq!(udp_rows[1].remote_address.as_deref(), Some("198.51.100.10"));
        assert_eq!(udp_rows[1].remote_port, Some(53));
    }

    #[test]
    fn parse_socket_inode_and_stat() {
        assert_eq!(parse_socket_inode("socket:[12345]"), Some(12345));
        assert_eq!(parse_socket_inode("[0000]:67890"), Some(67890));
        assert_eq!(parse_socket_inode("pipe:[12345]"), None);
        assert_eq!(parse_socket_inode("/dev/null"), None);

        let stat =
            "42 (Web ) Content\nWorker) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 0";
        assert_eq!(
            parse_stat_comm_and_start(stat),
            Some(("Web ) Content Worker".to_owned(), 987654))
        );
        assert_eq!(parse_stat_comm_and_start("42 (short) S 1 2"), None);
    }

    #[test]
    fn connection_item_helpers_and_ss_args() {
        let mut item = sample_item();
        assert_eq!(item.format_local_endpoint(), "127.0.0.1:45678");
        assert_eq!(
            item.format_remote_endpoint().as_deref(),
            Some("198.51.100.10:443")
        );
        assert!(item.can_close());
        assert!(item.can_end_process());
        assert_eq!(
            item.icon_lookup_keys(),
            vec!["firefox-bin".to_owned(), "firefox".to_owned()]
        );

        item.executable = "/usr/bin/firefox".to_owned();
        assert_eq!(item.icon_lookup_keys(), vec!["firefox".to_owned()]);

        let v4_args = build_ss_kill_args(&item).expect("v4 ss args");
        assert_eq!(
            v4_args,
            vec![
                "-K",
                "-t",
                "-4",
                "-H",
                "-n",
                "src",
                "127.0.0.1",
                "sport",
                "=",
                ":45678",
                "dst",
                "198.51.100.10",
                "dport",
                "=",
                ":443"
            ]
        );

        let mut v6_item = item.clone();
        v6_item.ipv6 = true;
        v6_item.local_address = "::1".to_owned();
        v6_item.remote_address = Some("2001:db8::1".to_owned());
        assert_eq!(v6_item.format_local_endpoint(), "[::1]:45678");
        assert_eq!(
            v6_item.format_remote_endpoint().as_deref(),
            Some("[2001:db8::1]:443")
        );
        let v6_args = build_ss_kill_args(&v6_item).expect("v6 ss args");
        assert_eq!(
            v6_args,
            vec![
                "-K",
                "-t",
                "-6",
                "-H",
                "-n",
                "src",
                "[::1]",
                "sport",
                "=",
                ":45678",
                "dst",
                "[2001:db8::1]",
                "dport",
                "=",
                ":443"
            ]
        );

        let mut listen_item = item.clone();
        listen_item.state = Some(TcpState::Listen);
        listen_item.remote_address = None;
        listen_item.remote_port = None;
        assert!(!listen_item.can_close());
        assert_eq!(
            build_ss_kill_args(&listen_item),
            Err(CloseConnectionError::Unsupported)
        );

        let mut self_item = item;
        self_item.pid = std::process::id();
        assert!(!self_item.can_end_process());
        self_item.pid = 1;
        assert!(!self_item.can_end_process());
    }

    #[test]
    fn live_collector_finds_test_tcp_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();

        let mut collector = ConnectionCollector::new();
        let snap = collector.collect();
        assert!(snap.loaded);
        assert!(snap.error.is_none(), "unexpected error: {:?}", snap.error);

        let self_pid = std::process::id();
        let found = snap.items.iter().find(|item| {
            item.protocol == Protocol::Tcp
                && !item.ipv6
                && item.local_port == port
                && item.state == Some(TcpState::Listen)
                && item.pid == self_pid
        });
        assert!(found.is_some(), "expected listener on port {port}");

        // Verify all row_keys in the snapshot are strictly unique.
        let unique_keys: HashSet<&str> = snap.items.iter().map(|i| i.row_key.as_str()).collect();
        assert_eq!(unique_keys.len(), snap.items.len());
        drop(listener);
    }

    #[test]
    fn end_process_refuses_protected_and_detects_stale() {
        let self_target = EndProcessTarget {
            pid: std::process::id(),
            start_time: 0,
            name: "self".to_owned(),
            uid: current_real_uid(),
        };
        assert_eq!(end_process(&self_target), Err(EndProcessError::Refused));

        let init_target = EndProcessTarget {
            pid: 1,
            start_time: 0,
            name: "init".to_owned(),
            uid: 0,
        };
        assert_eq!(end_process(&init_target), Err(EndProcessError::Refused));

        let mut child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        let stat_text = fs::read_to_string(format!("/proc/{pid}/stat")).expect("read child stat");
        let (_, real_start) = parse_stat_comm_and_start(&stat_text).expect("parse child stat");

        let stale_target = EndProcessTarget {
            pid,
            start_time: real_start.saturating_add(1),
            name: "sleep".to_owned(),
            uid: current_real_uid(),
        };
        assert_eq!(
            end_process(&stale_target),
            Err(EndProcessError::StaleProcess)
        );

        let valid_target = EndProcessTarget {
            pid,
            start_time: real_start,
            name: "sleep".to_owned(),
            uid: current_real_uid(),
        };
        assert_eq!(end_process(&valid_target), Ok(()));
        let status = child.wait().expect("wait terminated child");
        assert!(!status.success());

        // Already exited process should now report NotFound.
        assert_eq!(end_process(&valid_target), Err(EndProcessError::NotFound));
    }

    #[test]
    fn end_process_falls_back_to_sigkill_when_sigterm_ignored() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; while true; do sleep 1; done"])
            .spawn()
            .expect("spawn term-ignoring process");
        let pid = child.id();
        thread::sleep(Duration::from_millis(50));
        let stat_text = fs::read_to_string(format!("/proc/{pid}/stat")).expect("read child stat");
        let (_, real_start) = parse_stat_comm_and_start(&stat_text).expect("parse child stat");

        let target = EndProcessTarget {
            pid,
            start_time: real_start,
            name: "sh".to_owned(),
            uid: current_real_uid(),
        };
        assert_eq!(end_process(&target), Ok(()));
        let status = child.wait().expect("wait killed child");
        assert!(!status.success());
    }

    #[test]
    fn embedded_end_processes_script_validates_start_time_and_batch() {
        let mut child_ok = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep ok");
        let mut child_stale = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep stale");

        let pid_ok = child_ok.id();
        let pid_stale = child_stale.id();
        let start_ok = parse_stat_comm_and_start(
            &fs::read_to_string(format!("/proc/{pid_ok}/stat")).expect("stat ok"),
        )
        .expect("parsed ok")
        .1;
        let start_stale = parse_stat_comm_and_start(
            &fs::read_to_string(format!("/proc/{pid_stale}/stat")).expect("stat stale"),
        )
        .expect("parsed stale")
        .1;

        let output = Command::new("/bin/sh")
            .args([
                "-c",
                END_PROCESSES_SCRIPT,
                "argus-end",
                &format!("{pid_ok}:{start_ok}"),
                &format!("{pid_stale}:{}", start_stale.saturating_add(99)),
                "1:0",
                "99999999:1",
            ])
            .output()
            .expect("run embedded script");
        assert!(output.status.success());

        let stdout = String::from_utf8_lossy(&output.stdout);
        let parsed = parse_end_script_output(&stdout);
        assert_eq!(parsed.get(&pid_ok), Some(&Ok(())));
        assert_eq!(
            parsed.get(&pid_stale),
            Some(&Err(EndProcessError::StaleProcess))
        );
        assert_eq!(parsed.get(&1), Some(&Err(EndProcessError::Refused)));
        assert_eq!(parsed.get(&99999999), Some(&Err(EndProcessError::NotFound)));

        let _ = child_ok.wait();
        // Stale target must still be alive; clean it up now.
        assert!(child_stale.try_wait().expect("try_wait stale").is_none());
        let _ = child_stale.kill();
        let _ = child_stale.wait();
    }

    #[test]
    fn end_processes_batch_report_counts_success_and_failures() {
        let mut child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        let stat_text = fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
        let (_, start_time) = parse_stat_comm_and_start(&stat_text).expect("parse stat");
        let uid = current_real_uid();

        let report = end_processes(&[
            EndProcessTarget {
                pid: 1,
                start_time: 0,
                name: "init".to_owned(),
                uid: 0,
            },
            EndProcessTarget {
                pid,
                start_time,
                name: "sleep".to_owned(),
                uid,
            },
            EndProcessTarget {
                pid: 99_999_999,
                start_time: 1,
                name: "missing".to_owned(),
                uid,
            },
        ]);
        assert_eq!(report.ended, 1);
        assert_eq!(report.failed, 2);
        assert_eq!(report.first_error, Some(EndProcessError::Refused));
        let _ = child.wait();
    }

    #[test]
    fn connection_marks_persistence_and_load_failed_protection() {
        let dir = TempDirGuard::new("marks");
        let path = dir.path.join("connection_marks.json");

        assert_eq!(ConnectionMarks::normalize_note("   \t \n  "), None);
        assert_eq!(
            ConnectionMarks::normalize_note("  hello   world\nfrom\targus "),
            Some("hello world from argus".to_owned())
        );
        let long = "a".repeat(NOTE_MAX_CHARS + 20);
        assert_eq!(
            ConnectionMarks::normalize_note(&long).map(|s| s.chars().count()),
            Some(NOTE_MAX_CHARS)
        );

        let mut marks = ConnectionMarks::load_from(path.clone());
        assert_eq!(marks.rev(), 0);
        let key = "tcp|firefox|remote|198.51.100.10|443";
        assert!(!marks.is_pinned(key));
        assert_eq!(marks.note(key), None);

        assert_eq!(marks.toggle_pin(key), Ok(true));
        assert_eq!(marks.rev(), 1);
        assert!(marks.is_pinned(key));

        assert_eq!(marks.set_note(key, "  生产  API  "), Ok(()));
        assert_eq!(marks.rev(), 2);
        assert_eq!(marks.note(key), Some("生产 API"));

        let reloaded = ConnectionMarks::load_from(path.clone());
        assert!(reloaded.is_pinned(key));
        assert_eq!(reloaded.note(key), Some("生产 API"));

        assert_eq!(marks.remove_note(key), Ok(()));
        assert_eq!(marks.rev(), 3);
        assert_eq!(marks.note(key), None);
        assert!(marks.is_pinned(key));

        assert_eq!(marks.toggle_pin(key), Ok(false));
        assert_eq!(marks.rev(), 4);
        assert!(!marks.is_pinned(key));

        // Corrupt JSON triggers load_failed protection and refuses overwriting.
        fs::write(&path, "{corrupt json").expect("write corrupt json");
        let mut broken = ConnectionMarks::load_from(path.clone());
        assert!(broken.toggle_pin(key).is_err());
        assert!(broken.set_note(key, "abc").is_err());
        assert!(broken.remove_note(key).is_err());
        assert_eq!(broken.rev(), 0);
        assert_eq!(
            fs::read_to_string(&path).expect("read corrupt json"),
            "{corrupt json"
        );

        // Save failure rolls back in-memory state and rev.
        let unwriteable_dir = dir.path.join("not_a_dir");
        fs::write(&unwriteable_dir, "file").expect("create blocking file");
        let mut rollback = ConnectionMarks::load_from(unwriteable_dir.join("marks.json"));
        assert!(rollback.toggle_pin(key).is_err());
        assert!(!rollback.is_pinned(key));
        assert_eq!(rollback.rev(), 0);
        assert!(rollback.set_note(key, "should rollback").is_err());
        assert_eq!(rollback.note(key), None);
        assert_eq!(rollback.rev(), 0);
    }

    fn encode_ipv6_proc_hex(bytes: [u8; 16]) -> String {
        let mut hex = String::with_capacity(32);
        for chunk in bytes.chunks_exact(4) {
            let word = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            hex.push_str(&format!("{word:08X}"));
        }
        hex
    }

    #[test]
    fn classify_ss_kill_output_handles_exit_zero_stderr_and_pkexec() {
        assert_eq!(
            classify_ss_kill_output(Some(0), "tcp ESTAB ...\n", "", false),
            Ok(())
        );
        assert_eq!(
            classify_ss_kill_output(Some(0), "", "", false),
            Err(CloseConnectionError::NotFound)
        );
        assert_eq!(
            classify_ss_kill_output(
                Some(0),
                "",
                "RTNETLINK answers: Operation not permitted\n",
                true
            ),
            Err(CloseConnectionError::AccessDenied(
                "RTNETLINK answers: Operation not permitted".to_owned()
            ))
        );
        assert_eq!(
            classify_ss_kill_output(
                Some(0),
                "",
                "RTNETLINK answers: Operation not supported\n",
                false
            ),
            Err(CloseConnectionError::NotSupportedByKernel)
        );
        assert_eq!(
            classify_ss_kill_output(Some(0), "", "unexpected ss error", false),
            Err(CloseConnectionError::Failed(
                "unexpected ss error".to_owned()
            ))
        );
        assert_eq!(
            classify_ss_kill_output(Some(126), "", "Request dismissed", true),
            Err(CloseConnectionError::AuthCancelled)
        );
        assert_eq!(
            classify_ss_kill_output(Some(127), "", "Not authorized", true),
            Err(CloseConnectionError::AccessDenied(
                "Not authorized".to_owned()
            ))
        );
        assert_eq!(
            classify_ss_kill_output(Some(1), "", "Operation cancelled by user", true),
            Err(CloseConnectionError::AuthCancelled)
        );
    }

    #[test]
    fn ipv6_and_ipv4_mapped_ipv6_parsing_and_ss_args() {
        let loopback_v6 = encode_ipv6_proc_hex([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        let mapped_local =
            encode_ipv6_proc_hex([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 127, 0, 0, 1]);
        let mapped_remote =
            encode_ipv6_proc_hex([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 198, 51, 100, 10]);
        let unspec_v6 = "00000000000000000000000000000000";

        let table = format!(
            "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
               0: {loopback_v6}:01BB {unspec_v6}:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 501 1 00000000 100 0 0 10 0\n\
               1: {mapped_local}:A000 {mapped_remote}:01BB 01 00000000:00000000 00:00000000 00000000  1000        0 502 1 00000000 100 0 0 10 0\n\
               2: truncated line\n\
               3: {mapped_local}:1234\n"
        );
        let rows = parse_proc_net_table(&table, Protocol::Tcp, true);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].ipv6);
        assert_eq!(rows[0].local_address, "::1");
        assert_eq!(rows[0].local_port, 443);
        assert_eq!(rows[0].state, Some(TcpState::Listen));
        assert_eq!(rows[0].remote_address, None);

        assert!(rows[1].ipv6);
        assert_eq!(rows[1].local_address, "::ffff:127.0.0.1");
        assert_eq!(
            rows[1].remote_address.as_deref(),
            Some("::ffff:198.51.100.10")
        );
        assert_eq!(rows[1].remote_port, Some(443));

        let mut item = sample_item();
        item.ipv6 = true;
        item.local_address = rows[1].local_address.clone();
        item.local_port = rows[1].local_port;
        item.remote_address = rows[1].remote_address.clone();
        item.remote_port = rows[1].remote_port;
        let args = build_ss_kill_args(&item).expect("mapped v6 ss args");
        assert_eq!(
            args,
            vec![
                "-K",
                "-t",
                "-6",
                "-H",
                "-n",
                "src",
                "[::ffff:127.0.0.1]",
                "sport",
                "=",
                ":40960",
                "dst",
                "[::ffff:198.51.100.10]",
                "dport",
                "=",
                ":443"
            ]
        );
    }

    #[test]
    fn mark_key_and_row_key_disambiguation() {
        assert_eq!(
            compute_mark_key(0, "sshd", Protocol::Tcp, 22, None, None, true),
            None
        );
        assert_eq!(
            compute_mark_key(10, "", Protocol::Tcp, 22, None, None, true),
            None
        );
        assert_eq!(
            compute_mark_key(
                10,
                "Nginx",
                Protocol::Tcp,
                80,
                Some("198.51.100.1"),
                Some(55555),
                true
            ),
            Some("tcp|nginx|local|80".to_owned())
        );
        assert_eq!(
            compute_mark_key(
                10,
                "Firefox",
                Protocol::Tcp,
                45000,
                Some("198.51.100.2"),
                Some(443),
                false
            ),
            Some("tcp|firefox|remote|198.51.100.2|443".to_owned())
        );

        let mut seen = HashSet::new();
        let mut dup = 0usize;
        let k1 = assign_unique_row_key(
            &mut seen,
            &mut dup,
            Protocol::Tcp,
            false,
            100,
            "127.0.0.1",
            80,
            None,
            None,
            111,
        );
        let k2 = assign_unique_row_key(
            &mut seen,
            &mut dup,
            Protocol::Tcp,
            false,
            100,
            "127.0.0.1",
            80,
            None,
            None,
            222,
        );
        let k3 = assign_unique_row_key(
            &mut seen,
            &mut dup,
            Protocol::Tcp,
            false,
            100,
            "127.0.0.1",
            80,
            None,
            None,
            222,
        );
        assert_eq!(k1, "tcp|false|100|127.0.0.1|80||");
        assert_eq!(k2, "tcp|false|100|127.0.0.1|80|||222");
        assert_eq!(k3, "tcp|false|100|127.0.0.1|80||#1");
    }

    #[test]
    fn end_processes_deduplicates_duplicate_pids() {
        let mut child = Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        let stat_text = fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
        let (_, start_time) = parse_stat_comm_and_start(&stat_text).expect("parse stat");
        let uid = current_real_uid();

        let target = EndProcessTarget {
            pid,
            start_time,
            name: "sleep".to_owned(),
            uid,
        };
        let report = end_processes(&[target.clone(), target]);
        assert_eq!(report.ended, 1);
        assert_eq!(report.failed, 0);
        assert_eq!(report.first_error, None);
        let _ = child.wait();
    }

    #[test]
    fn embedded_script_handles_comm_parens_spaces_and_sigkill_escalation() {
        let dir = TempDirGuard::new("script-parens");
        let link_path = dir.path.join("sh (w 1)");
        std::os::unix::fs::symlink("/bin/sh", &link_path).expect("symlink sh");

        let mut child = Command::new(&link_path)
            .args(["-c", "trap '' TERM; while true; do sleep 1; done"])
            .spawn()
            .expect("spawn paren-named sh");
        let pid = child.id();
        thread::sleep(Duration::from_millis(50));
        let stat_text = fs::read_to_string(format!("/proc/{pid}/stat")).expect("read stat");
        let (comm, start_time) = parse_stat_comm_and_start(&stat_text).expect("parse stat");
        assert!(comm.contains('(') && comm.contains(')'));

        let output = Command::new("/bin/sh")
            .args([
                "-c",
                END_PROCESSES_SCRIPT,
                "argus-end",
                &format!("{pid}:{start_time}"),
            ])
            .output()
            .expect("run embedded script");
        assert!(output.status.success());

        let stdout = String::from_utf8_lossy(&output.stdout);
        let parsed = parse_end_script_output(&stdout);
        assert_eq!(parsed.get(&pid), Some(&Ok(())));
        let _ = child.wait();
    }
}
