#![allow(dead_code)]

use crate::{
    connections::{CloseConnectionError, EndProcessError},
    privileged_proto::{
        CONFIG_DIR_PATH, CONFIG_PATH, CONFIG_SIGNATURE, EndProcessItemResult, EndProcessSpec,
        ErrorCode, HELPER_BINARY_MARKER, LOCAL_HELPER_PATH, LOCAL_SERVICE_UNIT_PATH,
        LOCAL_SOCKET_UNIT_PATH, MAX_END_PROCESS_BATCH, MAX_RESPONSE_BYTES, PACKAGED_HELPER_PATH,
        PACKAGED_SERVICE_UNIT_PATH, PACKAGED_SOCKET_UNIT_PATH, PROTOCOL_VERSION, PrivilegedConfig,
        PrivilegedRequest, PrivilegedResponse, SERVICE_UNIT_NAME, SOCKET_PATH, SOCKET_UNIT_NAME,
        ServiceControlAction, ServiceStartTypeTarget, UNIT_SIGNATURE, peer_uid_allowed,
        render_config, render_service_unit, render_socket_unit,
    },
    rapl_proto::RaplSnapshot,
    services::ActionError,
};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

pub const INSTALL: &str = "--install-privileged-service";
pub const UNINSTALL: &str = "--uninstall-privileged-service";

const SOCKET_PROBE_TIMEOUT: Duration = Duration::from_millis(500);
const SOCKET_MANAGE_TIMEOUT: Duration = Duration::from_secs(105);
const COLD_START_ATTEMPTS: usize = 6;
const COLD_START_DELAY: Duration = Duration::from_millis(250);
const MAX_HELPER_BYTES: usize = 16 * 1024 * 1024;
const MAX_UNIT_BYTES: usize = 64 * 1024;
const MAX_CONFIG_BYTES: usize = 8 * 1024;
const SYSTEMCTL_PATH: &str = "/usr/bin/systemctl";
const PKEXEC_PATH: &str = "/usr/bin/pkexec";
const LOCK_PATH: &str = "/run/argus-privileged-install.lock";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    Connected,
    ConnectedReadOnly,
    NeedsUpdate,
    InstalledStopped,
    NotInstalled,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceStatus {
    pub state: ServiceState,
    pub systemd_available: bool,
    pub pkexec_available: bool,
    pub packaged_ready: bool,
    pub local_installed: bool,
    pub unit_enabled: bool,
    pub connected: bool,
    pub service_version: Option<String>,
    pub app_version: &'static str,
    pub peer_authorized_manage: bool,
    pub needs_update: bool,
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

fn systemd_available() -> bool {
    Path::new("/run/systemd/system").is_dir() && Path::new(SYSTEMCTL_PATH).is_file()
}

fn pkexec_available() -> bool {
    Path::new(PKEXEC_PATH).is_file()
}

fn packaged_units_ready() -> bool {
    is_regular_file(Path::new(PACKAGED_HELPER_PATH))
        && is_regular_file(Path::new(PACKAGED_SOCKET_UNIT_PATH))
        && is_regular_file(Path::new(PACKAGED_SERVICE_UNIT_PATH))
}

fn has_local_installation() -> bool {
    Path::new(LOCAL_SOCKET_UNIT_PATH).symlink_metadata().is_ok()
        || Path::new(LOCAL_SERVICE_UNIT_PATH)
            .symlink_metadata()
            .is_ok()
        || Path::new(LOCAL_HELPER_PATH).symlink_metadata().is_ok()
}

fn is_socket_unit_enabled() -> bool {
    Command::new(SYSTEMCTL_PATH)
        .args(["is-enabled", "--quiet", SOCKET_UNIT_NAME])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn derive_status(
    systemd_available: bool,
    pkexec_available: bool,
    packaged_ready: bool,
    local_installed: bool,
    _config_present: bool,
    unit_enabled: bool,
    ping: Option<PrivilegedResponse>,
) -> ServiceStatus {
    let app_version = env!("CARGO_PKG_VERSION");
    if !systemd_available {
        return ServiceStatus {
            state: ServiceState::Unavailable,
            systemd_available: false,
            pkexec_available,
            packaged_ready,
            local_installed,
            unit_enabled: false,
            connected: false,
            service_version: None,
            app_version,
            peer_authorized_manage: false,
            needs_update: false,
        };
    }

    if let Some(PrivilegedResponse::Pong {
        version,
        protocol,
        peer_authorized_manage,
    }) = ping
    {
        let version_or_proto_mismatch = version != app_version || protocol != PROTOCOL_VERSION;
        let (state, needs_update) = if version_or_proto_mismatch {
            (ServiceState::NeedsUpdate, true)
        } else if !peer_authorized_manage {
            (ServiceState::ConnectedReadOnly, false)
        } else {
            (ServiceState::Connected, false)
        };
        return ServiceStatus {
            state,
            systemd_available: true,
            pkexec_available,
            packaged_ready,
            local_installed,
            unit_enabled,
            connected: true,
            service_version: Some(version),
            app_version,
            peer_authorized_manage,
            needs_update,
        };
    }

    let state = if local_installed || unit_enabled {
        ServiceState::InstalledStopped
    } else {
        ServiceState::NotInstalled
    };
    ServiceStatus {
        state,
        systemd_available: true,
        pkexec_available,
        packaged_ready,
        local_installed,
        unit_enabled,
        connected: false,
        service_version: None,
        app_version,
        peer_authorized_manage: false,
        needs_update: false,
    }
}

pub fn probe_status() -> ServiceStatus {
    let systemd = systemd_available();
    let pkexec = pkexec_available();
    let packaged = packaged_units_ready();
    let local = has_local_installation();
    let config_present = Path::new(CONFIG_PATH).symlink_metadata().is_ok();
    let unit_enabled = systemd && is_socket_unit_enabled();
    let ping = if systemd {
        send_request(&PrivilegedRequest::Ping, SOCKET_PROBE_TIMEOUT)
    } else {
        None
    };
    derive_status(
        systemd,
        pkexec,
        packaged,
        local,
        config_present,
        unit_enabled,
        ping,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SendError {
    Unavailable,
    TimedOutAfterSend,
}

pub fn send_request(req: &PrivilegedRequest, timeout: Duration) -> Option<PrivilegedResponse> {
    send_request_at(Path::new(SOCKET_PATH), req, timeout)
}

fn send_request_detailed(
    req: &PrivilegedRequest,
    timeout: Duration,
) -> Result<PrivilegedResponse, SendError> {
    send_request_detailed_at(Path::new(SOCKET_PATH), req, timeout)
}

pub(crate) fn send_request_at(
    path: &Path,
    req: &PrivilegedRequest,
    timeout: Duration,
) -> Option<PrivilegedResponse> {
    send_request_detailed_at(path, req, timeout).ok()
}

fn send_request_detailed_at(
    path: &Path,
    req: &PrivilegedRequest,
    timeout: Duration,
) -> Result<PrivilegedResponse, SendError> {
    if !path.exists() {
        return Err(SendError::Unavailable);
    }
    let mut stream = UnixStream::connect(path).map_err(|_| SendError::Unavailable)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let mut payload = serde_json::to_vec(req).map_err(|_| SendError::Unavailable)?;
    payload.push(b'\n');
    stream
        .write_all(&payload)
        .and_then(|_| stream.flush())
        .map_err(|_| SendError::Unavailable)?;
    let _ = stream.shutdown(Shutdown::Write);

    let mut buf = Vec::new();
    let mut limited = BufReader::new(stream).take((MAX_RESPONSE_BYTES + 1) as u64);
    match limited.read_until(b'\n', &mut buf) {
        Ok(0) => return Err(SendError::Unavailable),
        Ok(_) => {}
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            return Err(SendError::TimedOutAfterSend);
        }
        Err(_) => return Err(SendError::Unavailable),
    }
    if buf.is_empty() || buf.len() > MAX_RESPONSE_BYTES {
        return Err(SendError::Unavailable);
    }
    let without_lf = buf.strip_suffix(b"\n").unwrap_or(&buf);
    let line = without_lf.strip_suffix(b"\r").unwrap_or(without_lf);
    serde_json::from_slice::<PrivilegedResponse>(line).map_err(|_| SendError::Unavailable)
}

pub fn read_rapl() -> Option<RaplSnapshot> {
    match send_request(&PrivilegedRequest::ReadRapl, SOCKET_PROBE_TIMEOUT)? {
        PrivilegedResponse::Rapl {
            snapshot: Some(wire),
        } => Some(RaplSnapshot {
            stamp_ms: wire.stamp_ms,
            pkg_uj: wire.pkg_uj,
            pkg_max_uj: wire.pkg_max_uj,
            core_uj: wire.core_uj,
            core_max_uj: wire.core_max_uj,
        }),
        _ => None,
    }
}

fn map_action_error(code: ErrorCode, message: String, invalid_is_unit: bool) -> ActionError {
    match code {
        ErrorCode::NotFound => ActionError::NotFound,
        ErrorCode::AccessDenied => ActionError::AccessDenied(message),
        ErrorCode::InvalidRequest if invalid_is_unit => ActionError::InvalidUnit,
        ErrorCode::InvalidRequest | ErrorCode::NotSupported | ErrorCode::Failed => {
            ActionError::Failed(message)
        }
        ErrorCode::Unauthorized => ActionError::AccessDenied(message),
    }
}

fn send_unit_action_request(
    req: &PrivilegedRequest,
    invalid_is_unit: bool,
) -> Option<Result<(), ActionError>> {
    match send_request_detailed(req, SOCKET_MANAGE_TIMEOUT) {
        Ok(PrivilegedResponse::Ok) => Some(Ok(())),
        Ok(PrivilegedResponse::Error {
            code: ErrorCode::Unauthorized,
            ..
        })
        | Err(SendError::Unavailable) => None,
        Err(SendError::TimedOutAfterSend) => {
            Some(Err(ActionError::Failed("特权服务响应超时".to_owned())))
        }
        Ok(PrivilegedResponse::Error { code, message }) => {
            Some(Err(map_action_error(code, message, invalid_is_unit)))
        }
        Ok(_) => None,
    }
}

pub fn try_service_control(
    unit: &str,
    action: ServiceControlAction,
) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::ServiceControl {
            unit: unit.to_owned(),
            action,
        },
        true,
    )
}

pub fn try_service_set_start_type(
    unit: &str,
    unit_file_state: &str,
    current_disabled: bool,
    target: ServiceStartTypeTarget,
) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::ServiceSetStartType {
            unit: unit.to_owned(),
            unit_file_state: unit_file_state.to_owned(),
            current_disabled,
            target,
        },
        true,
    )
}

pub fn try_service_delete_system(
    unit: &str,
    fragment_path: Option<&str>,
) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::ServiceDeleteSystem {
            unit: unit.to_owned(),
            fragment_path: fragment_path.map(str::to_owned),
        },
        true,
    )
}

pub fn try_service_delete_user_root_file(
    unit: &str,
    unit_path: &str,
) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::ServiceDeleteUserRootFile {
            unit: unit.to_owned(),
            unit_path: unit_path.to_owned(),
        },
        true,
    )
}

pub fn try_timer_toggle(
    unit: &str,
    unit_file_state: &str,
    is_static: bool,
    enabled: bool,
) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::TimerToggle {
            unit: unit.to_owned(),
            unit_file_state: unit_file_state.to_owned(),
            is_static,
            enabled,
        },
        true,
    )
}

pub fn try_timer_delete(unit: &str, fragment_path: &str) -> Option<Result<(), ActionError>> {
    send_unit_action_request(
        &PrivilegedRequest::TimerDelete {
            unit: unit.to_owned(),
            fragment_path: fragment_path.to_owned(),
        },
        true,
    )
}

pub fn try_system_cron_toggle(
    file: &Path,
    raw_line: &str,
    enabled: bool,
    occurrence: usize,
) -> Option<Result<(), ActionError>> {
    let Some(file_str) = file.to_str() else {
        return Some(Err(ActionError::AccessDenied(
            "不支持修改该系统计划任务文件".to_owned(),
        )));
    };
    send_unit_action_request(
        &PrivilegedRequest::SystemCronToggle {
            file: file_str.to_owned(),
            raw_line: raw_line.to_owned(),
            enabled,
            occurrence,
        },
        false,
    )
}

pub fn try_close_connection(
    ipv6: bool,
    local_ip: &str,
    local_port: u16,
    remote_ip: &str,
    remote_port: u16,
) -> Option<Result<(), CloseConnectionError>> {
    let req = PrivilegedRequest::CloseConnection {
        ipv6,
        local_ip: local_ip.to_owned(),
        local_port,
        remote_ip: remote_ip.to_owned(),
        remote_port,
    };
    match send_request_detailed(&req, SOCKET_MANAGE_TIMEOUT) {
        Ok(PrivilegedResponse::Ok) => Some(Ok(())),
        Ok(PrivilegedResponse::Error {
            code: ErrorCode::Unauthorized,
            ..
        })
        | Err(SendError::Unavailable) => None,
        Err(SendError::TimedOutAfterSend) => Some(Err(CloseConnectionError::Failed(
            "特权服务响应超时".to_owned(),
        ))),
        Ok(PrivilegedResponse::Error { code, message }) => {
            let err = match code {
                ErrorCode::NotFound => CloseConnectionError::NotFound,
                ErrorCode::NotSupported => CloseConnectionError::NotSupportedByKernel,
                ErrorCode::AccessDenied => CloseConnectionError::AccessDenied(message),
                ErrorCode::InvalidRequest => CloseConnectionError::Unsupported,
                ErrorCode::Failed => CloseConnectionError::Failed(message),
                ErrorCode::Unauthorized => unreachable!(),
            };
            Some(Err(err))
        }
        Ok(_) => None,
    }
}

pub fn try_end_processes(
    targets: &[(u32, u64)],
) -> Option<Result<Vec<EndProcessItemResult>, EndProcessError>> {
    try_end_processes_at(Path::new(SOCKET_PATH), targets, SOCKET_MANAGE_TIMEOUT)
}

fn try_end_processes_at(
    socket_path: &Path,
    targets: &[(u32, u64)],
    timeout: Duration,
) -> Option<Result<Vec<EndProcessItemResult>, EndProcessError>> {
    if targets.is_empty() {
        return Some(Ok(Vec::new()));
    }
    let mut all_results = Vec::with_capacity(targets.len());
    for (chunk_idx, chunk) in targets.chunks(MAX_END_PROCESS_BATCH).enumerate() {
        let specs = chunk
            .iter()
            .map(|&(pid, start_time)| EndProcessSpec { pid, start_time })
            .collect();
        match send_request_detailed_at(
            socket_path,
            &PrivilegedRequest::EndProcesses { targets: specs },
            timeout,
        ) {
            Ok(PrivilegedResponse::EndProcessesResult { results }) => {
                all_results.extend(results);
            }
            Ok(PrivilegedResponse::Error {
                code: ErrorCode::Unauthorized,
                message,
            }) => {
                if chunk_idx == 0 {
                    return None;
                }
                return Some(Err(EndProcessError::AccessDenied(message)));
            }
            Err(SendError::Unavailable) => {
                if chunk_idx == 0 {
                    return None;
                }
                return Some(Err(EndProcessError::Failed("特权服务连接中断".to_owned())));
            }
            Err(SendError::TimedOutAfterSend) => {
                return Some(Err(EndProcessError::Failed("特权服务响应超时".to_owned())));
            }
            Ok(PrivilegedResponse::Error { code, message }) => {
                let err = match code {
                    ErrorCode::NotFound => EndProcessError::NotFound,
                    ErrorCode::AccessDenied => EndProcessError::AccessDenied(message),
                    ErrorCode::InvalidRequest | ErrorCode::NotSupported | ErrorCode::Failed => {
                        EndProcessError::Failed(message)
                    }
                    ErrorCode::Unauthorized => unreachable!(),
                };
                return Some(Err(err));
            }
            Ok(_) => {
                if chunk_idx == 0 {
                    return None;
                }
                return Some(Err(EndProcessError::Failed(
                    "特权服务返回了无效响应".to_owned(),
                )));
            }
        }
    }
    Some(Ok(all_results))
}

fn is_euid_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReadyState {
    Ready,
    Unauthorized,
    TimedOut,
}

fn wait_for_service_ready(require_manage: bool) -> ReadyState {
    for attempt in 0..COLD_START_ATTEMPTS {
        if let Some(PrivilegedResponse::Pong {
            peer_authorized_manage,
            ..
        }) = send_request(&PrivilegedRequest::Ping, SOCKET_PROBE_TIMEOUT)
        {
            if !require_manage || peer_authorized_manage {
                return ReadyState::Ready;
            }
            return ReadyState::Unauthorized;
        }
        if attempt + 1 < COLD_START_ATTEMPTS {
            thread::sleep(COLD_START_DELAY);
        }
    }
    ReadyState::TimedOut
}

fn validate_current_exe_path(exe: &Path) -> Result<PathBuf, String> {
    const EXPIRED_EXE_MSG: &str = "当前程序文件已更新或被移除，请重启 Argus 后再试";
    if exe.to_string_lossy().ends_with(" (deleted)") {
        return Err(EXPIRED_EXE_MSG.to_owned());
    }
    let Ok(meta) = fs::metadata(exe) else {
        return Err(EXPIRED_EXE_MSG.to_owned());
    };
    if !meta.file_type().is_file() {
        return Err(EXPIRED_EXE_MSG.to_owned());
    }
    Ok(exe.to_path_buf())
}

fn run_pkexec_self(flag: &str) -> Result<(), String> {
    if !systemd_available() {
        return Err("当前系统未运行 systemd，无法启用特权服务".to_owned());
    }
    if !pkexec_available() {
        return Err("未找到 pkexec，无法发起管理员授权".to_owned());
    }
    let exe = env::current_exe().map_err(|e| format!("无法获取当前可执行文件路径：{e}"))?;
    let exe = validate_current_exe_path(&exe)?;
    let output = Command::new(PKEXEC_PATH)
        .arg(exe)
        .arg(flag)
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("无法启动授权程序：{e}"))?;

    if output.status.success() {
        return Ok(());
    }

    let code = output.status.code();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let lower = stderr.to_lowercase();
    if code == Some(126)
        || lower.contains("dismissed")
        || lower.contains("cancel")
        || lower.contains("authentication dialogue was closed")
    {
        return Err("已取消授权".to_owned());
    }
    if stderr.is_empty() {
        Err(format!("授权命令执行失败：{}", output.status))
    } else {
        Err(stderr)
    }
}

pub fn install_authorize() -> Result<(), String> {
    if is_euid_root() {
        return install();
    }
    run_pkexec_self(INSTALL)?;
    match wait_for_service_ready(true) {
        ReadyState::Ready => Ok(()),
        ReadyState::Unauthorized => Err("特权服务已启动，但当前进程未通过管理授权校验".to_owned()),
        ReadyState::TimedOut => Err("特权服务已安装，但暂未收到服务响应".to_owned()),
    }
}

pub fn uninstall_authorize() -> Result<(), String> {
    if is_euid_root() {
        return uninstall();
    }
    run_pkexec_self(UNINSTALL)
}

fn run_clean(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .current_dir("/")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if stderr.is_empty() {
            Err(format!("{program} {}: {}", args.join(" "), output.status))
        } else {
            Err(stderr)
        }
    }
}

fn find_sibling_helper_from(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    if let Some(parent) = dir.parent() {
        let libexec = parent.join("libexec").join("argus-privileged-helper");
        if is_regular_file(&libexec) {
            return Some(libexec);
        }
    }
    let direct = dir.join("argus-privileged-helper");
    if is_regular_file(&direct) {
        return Some(direct);
    }
    None
}

fn is_packaged_argus_exe(exe: &Path) -> bool {
    exe == Path::new("/usr/bin/argus-linux") || exe == Path::new("/usr/bin/argus")
}

fn read_regular_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Failed to stat {}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("Refusing non-regular file: {}", path.display()));
    }
    if meta.len() > max_bytes as u64 {
        return Err(format!(
            "File exceeds size limit ({max_bytes} bytes): {}",
            path.display()
        ));
    }
    let mut buf = Vec::with_capacity(meta.len().min(max_bytes as u64) as usize);
    file.take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    if buf.len() > max_bytes {
        return Err(format!(
            "File exceeded size limit while reading: {}",
            path.display()
        ));
    }
    Ok(buf)
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn read_and_validate_helper(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = read_regular_bounded(path, MAX_HELPER_BYTES)?;
    if bytes.len() < 4 || &bytes[..4] != b"\x7fELF" {
        return Err("Invalid argus-privileged-helper binary (not ELF)".into());
    }
    if !contains_bytes(&bytes, HELPER_BINARY_MARKER) {
        return Err("Invalid argus-privileged-helper binary (missing helper signature)".into());
    }
    Ok(bytes)
}

fn remove_managed_file_if_owned(
    path: &Path,
    required_signature: &[u8],
    max_bytes: usize,
) -> Result<(), String> {
    match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(file) => {
            let meta = file.metadata().map_err(|e| e.to_string())?;
            if !meta.file_type().is_file() {
                return Err(format!("Refusing non-regular target: {}", path.display()));
            }
            if meta.len() > max_bytes as u64 {
                return Err(format!("Refusing oversized target: {}", path.display()));
            }
            let mut existing = Vec::new();
            file.take((max_bytes + 1) as u64)
                .read_to_end(&mut existing)
                .map_err(|e| e.to_string())?;
            if existing.len() > max_bytes || !contains_bytes(&existing, required_signature) {
                return Err(format!(
                    "Conflicting non-Argus file exists at {}",
                    path.display()
                ));
            }
            fs::remove_file(path).map_err(|e| e.to_string())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("Cannot inspect {}: {err}", path.display())),
    }
}

fn provision_managed_file(
    dst: &Path,
    contents: &[u8],
    mode: u32,
    max_existing_bytes: usize,
    required_existing_signature: Option<&[u8]>,
) -> Result<(), String> {
    match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(dst)
    {
        Ok(file) => {
            let meta = file.metadata().map_err(|e| e.to_string())?;
            if !meta.file_type().is_file() {
                return Err(format!("Refusing non-regular target: {}", dst.display()));
            }
            if meta.len() > max_existing_bytes as u64 {
                return Err(format!(
                    "Existing file exceeds size limit at {}",
                    dst.display()
                ));
            }
            let mut existing = Vec::with_capacity(meta.len() as usize);
            file.take((max_existing_bytes + 1) as u64)
                .read_to_end(&mut existing)
                .map_err(|e| e.to_string())?;
            if existing.len() > max_existing_bytes {
                return Err(format!(
                    "Existing file exceeded size limit at {}",
                    dst.display()
                ));
            }
            if existing == contents {
                fs::set_permissions(dst, fs::Permissions::from_mode(mode))
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            if let Some(sig) = required_existing_signature
                && !contains_bytes(&existing, sig)
            {
                return Err(format!(
                    "Conflicting non-Argus file exists at {}",
                    dst.display()
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("Refusing target {}: {err}", dst.display())),
    }

    let parent = dst
        .parent()
        .ok_or_else(|| format!("Invalid destination path: {}", dst.display()))?;
    if fs::symlink_metadata(parent).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(format!("Refusing symlink parent: {}", parent.display()));
    }
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;

    let tmp = parent.join(format!(
        ".{}.argus-tmp-{}",
        dst.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("privileged"),
        std::process::id()
    ));
    let _ = fs::remove_file(&tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    if let Err(err) = file
        .write_all(contents)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)))
        .and_then(|_| fs::rename(&tmp, dst))
    {
        let _ = fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    Ok(())
}

fn open_install_lock(lock_path: &Path) -> Result<fs::File, String> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(lock_path)
        .map_err(|e| format!("Failed to open install lock: {e}"))?;
    let meta = lock.metadata().map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err("Install lock path is not a regular file".into());
    }
    lock.try_lock().map_err(|e| e.to_string())?;
    Ok(lock)
}

fn resolve_authorized_uid() -> Result<u32, String> {
    let raw = env::var("PKEXEC_UID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| env::var("SUDO_UID").ok().filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| "0".to_owned());
    let uid = raw
        .trim()
        .parse::<u32>()
        .map_err(|_| format!("Invalid caller UID in environment: {raw}"))?;
    if !peer_uid_allowed(uid) {
        return Err(format!("Disallowed caller UID: {uid}"));
    }
    Ok(uid)
}

fn resolve_authorized_exe() -> Result<(PathBuf, String), String> {
    let exe = env::current_exe().map_err(|e| format!("Failed to locate current_exe: {e}"))?;
    validate_current_exe_path(&exe)?;
    let canonical =
        fs::canonicalize(&exe).map_err(|e| format!("Failed to canonicalize current_exe: {e}"))?;
    let meta = fs::metadata(&canonical)
        .map_err(|e| format!("Failed to stat {}: {e}", canonical.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!(
            "Executable path is not a regular file: {}",
            canonical.display()
        ));
    }
    let exe_str = canonical
        .to_str()
        .ok_or_else(|| "Executable path is not valid UTF-8".to_owned())?
        .to_owned();
    if exe_str.is_empty()
        || exe_str.contains('\0')
        || exe_str.contains('\n')
        || exe_str.contains('\r')
        || exe_str.ends_with(" (deleted)")
    {
        return Err("Invalid executable path for privileged config".into());
    }
    Ok((canonical, exe_str))
}

fn ensure_config_dir(dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(format!(
                    "Refusing non-directory or symlink config directory: {}",
                    dir.display()
                ));
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        Err(err) => return Err(format!("Cannot inspect {}: {err}", dir.display())),
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

fn cleanup_local_overrides_in(
    socket_unit: &Path,
    service_unit: &Path,
    local_helper: &Path,
) -> Result<(), String> {
    remove_managed_file_if_owned(socket_unit, UNIT_SIGNATURE.as_bytes(), MAX_UNIT_BYTES)?;
    remove_managed_file_if_owned(service_unit, UNIT_SIGNATURE.as_bytes(), MAX_UNIT_BYTES)?;
    remove_managed_file_if_owned(local_helper, HELPER_BINARY_MARKER, MAX_HELPER_BYTES)?;
    Ok(())
}

pub fn install() -> Result<(), String> {
    if !is_euid_root() {
        return Err("Requires root privileges".into());
    }
    if !systemd_available() {
        return Err("systemd is not active on this host".into());
    }

    let _lock = open_install_lock(Path::new(LOCK_PATH))?;

    let authorized_uid = resolve_authorized_uid()?;
    let (exe_path, authorized_exe) = resolve_authorized_exe()?;
    let use_packaged = packaged_units_ready() && is_packaged_argus_exe(&exe_path);
    let local_helper_bytes = if use_packaged {
        None
    } else {
        let helper_src = find_sibling_helper_from(&exe_path)
            .ok_or_else(|| "Sibling argus-privileged-helper binary not found".to_owned())?;
        Some(read_and_validate_helper(&helper_src)?)
    };

    ensure_config_dir(Path::new(CONFIG_DIR_PATH))?;
    let config_text = render_config(&PrivilegedConfig {
        authorized_uid,
        authorized_exe,
    });
    provision_managed_file(
        Path::new(CONFIG_PATH),
        config_text.as_bytes(),
        0o644,
        MAX_CONFIG_BYTES,
        Some(CONFIG_SIGNATURE.as_bytes()),
    )?;

    if let Some(helper_bytes) = local_helper_bytes {
        provision_managed_file(
            Path::new(LOCAL_HELPER_PATH),
            &helper_bytes,
            0o755,
            MAX_HELPER_BYTES,
            Some(HELPER_BINARY_MARKER),
        )?;
        provision_managed_file(
            Path::new(LOCAL_SOCKET_UNIT_PATH),
            render_socket_unit().as_bytes(),
            0o644,
            MAX_UNIT_BYTES,
            Some(UNIT_SIGNATURE.as_bytes()),
        )?;
        provision_managed_file(
            Path::new(LOCAL_SERVICE_UNIT_PATH),
            render_service_unit(LOCAL_HELPER_PATH).as_bytes(),
            0o644,
            MAX_UNIT_BYTES,
            Some(UNIT_SIGNATURE.as_bytes()),
        )?;
    } else {
        cleanup_local_overrides_in(
            Path::new(LOCAL_SOCKET_UNIT_PATH),
            Path::new(LOCAL_SERVICE_UNIT_PATH),
            Path::new(LOCAL_HELPER_PATH),
        )?;
    }

    run_clean(SYSTEMCTL_PATH, &["daemon-reload"])?;
    run_clean(SYSTEMCTL_PATH, &["enable", "--now", SOCKET_UNIT_NAME])?;
    let _ = run_clean(SYSTEMCTL_PATH, &["try-restart", SERVICE_UNIT_NAME]);

    if wait_for_service_ready(false) != ReadyState::Ready {
        return Err("Privileged socket activated but helper did not respond to Ping".into());
    }
    Ok(())
}

pub fn uninstall() -> Result<(), String> {
    if !is_euid_root() {
        return Err("Requires root privileges".into());
    }
    if !systemd_available() {
        return Err("systemd is not active on this host".into());
    }

    let _lock = open_install_lock(Path::new(LOCK_PATH))?;

    let _ = run_clean(SYSTEMCTL_PATH, &["disable", "--now", SOCKET_UNIT_NAME]);
    let _ = run_clean(SYSTEMCTL_PATH, &["stop", SERVICE_UNIT_NAME]);

    cleanup_local_overrides_in(
        Path::new(LOCAL_SOCKET_UNIT_PATH),
        Path::new(LOCAL_SERVICE_UNIT_PATH),
        Path::new(LOCAL_HELPER_PATH),
    )?;
    remove_managed_file_if_owned(
        Path::new(CONFIG_PATH),
        CONFIG_SIGNATURE.as_bytes(),
        MAX_CONFIG_BYTES,
    )?;

    let config_dir = Path::new(CONFIG_DIR_PATH);
    if fs::symlink_metadata(config_dir).is_ok_and(|m| m.file_type().is_dir()) {
        let _ = fs::remove_dir(config_dir);
    }

    run_clean(SYSTEMCTL_PATH, &["daemon-reload"])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privileged_proto::parse_config;
    use std::os::unix::fs::symlink;

    fn test_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "argus-privileged-client-test-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn find_sibling_helper_supports_direct_and_libexec_layouts() {
        let dir = test_dir("layout");
        let bin_dir = dir.join("bin");
        let libexec_dir = dir.join("libexec");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&libexec_dir).unwrap();
        let exe = bin_dir.join("argus-linux");
        fs::write(&exe, b"bin").unwrap();

        assert_eq!(find_sibling_helper_from(&exe), None);

        let direct_helper = bin_dir.join("argus-privileged-helper");
        fs::write(&direct_helper, b"helper2").unwrap();
        assert_eq!(find_sibling_helper_from(&exe), Some(direct_helper));

        let libexec_helper = libexec_dir.join("argus-privileged-helper");
        fs::write(&libexec_helper, b"helper").unwrap();
        assert_eq!(find_sibling_helper_from(&exe), Some(libexec_helper));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_validation_rejects_symlinks_oversized_and_unrelated_elf() {
        let dir = test_dir("validate");

        let mut valid_elf = b"\x7fELF\x02\x01\x01\x00".to_vec();
        valid_elf.extend_from_slice(HELPER_BINARY_MARKER);
        let valid_path = dir.join("valid-helper");
        fs::write(&valid_path, &valid_elf).unwrap();
        assert!(read_and_validate_helper(&valid_path).is_ok());

        let link_path = dir.join("link-helper");
        symlink(&valid_path, &link_path).unwrap();
        assert!(read_and_validate_helper(&link_path).is_err());

        let other_elf = dir.join("other-elf");
        fs::write(&other_elf, b"\x7fELF\x02\x01\x01\x00unrelated").unwrap();
        assert!(read_and_validate_helper(&other_elf).is_err());

        let too_big = dir.join("big");
        fs::write(&too_big, vec![b'a'; 128]).unwrap();
        assert!(read_regular_bounded(&too_big, 64).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provision_and_remove_respect_argus_ownership_and_reject_conflicts() {
        let dir = test_dir("provision");
        let unit = dir.join("argus-privileged.socket");
        let svc = dir.join("argus-privileged.service");
        let helper = dir.join("argus-privileged-helper");
        let sig = Some(UNIT_SIGNATURE.as_bytes());

        provision_managed_file(
            &unit,
            render_socket_unit().as_bytes(),
            0o644,
            MAX_UNIT_BYTES,
            sig,
        )
        .unwrap();
        provision_managed_file(
            &unit,
            render_socket_unit().as_bytes(),
            0o644,
            MAX_UNIT_BYTES,
            sig,
        )
        .unwrap();

        fs::write(&unit, format!("{UNIT_SIGNATURE}\n# old\n")).unwrap();
        provision_managed_file(
            &unit,
            render_socket_unit().as_bytes(),
            0o644,
            MAX_UNIT_BYTES,
            sig,
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&unit).unwrap(), render_socket_unit());

        fs::write(&svc, render_service_unit(LOCAL_HELPER_PATH)).unwrap();
        let mut fake_helper = b"\x7fELF".to_vec();
        fake_helper.extend_from_slice(HELPER_BINARY_MARKER);
        fs::write(&helper, &fake_helper).unwrap();
        cleanup_local_overrides_in(&unit, &svc, &helper).unwrap();
        assert!(!unit.exists() && !svc.exists() && !helper.exists());

        fs::write(&unit, "[Unit]\nDescription=Custom Admin Unit\n").unwrap();
        assert!(
            provision_managed_file(
                &unit,
                render_socket_unit().as_bytes(),
                0o644,
                MAX_UNIT_BYTES,
                sig,
            )
            .is_err()
        );
        assert!(cleanup_local_overrides_in(&unit, &svc, &helper).is_err());
        assert!(unit.exists());

        let target = dir.join("target");
        fs::write(&target, "keep").unwrap();
        let link = dir.join("link.socket");
        symlink(&target, &link).unwrap();
        assert!(
            provision_managed_file(
                &link,
                render_socket_unit().as_bytes(),
                0o644,
                MAX_UNIT_BYTES,
                sig,
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_round_trip_matches_proto() {
        let cfg = PrivilegedConfig {
            authorized_uid: 1000,
            authorized_exe: "/usr/bin/argus-linux".into(),
        };
        let rendered = render_config(&cfg);
        assert_eq!(parse_config(&rendered), Ok(cfg));
    }

    #[test]
    fn derive_status_handles_all_states_and_needs_update() {
        let app_ver = env!("CARGO_PKG_VERSION").to_owned();

        let unavail = derive_status(false, true, true, false, false, false, None);
        assert_eq!(unavail.state, ServiceState::Unavailable);
        assert!(!unavail.needs_update);

        let not_inst = derive_status(true, true, true, false, false, false, None);
        assert_eq!(not_inst.state, ServiceState::NotInstalled);

        let stopped = derive_status(true, true, false, true, true, true, None);
        assert_eq!(stopped.state, ServiceState::InstalledStopped);

        let connected = derive_status(
            true,
            true,
            false,
            true,
            true,
            true,
            Some(PrivilegedResponse::Pong {
                version: app_ver.clone(),
                protocol: PROTOCOL_VERSION,
                peer_authorized_manage: true,
            }),
        );
        assert_eq!(connected.state, ServiceState::Connected);
        assert!(!connected.needs_update);

        let readonly = derive_status(
            true,
            true,
            true,
            false,
            false,
            true,
            Some(PrivilegedResponse::Pong {
                version: app_ver.clone(),
                protocol: PROTOCOL_VERSION,
                peer_authorized_manage: false,
            }),
        );
        assert_eq!(readonly.state, ServiceState::ConnectedReadOnly);
        assert!(!readonly.needs_update);

        let ver_mismatch = derive_status(
            true,
            true,
            true,
            false,
            true,
            true,
            Some(PrivilegedResponse::Pong {
                version: "0.0.0-old".into(),
                protocol: PROTOCOL_VERSION,
                peer_authorized_manage: true,
            }),
        );
        assert_eq!(ver_mismatch.state, ServiceState::NeedsUpdate);
        assert!(ver_mismatch.needs_update);

        let unauthorized_with_config = derive_status(
            true,
            true,
            true,
            false,
            true,
            true,
            Some(PrivilegedResponse::Pong {
                version: app_ver.clone(),
                protocol: PROTOCOL_VERSION,
                peer_authorized_manage: false,
            }),
        );
        assert_eq!(
            unauthorized_with_config.state,
            ServiceState::ConnectedReadOnly
        );
        assert!(!unauthorized_with_config.needs_update);

        let proto_mismatch = derive_status(
            true,
            true,
            true,
            false,
            true,
            true,
            Some(PrivilegedResponse::Pong {
                version: app_ver,
                protocol: PROTOCOL_VERSION + 1,
                peer_authorized_manage: true,
            }),
        );
        assert_eq!(proto_mismatch.state, ServiceState::NeedsUpdate);
        assert!(proto_mismatch.needs_update);
    }

    #[test]
    fn send_request_detailed_distinguishes_unavailable_and_timeout_after_send() {
        use std::os::unix::net::UnixListener;

        let dir = test_dir("send-err");
        let missing = dir.join("missing.sock");
        assert_eq!(
            send_request_detailed_at(
                &missing,
                &PrivilegedRequest::Ping,
                Duration::from_millis(50)
            ),
            Err(SendError::Unavailable)
        );

        let sock_path = dir.join("slow.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let server = thread::spawn(move || {
            let (mut conn, _) = listener.accept().unwrap();
            let mut req_buf = String::new();
            let _ = io::Read::read_to_string(&mut conn, &mut req_buf);
            thread::sleep(Duration::from_millis(150));
        });

        assert_eq!(
            send_request_detailed_at(
                &sock_path,
                &PrivilegedRequest::Ping,
                Duration::from_millis(40)
            ),
            Err(SendError::TimedOutAfterSend)
        );

        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_end_processes_chunks_over_256_targets() {
        use std::os::unix::net::UnixListener;

        let dir = test_dir("end-chunk");
        let sock_path = dir.join("chunk.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = thread::spawn(move || {
            let mut batch_sizes = Vec::new();
            for _ in 0..2 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                let req: PrivilegedRequest = serde_json::from_str(line.trim()).unwrap();
                let PrivilegedRequest::EndProcesses { targets } = req else {
                    panic!("unexpected request: {req:?}");
                };
                batch_sizes.push(targets.len());
                let results = targets
                    .into_iter()
                    .map(|spec| EndProcessItemResult {
                        pid: spec.pid,
                        outcome: crate::privileged_proto::EndProcessOutcome::Ok,
                        message: None,
                    })
                    .collect();
                let mut resp =
                    serde_json::to_vec(&PrivilegedResponse::EndProcessesResult { results })
                        .unwrap();
                resp.push(b'\n');
                conn.write_all(&resp).unwrap();
            }
            batch_sizes
        });

        let targets: Vec<(u32, u64)> = (1000..1300).map(|pid| (pid, pid as u64 * 10)).collect();
        let res = try_end_processes_at(&sock_path, &targets, Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(res.len(), 300);
        assert_eq!(res.first().unwrap().pid, 1000);
        assert_eq!(res.last().unwrap().pid, 1299);

        let batch_sizes = server.join().unwrap();
        assert_eq!(batch_sizes, vec![MAX_END_PROCESS_BATCH, 44]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_current_exe_path_rejects_deleted_and_missing() {
        let dir = test_dir("exe-path");
        let deleted = dir.join("argus-linux (deleted)");
        fs::write(&deleted, b"bin").unwrap();
        assert!(validate_current_exe_path(&deleted).is_err());

        let missing = dir.join("does-not-exist");
        assert!(validate_current_exe_path(&missing).is_err());

        assert!(validate_current_exe_path(&dir).is_err());

        let valid = dir.join("argus-linux");
        fs::write(&valid, b"bin").unwrap();
        assert_eq!(validate_current_exe_path(&valid), Ok(valid));

        let _ = fs::remove_dir_all(&dir);
    }
}
