#![cfg(target_os = "linux")]

#[path = "../privileged_proto.rs"]
mod privileged_proto;

use privileged_proto::{
    CONFIG_PATH, EndProcessItemResult, EndProcessOutcome, EndProcessSpec, ErrorCode,
    HELPER_BINARY_MARKER, IDLE_TIMEOUT, MAX_END_PROCESS_BATCH, MAX_REQUEST_BYTES,
    MAX_RESPONSE_BYTES, MIN_RAPL_SAMPLE_INTERVAL, PROTOCOL_VERSION, PrivilegedRequest,
    PrivilegedResponse, RaplWireSnapshot, SYSTEM_UNIT_DIRS, ServiceControlAction,
    ServiceStartTypeTarget, USER_ROOT_UNIT_DIRS, is_protected_argus_unit,
    is_valid_custom_system_timer_path, is_valid_deletable_path_in, is_valid_service_unit,
    is_valid_system_cron_file, is_valid_system_cron_reboot_line, is_valid_timer_unit, parse_config,
    peer_uid_allowed, toggle_cron_line,
};
use std::{
    collections::HashSet,
    env,
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    mem,
    net::{IpAddr, Shutdown},
    os::{
        fd::{AsRawFd, FromRawFd, RawFd},
        unix::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const SD_LISTEN_FDS_START: RawFd = 3;
const MAX_SYSFS_BYTES: usize = 64;
const MAX_CONFIG_BYTES: usize = 8 * 1024;
const MAX_CRON_BYTES: usize = 1024 * 1024;
const MAX_ACTIVE_CONNECTIONS: usize = 16;
const CLIENT_READ_TIMEOUT: Duration = Duration::from_millis(500);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(1);
const POLL_SLICE_MS: i32 = 1000;

const KILL_TERM_POLL_ATTEMPTS: usize = 10;
const KILL_RECHECK_ATTEMPTS: usize = 5;
const KILL_POLL_INTERVAL: Duration = Duration::from_millis(30);

const PKG_NAME_PATH: &str = "/sys/class/powercap/intel-rapl:0/name";
const PKG_ENERGY_PATH: &str = "/sys/class/powercap/intel-rapl:0/energy_uj";
const PKG_MAX_RANGE_PATH: &str = "/sys/class/powercap/intel-rapl:0/max_energy_range_uj";
const CORE_NAME_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/name";
const CORE_ENERGY_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/energy_uj";
const CORE_MAX_RANGE_PATH: &str = "/sys/class/powercap/intel-rapl:0:0/max_energy_range_uj";

const SYSTEMCTL_PATH: &str = "/usr/bin/systemctl";
const SS_CANDIDATES: [&str; 4] = ["/usr/bin/ss", "/usr/sbin/ss", "/sbin/ss", "/bin/ss"];

#[used]
static BINARY_MARKER: &[u8] = HELPER_BINARY_MARKER;

static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

extern "C" fn handle_shutdown_signal(_sig: libc::c_int) {
    SHUTDOWN.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
        let mut action: libc::sigaction = mem::zeroed();
        action.sa_sigaction = handle_shutdown_signal as *const () as usize;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = 0;
        libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
    }
}

fn monotonic_ms() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    if rc != 0 || ts.tv_sec < 0 || ts.tv_nsec < 0 {
        return 0;
    }
    (ts.tv_sec as u64)
        .saturating_mul(1000)
        .saturating_add((ts.tv_nsec as u64) / 1_000_000)
}

/// Safely read a small regular sysfs file without following a symlink at the final component.
fn read_sysfs_bounded(path: &Path) -> Option<String> {
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let fd = unsafe {
        libc::open(
            c_path.as_ptr(),
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return None;
    }
    let file = unsafe { File::from_raw_fd(fd) };
    let mut stat: libc::stat = unsafe { mem::zeroed() };
    if unsafe { libc::fstat(file.as_raw_fd(), &mut stat) } != 0 {
        return None;
    }
    if (stat.st_mode & libc::S_IFMT) != libc::S_IFREG {
        return None;
    }
    let mut buf = Vec::with_capacity(MAX_SYSFS_BYTES + 1);
    file.take((MAX_SYSFS_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > MAX_SYSFS_BYTES {
        return None;
    }
    let text = String::from_utf8(buf).ok()?;
    Some(text.trim().to_owned())
}

fn read_u64_sysfs(path: &Path) -> Option<u64> {
    read_sysfs_bounded(path)?.parse::<u64>().ok()
}

struct RaplPaths {
    pkg_name: PathBuf,
    pkg_energy: PathBuf,
    pkg_max_range: PathBuf,
    core_name: PathBuf,
    core_energy: PathBuf,
    core_max_range: PathBuf,
}

impl RaplPaths {
    fn system() -> Self {
        Self {
            pkg_name: PathBuf::from(PKG_NAME_PATH),
            pkg_energy: PathBuf::from(PKG_ENERGY_PATH),
            pkg_max_range: PathBuf::from(PKG_MAX_RANGE_PATH),
            core_name: PathBuf::from(CORE_NAME_PATH),
            core_energy: PathBuf::from(CORE_ENERGY_PATH),
            core_max_range: PathBuf::from(CORE_MAX_RANGE_PATH),
        }
    }

    fn read_snapshot(&self, stamp_ms: u64) -> Option<RaplWireSnapshot> {
        if read_sysfs_bounded(&self.pkg_name).as_deref() != Some("package-0") {
            return None;
        }
        let pkg_uj = read_u64_sysfs(&self.pkg_energy)?;
        let pkg_max_uj = read_u64_sysfs(&self.pkg_max_range);
        let (core_uj, core_max_uj) =
            if read_sysfs_bounded(&self.core_name).as_deref() == Some("core") {
                (
                    read_u64_sysfs(&self.core_energy),
                    read_u64_sysfs(&self.core_max_range),
                )
            } else {
                (None, None)
            };
        Some(RaplWireSnapshot {
            stamp_ms,
            pkg_uj,
            pkg_max_uj,
            core_uj,
            core_max_uj,
        })
    }
}

struct CachedReader {
    paths: RaplPaths,
    min_interval: Duration,
    cached: Option<(Instant, RaplWireSnapshot)>,
}

impl CachedReader {
    fn new(paths: RaplPaths, min_interval: Duration) -> Self {
        Self {
            paths,
            min_interval,
            cached: None,
        }
    }

    fn sample(&mut self, now: Instant) -> Option<RaplWireSnapshot> {
        if let Some((captured_at, snapshot)) = self.cached
            && now.duration_since(captured_at) < self.min_interval
        {
            return Some(snapshot);
        }
        let stamp_ms = monotonic_ms();
        match self.paths.read_snapshot(stamp_ms) {
            Some(snapshot) => {
                self.cached = Some((now, snapshot));
                Some(snapshot)
            }
            None => {
                self.cached = None;
                None
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct PeerCred {
    pid: libc::pid_t,
    uid: u32,
}

fn peer_cred(fd: RawFd) -> Option<PeerCred> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: u32::MAX,
        gid: u32::MAX,
    };
    let mut len = mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    (rc == 0 && len as usize == mem::size_of::<libc::ucred>()).then_some(PeerCred {
        pid: cred.pid,
        uid: cred.uid,
    })
}

fn proc_status_uids(pid: libc::pid_t) -> Option<(u32, u32)> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut parts = rest.split_whitespace();
            let ruid = parts.next()?.parse::<u32>().ok()?;
            let euid = parts.next()?.parse::<u32>().ok()?;
            return Some((ruid, euid));
        }
    }
    None
}

fn is_valid_peer_exe_meta(authorized_exe: &str, authorized_uid: u32, meta: &fs::Metadata) -> bool {
    if !meta.file_type().is_file() || (meta.mode() & 0o022) != 0 {
        return false;
    }
    if authorized_exe.starts_with("/usr/") {
        meta.uid() == 0
    } else {
        meta.uid() == 0 || meta.uid() == authorized_uid
    }
}

fn check_manage_authorized(cred: PeerCred, config_path: &Path) -> bool {
    check_manage_authorized_inner(cred, config_path, true)
}

fn check_manage_authorized_inner(
    cred: PeerCred,
    config_path: &Path,
    require_root_owner: bool,
) -> bool {
    if cred.uid == 0 {
        return true;
    }
    if cred.pid <= 0 {
        return false;
    }
    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(config_path)
    else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    if !meta.file_type().is_file() || meta.len() > MAX_CONFIG_BYTES as u64 {
        return false;
    }
    if require_root_owner && meta.uid() != 0 {
        return false;
    }
    if (meta.mode() & 0o022) != 0 {
        return false;
    }

    let mut buf = Vec::with_capacity((meta.len() as usize).min(MAX_CONFIG_BYTES) + 1);
    if file
        .take((MAX_CONFIG_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .is_err()
        || buf.len() > MAX_CONFIG_BYTES
    {
        return false;
    }
    let Ok(text) = String::from_utf8(buf) else {
        return false;
    };
    let Ok(cfg) = parse_config(&text) else {
        return false;
    };
    if cred.uid != cfg.authorized_uid {
        return false;
    }

    // Security boundary: verifying `/proc/<pid>/exe` raises the bar against unrelated local
    // tools, while same-UID processes without `AT_SECURE` share the authorized UID trust boundary.
    if proc_status_uids(cred.pid) != Some((cred.uid, cred.uid)) {
        return false;
    }

    let proc_exe = PathBuf::from(format!("/proc/{}/exe", cred.pid));
    let Ok(resolved_exe) = fs::read_link(&proc_exe) else {
        return false;
    };
    let Some(resolved_str) = resolved_exe.to_str() else {
        return false;
    };
    if resolved_str.ends_with(" (deleted)") || resolved_str != cfg.authorized_exe {
        return false;
    }

    // Stat `/proc/<pid>/exe` directly instead of `&cfg.authorized_exe` so kernel follows
    // `mm->exe_file` regardless of `ProtectHome=yes` and without read_link->stat TOCTOU.
    let Ok(exe_meta) = fs::metadata(&proc_exe) else {
        return false;
    };
    if !is_valid_peer_exe_meta(&cfg.authorized_exe, cfg.authorized_uid, &exe_meta) {
        return false;
    }

    if proc_status_uids(cred.pid) != Some((cred.uid, cred.uid)) {
        return false;
    }
    true
}

fn validate_unix_stream_listener(fd: RawFd) -> Result<(), String> {
    let mut domain: libc::c_int = 0;
    let mut len = mem::size_of::<libc::c_int>() as libc::socklen_t;
    if unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_DOMAIN,
            (&mut domain as *mut libc::c_int).cast(),
            &mut len,
        )
    } != 0
        || domain != libc::AF_UNIX
    {
        return Err("Inherited socket is not AF_UNIX".into());
    }

    let mut sock_type: libc::c_int = 0;
    let mut len = mem::size_of::<libc::c_int>() as libc::socklen_t;
    if unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_TYPE,
            (&mut sock_type as *mut libc::c_int).cast(),
            &mut len,
        )
    } != 0
        || sock_type != libc::SOCK_STREAM
    {
        return Err("Inherited socket is not SOCK_STREAM".into());
    }

    let mut accepting: libc::c_int = 0;
    let mut len = mem::size_of::<libc::c_int>() as libc::socklen_t;
    if unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_ACCEPTCONN,
            (&mut accepting as *mut libc::c_int).cast(),
            &mut len,
        )
    } != 0
        || accepting == 0
    {
        return Err("Inherited socket is not listening".into());
    }

    Ok(())
}

fn systemd_activated_listener() -> Result<UnixListener, String> {
    let listen_pid = env::var("LISTEN_PID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok());
    if listen_pid != Some(std::process::id()) {
        return Err("argus-privileged-helper must be started via systemd socket activation".into());
    }
    let listen_fds = env::var("LISTEN_FDS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok());
    if listen_fds != Some(1) {
        return Err("Expected exactly one inherited systemd socket".into());
    }
    let fd = SD_LISTEN_FDS_START;
    validate_unix_stream_listener(fd)?;
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
        return Err(format!(
            "Failed to set FD_CLOEXEC: {}",
            io::Error::last_os_error()
        ));
    }
    let listener = unsafe { UnixListener::from_raw_fd(fd) };
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to set listener non-blocking: {e}"))?;
    Ok(listener)
}

fn err_resp(code: ErrorCode, message: impl Into<String>) -> PrivilegedResponse {
    PrivilegedResponse::Error {
        code,
        message: message.into(),
    }
}

fn run_clean_cmd(program: &str, args: &[&str]) -> Result<Output, (ErrorCode, String)> {
    Command::new(program)
        .args(args)
        .current_dir("/")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            (
                ErrorCode::Failed,
                format!("Failed to execute {program}: {e}"),
            )
        })
}

fn classify_systemctl_error(output: &Output) -> (ErrorCode, String) {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let lower = stderr.to_lowercase();
    if lower.contains("not authorized")
        || lower.contains("access denied")
        || lower.contains("permission denied")
        || lower.contains("interactive authentication required")
    {
        return (ErrorCode::AccessDenied, stderr);
    }
    if lower.contains("not found")
        || lower.contains("could not be found")
        || lower.contains("no such file")
    {
        return (ErrorCode::NotFound, stderr);
    }
    if stderr.is_empty() {
        (
            ErrorCode::Failed,
            format!("systemctl exited with {}", output.status),
        )
    } else {
        (ErrorCode::Failed, stderr)
    }
}

fn run_systemctl(args: &[&str]) -> Result<(), (ErrorCode, String)> {
    let output = run_clean_cmd(SYSTEMCTL_PATH, args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(classify_systemctl_error(&output))
    }
}

fn map_io_error(err: &io::Error) -> (ErrorCode, String) {
    let code = match err.kind() {
        io::ErrorKind::NotFound => ErrorCode::NotFound,
        io::ErrorKind::PermissionDenied => ErrorCode::AccessDenied,
        _ => ErrorCode::Failed,
    };
    (code, err.to_string())
}

fn is_mask_symlink(path: &Path) -> bool {
    path == Path::new("/dev/null")
        || fs::read_link(path)
            .ok()
            .is_some_and(|target| target == Path::new("/dev/null"))
}

fn find_real_unit_in_dirs(dirs: &[&str], unit: &str) -> Option<PathBuf> {
    for dir in dirs {
        let candidate = Path::new(dir).join(unit);
        if candidate.symlink_metadata().is_ok() && !is_mask_symlink(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn handle_service_control(unit: &str, action: ServiceControlAction) -> PrivilegedResponse {
    if !is_valid_service_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid service unit name");
    }
    if is_protected_argus_unit(unit) {
        return err_resp(
            ErrorCode::AccessDenied,
            "Refusing to modify protected Argus unit",
        );
    }
    let verb = match action {
        ServiceControlAction::Start => "start",
        ServiceControlAction::Stop => "stop",
        ServiceControlAction::Restart => "restart",
    };
    match run_systemctl(&[verb, "--", unit]) {
        Ok(()) => PrivilegedResponse::Ok,
        Err((code, msg)) => err_resp(code, msg),
    }
}

fn handle_service_set_start_type(
    unit: &str,
    unit_file_state: &str,
    current_disabled: bool,
    target: ServiceStartTypeTarget,
) -> PrivilegedResponse {
    if !is_valid_service_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid service unit name");
    }
    if is_protected_argus_unit(unit) {
        return err_resp(
            ErrorCode::AccessDenied,
            "Refusing to modify protected Argus unit",
        );
    }

    let res = match target {
        ServiceStartTypeTarget::Auto => {
            if unit_file_state == "masked-runtime" {
                run_systemctl(&["unmask", "--runtime", "--", unit])
                    .and_then(|()| run_systemctl(&["enable", "--", unit]))
            } else if current_disabled || unit_file_state == "masked" {
                run_systemctl(&["unmask", "--", unit])
                    .and_then(|()| run_systemctl(&["enable", "--", unit]))
            } else {
                run_systemctl(&["enable", "--", unit])
            }
        }
        ServiceStartTypeTarget::Manual => {
            if unit_file_state == "masked-runtime" {
                run_systemctl(&["unmask", "--runtime", "--", unit])
                    .and_then(|()| run_systemctl(&["disable", "--", unit]))
            } else if current_disabled || unit_file_state == "masked" {
                run_systemctl(&["unmask", "--", unit])
                    .and_then(|()| run_systemctl(&["disable", "--", unit]))
            } else if unit_file_state == "enabled-runtime" {
                run_systemctl(&["disable", "--runtime", "--", unit])
            } else {
                run_systemctl(&["disable", "--", unit])
            }
        }
        ServiceStartTypeTarget::Disabled => run_systemctl(&["mask", "--", unit]),
    };

    match res {
        Ok(()) => PrivilegedResponse::Ok,
        Err((code, msg)) => err_resp(code, msg),
    }
}

fn handle_service_delete_system(unit: &str, fragment_path: Option<&str>) -> PrivilegedResponse {
    if !is_valid_service_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid service unit name");
    }
    if is_protected_argus_unit(unit) {
        return err_resp(
            ErrorCode::AccessDenied,
            "Refusing to delete protected Argus unit",
        );
    }

    let fallback = format!("/etc/systemd/system/{unit}");
    let unit_path = match fragment_path {
        Some(path) if is_valid_deletable_path_in(&SYSTEM_UNIT_DIRS, Path::new(path), unit) => {
            let p = Path::new(path);
            if is_mask_symlink(p) && find_real_unit_in_dirs(&SYSTEM_UNIT_DIRS, unit).is_some() {
                return err_resp(ErrorCode::NotFound, "Service unit file not found");
            }
            p.to_path_buf()
        }
        _ => {
            let candidate = Path::new(&fallback);
            if is_valid_deletable_path_in(&SYSTEM_UNIT_DIRS, candidate, unit)
                && candidate.symlink_metadata().is_ok()
            {
                if is_mask_symlink(candidate)
                    && find_real_unit_in_dirs(&SYSTEM_UNIT_DIRS, unit).is_some()
                {
                    return err_resp(ErrorCode::NotFound, "Service unit file not found");
                }
                candidate.to_path_buf()
            } else {
                return err_resp(ErrorCode::NotFound, "Service unit file not found");
            }
        }
    };

    let _ = run_systemctl(&["stop", "--", unit]);
    let _ = run_systemctl(&["disable", "--", unit]);

    if let Err(err) = fs::remove_file(&unit_path) {
        let (code, msg) = map_io_error(&err);
        return err_resp(code, msg);
    }

    let etc_path = Path::new(&fallback);
    if etc_path != unit_path.as_path()
        && let Err(err) = fs::remove_file(etc_path)
        && err.kind() != io::ErrorKind::NotFound
    {
        let (code, msg) = map_io_error(&err);
        return err_resp(code, msg);
    }

    if let Err((code, msg)) = run_systemctl(&["daemon-reload"]) {
        return err_resp(code, msg);
    }
    let _ = run_systemctl(&["reset-failed", "--", unit]);
    PrivilegedResponse::Ok
}

fn handle_service_delete_user_root_file(unit: &str, unit_path: &str) -> PrivilegedResponse {
    if !is_valid_service_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid service unit name");
    }
    let path = Path::new(unit_path);
    if !is_valid_deletable_path_in(&USER_ROOT_UNIT_DIRS, path, unit) {
        return err_resp(
            ErrorCode::InvalidRequest,
            "Invalid root-owned user unit path",
        );
    }
    if path.symlink_metadata().is_err() {
        return err_resp(ErrorCode::NotFound, "User service unit file not found");
    }
    match fs::remove_file(path) {
        Ok(()) => PrivilegedResponse::Ok,
        Err(err) => {
            let (code, msg) = map_io_error(&err);
            err_resp(code, msg)
        }
    }
}

fn handle_timer_toggle(
    unit: &str,
    unit_file_state: &str,
    is_static: bool,
    enabled: bool,
) -> PrivilegedResponse {
    if !is_valid_timer_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid timer unit name");
    }

    let res = if enabled {
        if unit_file_state == "masked-runtime" || unit_file_state == "masked" {
            let unmask_res = if unit_file_state == "masked-runtime" {
                run_systemctl(&["unmask", "--runtime", "--", unit])
            } else {
                run_systemctl(&["unmask", "--", unit])
            };
            unmask_res.and_then(|()| {
                let is_now_static = run_clean_cmd(
                    SYSTEMCTL_PATH,
                    &["show", "-p", "UnitFileState", "--value", "--", unit],
                )
                .ok()
                .filter(|o| o.status.success())
                .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "static");
                if is_now_static {
                    run_systemctl(&["start", "--", unit])
                } else {
                    run_systemctl(&["enable", "--now", "--", unit])
                }
            })
        } else if is_static {
            run_systemctl(&["start", "--", unit])
        } else {
            run_systemctl(&["enable", "--now", "--", unit])
        }
    } else if is_static {
        run_systemctl(&["mask", "--now", "--", unit])
    } else if unit_file_state == "enabled-runtime" {
        run_systemctl(&["disable", "--runtime", "--now", "--", unit])
    } else {
        run_systemctl(&["disable", "--now", "--", unit])
    };

    match res {
        Ok(()) => PrivilegedResponse::Ok,
        Err((code, msg)) => err_resp(code, msg),
    }
}

fn handle_timer_delete(unit: &str, fragment_path: &str) -> PrivilegedResponse {
    if !is_valid_timer_unit(unit) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid timer unit name");
    }
    let path = Path::new(fragment_path);
    if !is_valid_custom_system_timer_path(path, unit) {
        return err_resp(
            ErrorCode::AccessDenied,
            "Only custom system timers in /etc/systemd/system can be deleted",
        );
    }
    if is_mask_symlink(path) {
        return err_resp(
            ErrorCode::AccessDenied,
            "Refusing to delete /dev/null mask symlink",
        );
    }
    if path.symlink_metadata().is_err() {
        return err_resp(ErrorCode::NotFound, "Timer unit file not found");
    }

    let _ = run_systemctl(&["stop", "--", unit]);
    let _ = run_systemctl(&["disable", "--", unit]);
    if let Err(err) = fs::remove_file(path) {
        let (code, msg) = map_io_error(&err);
        return err_resp(code, msg);
    }
    if let Err((code, msg)) = run_systemctl(&["daemon-reload"]) {
        return err_resp(code, msg);
    }
    let _ = run_systemctl(&["reset-failed", "--", unit]);
    PrivilegedResponse::Ok
}

fn flock_exclusive(fd: RawFd) -> io::Result<()> {
    loop {
        let rc = unsafe { libc::flock(fd, libc::LOCK_EX) };
        if rc == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.kind() != io::ErrorKind::Interrupted {
            return Err(err);
        }
    }
}

fn toggle_cron_in_place(
    path: &Path,
    raw_line: &str,
    enabled: bool,
    occurrence: usize,
) -> Result<(), (ErrorCode, String)> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| map_io_error(&e))?;

    let meta = file.metadata().map_err(|e| map_io_error(&e))?;
    if !meta.file_type().is_file() {
        return Err((
            ErrorCode::AccessDenied,
            "Cron target is not a regular file".into(),
        ));
    }
    if meta.len() > MAX_CRON_BYTES as u64 {
        return Err((ErrorCode::Failed, "Cron file exceeds maximum size".into()));
    }

    flock_exclusive(file.as_raw_fd()).map_err(|e| map_io_error(&e))?;

    // Re-read after acquiring flock to verify exact current contents.
    file.seek(SeekFrom::Start(0))
        .map_err(|e| map_io_error(&e))?;
    let mut buf = Vec::new();
    (&file)
        .take((MAX_CRON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| map_io_error(&e))?;
    if buf.len() > MAX_CRON_BYTES {
        return Err((ErrorCode::Failed, "Cron file exceeds maximum size".into()));
    }
    let content = String::from_utf8(buf).map_err(|e| {
        (
            ErrorCode::Failed,
            format!("Invalid UTF-8 in cron file: {e}"),
        )
    })?;

    let updated = toggle_cron_line(&content, raw_line, enabled, occurrence)
        .map_err(|e| (ErrorCode::NotFound, e.into()))?;

    file.seek(SeekFrom::Start(0))
        .map_err(|e| map_io_error(&e))?;
    file.write_all(updated.as_bytes())
        .map_err(|e| map_io_error(&e))?;
    file.set_len(updated.len() as u64)
        .map_err(|e| map_io_error(&e))?;
    file.sync_all().map_err(|e| map_io_error(&e))?;
    Ok(())
}

fn toggle_cron_atomic_dir(
    path: &Path,
    raw_line: &str,
    enabled: bool,
    occurrence: usize,
) -> Result<(), (ErrorCode, String)> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .map_err(|e| map_io_error(&e))?;

    let meta = file.metadata().map_err(|e| map_io_error(&e))?;
    if !meta.file_type().is_file() {
        return Err((
            ErrorCode::AccessDenied,
            "Cron target is not a regular file".into(),
        ));
    }
    if meta.len() > MAX_CRON_BYTES as u64 {
        return Err((ErrorCode::Failed, "Cron file exceeds maximum size".into()));
    }
    let orig_mode = (meta.mode() & 0o7777) as libc::mode_t;
    let orig_uid = meta.uid() as libc::uid_t;
    let orig_gid = meta.gid() as libc::gid_t;

    let mut buf = Vec::with_capacity((meta.len() as usize).min(MAX_CRON_BYTES) + 1);
    file.take((MAX_CRON_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| map_io_error(&e))?;
    if buf.len() > MAX_CRON_BYTES {
        return Err((ErrorCode::Failed, "Cron file exceeds maximum size".into()));
    }
    let content = String::from_utf8(buf).map_err(|e| {
        (
            ErrorCode::Failed,
            format!("Invalid UTF-8 in cron file: {e}"),
        )
    })?;

    let updated = toggle_cron_line(&content, raw_line, enabled, occurrence)
        .map_err(|e| (ErrorCode::NotFound, e.into()))?;

    let parent = path.parent().ok_or_else(|| {
        (
            ErrorCode::InvalidRequest,
            "Missing cron parent directory".into(),
        )
    })?;
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| (ErrorCode::InvalidRequest, "Invalid cron filename".into()))?;
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{base}.argus-tmp-{}-{seq}", std::process::id()));

    let mut tmp = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&tmp_path)
        .map_err(|e| map_io_error(&e))?;

    let write_res = (|| -> io::Result<()> {
        tmp.write_all(updated.as_bytes())?;
        if unsafe { libc::fchmod(tmp.as_raw_fd(), orig_mode) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let _ = unsafe { libc::fchown(tmp.as_raw_fd(), orig_uid, orig_gid) };
        tmp.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        drop(tmp);
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error(&err));
    }
    drop(tmp);

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error(&err));
    }
    Ok(())
}

fn handle_system_cron_toggle(
    file: &str,
    raw_line: &str,
    enabled: bool,
    occurrence: usize,
) -> PrivilegedResponse {
    if !is_valid_system_cron_reboot_line(raw_line) {
        return err_resp(ErrorCode::InvalidRequest, "Invalid cron line");
    }
    let path = Path::new(file);
    if !is_valid_system_cron_file(path) {
        return err_resp(ErrorCode::AccessDenied, "Unsupported system cron file path");
    }
    let res = if path == Path::new("/etc/crontab") {
        toggle_cron_in_place(path, raw_line, enabled, occurrence)
    } else {
        toggle_cron_atomic_dir(path, raw_line, enabled, occurrence)
    };
    match res {
        Ok(()) => PrivilegedResponse::Ok,
        Err((code, msg)) => err_resp(code, msg),
    }
}

fn classify_ss_kill_output(code: Option<i32>, stdout: &str, stderr: &str) -> PrivilegedResponse {
    let stderr_trimmed = stderr.trim();
    let lower = stderr_trimmed.to_lowercase();

    if lower.contains("operation not supported")
        || lower.contains("not supported")
        || lower.contains("eopnotsupp")
    {
        return err_resp(ErrorCode::NotSupported, stderr_trimmed);
    }

    if lower.contains("operation not permitted")
        || lower.contains("permission denied")
        || lower.contains("not authorized")
        || lower.contains("access denied")
        || lower.contains("interactive authentication required")
    {
        return err_resp(ErrorCode::AccessDenied, stderr_trimmed);
    }

    if code == Some(0) {
        if !stdout.trim().is_empty() {
            return PrivilegedResponse::Ok;
        }
        if !stderr_trimmed.is_empty() {
            return err_resp(ErrorCode::Failed, stderr_trimmed);
        }
        return err_resp(ErrorCode::NotFound, "Connection not found");
    }

    if stderr_trimmed.is_empty() {
        let detail = code.map_or_else(
            || "ss command failed".to_owned(),
            |c| format!("ss exited with code {c}"),
        );
        err_resp(ErrorCode::Failed, detail)
    } else {
        err_resp(ErrorCode::Failed, stderr_trimmed)
    }
}

fn handle_close_connection(
    ipv6: bool,
    local_ip: &str,
    local_port: u16,
    remote_ip: &str,
    remote_port: u16,
) -> PrivilegedResponse {
    let Ok(local_addr) = local_ip.parse::<IpAddr>() else {
        return err_resp(ErrorCode::InvalidRequest, "Invalid local IP address");
    };
    let Ok(remote_addr) = remote_ip.parse::<IpAddr>() else {
        return err_resp(ErrorCode::InvalidRequest, "Invalid remote IP address");
    };

    let (proto_flag, src_arg, dst_arg) = match (ipv6, local_addr, remote_addr) {
        (false, IpAddr::V4(_), IpAddr::V4(_)) => {
            ("-4", local_addr.to_string(), remote_addr.to_string())
        }
        (true, IpAddr::V6(_), IpAddr::V6(_)) => {
            ("-6", format!("[{local_addr}]"), format!("[{remote_addr}]"))
        }
        _ => {
            return err_resp(
                ErrorCode::InvalidRequest,
                "Address family mismatch for CloseConnection",
            );
        }
    };

    let Some(ss_bin) = SS_CANDIDATES
        .iter()
        .copied()
        .find(|p| Path::new(p).is_file())
    else {
        return err_resp(ErrorCode::Failed, "ss binary not found");
    };

    let sport = format!(":{local_port}");
    let dport = format!(":{remote_port}");
    let args = [
        "-K", "-t", proto_flag, "-H", "-n", "src", &src_arg, "sport", "=", &sport, "dst", &dst_arg,
        "dport", "=", &dport,
    ];

    let output = match run_clean_cmd(ss_bin, &args) {
        Ok(out) => out,
        Err((code, msg)) => return err_resp(code, msg),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    classify_ss_kill_output(output.status.code(), &stdout, &stderr)
}

fn parse_stat_details(stat: &str) -> Option<(char, u64)> {
    let (_, rest) = stat.split_once('(')?;
    let (_, rest) = rest.rsplit_once(')')?;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let start = fields.nth(18)?.parse().ok()?;
    Some((state, start))
}

enum ProcessProbe {
    Alive { state: char, start_time: u64 },
    Missing,
}

fn probe_proc_stat(pid: u32) -> io::Result<ProcessProbe> {
    let path = format!("/proc/{pid}/stat");
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(ProcessProbe::Missing);
        }
        Err(err) => return Err(err),
    };
    let text = String::from_utf8_lossy(&bytes);
    match parse_stat_details(&text) {
        Some((state, start_time)) => Ok(ProcessProbe::Alive { state, start_time }),
        None => Ok(ProcessProbe::Missing),
    }
}

fn is_process_gone_or_reused(pid: u32, expected_start: u64) -> io::Result<bool> {
    match probe_proc_stat(pid)? {
        ProcessProbe::Missing => Ok(true),
        ProcessProbe::Alive { state, start_time } => {
            Ok(state == 'Z' || state == 'X' || start_time != expected_start)
        }
    }
}

fn end_single_process(spec: EndProcessSpec, peer_pid: libc::pid_t) -> EndProcessItemResult {
    let pid = spec.pid;
    if pid <= 1
        || pid > i32::MAX as u32
        || pid == std::process::id()
        || (peer_pid > 0 && pid == peer_pid as u32)
    {
        return EndProcessItemResult {
            pid,
            outcome: EndProcessOutcome::Refused,
            message: Some("Refused protected or caller PID".into()),
        };
    }

    let expected_start = match probe_proc_stat(pid) {
        Ok(ProcessProbe::Missing) => {
            return EndProcessItemResult {
                pid,
                outcome: EndProcessOutcome::NotFound,
                message: None,
            };
        }
        Ok(ProcessProbe::Alive { state, start_time }) => {
            if spec.start_time != 0 && start_time != spec.start_time {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::Stale,
                    message: None,
                };
            }
            if state == 'Z' || state == 'X' {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::NotFound,
                    message: None,
                };
            }
            if spec.start_time != 0 {
                spec.start_time
            } else {
                start_time
            }
        }
        Err(err) => {
            return EndProcessItemResult {
                pid,
                outcome: EndProcessOutcome::Error,
                message: Some(err.to_string()),
            };
        }
    };

    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    if rc != 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH) {
            return EndProcessItemResult {
                pid,
                outcome: EndProcessOutcome::NotFound,
                message: None,
            };
        }
        if matches!(is_process_gone_or_reused(pid, expected_start), Ok(true)) {
            return EndProcessItemResult {
                pid,
                outcome: EndProcessOutcome::Ok,
                message: None,
            };
        }
        return EndProcessItemResult {
            pid,
            outcome: EndProcessOutcome::Error,
            message: Some(err.to_string()),
        };
    }

    for _ in 0..KILL_TERM_POLL_ATTEMPTS {
        thread::sleep(KILL_POLL_INTERVAL);
        match is_process_gone_or_reused(pid, expected_start) {
            Ok(true) => {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::Ok,
                    message: None,
                };
            }
            Ok(false) => {}
            Err(err) => {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::Error,
                    message: Some(err.to_string()),
                };
            }
        }
    }

    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
    if rc != 0 {
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::ESRCH)
            || matches!(is_process_gone_or_reused(pid, expected_start), Ok(true))
        {
            return EndProcessItemResult {
                pid,
                outcome: EndProcessOutcome::Ok,
                message: None,
            };
        }
        return EndProcessItemResult {
            pid,
            outcome: EndProcessOutcome::Error,
            message: Some(err.to_string()),
        };
    }

    for i in 0..KILL_RECHECK_ATTEMPTS {
        match is_process_gone_or_reused(pid, expected_start) {
            Ok(true) => {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::Ok,
                    message: None,
                };
            }
            Ok(false) => {}
            Err(err) => {
                return EndProcessItemResult {
                    pid,
                    outcome: EndProcessOutcome::Error,
                    message: Some(err.to_string()),
                };
            }
        }
        if i + 1 < KILL_RECHECK_ATTEMPTS {
            thread::sleep(KILL_POLL_INTERVAL);
        }
    }

    EndProcessItemResult {
        pid,
        outcome: EndProcessOutcome::Error,
        message: Some("Process still running after SIGKILL".into()),
    }
}

fn handle_end_processes(targets: &[EndProcessSpec], peer_pid: libc::pid_t) -> PrivilegedResponse {
    if targets.is_empty() || targets.len() > MAX_END_PROCESS_BATCH {
        return err_resp(
            ErrorCode::InvalidRequest,
            "Invalid number of targets for EndProcesses",
        );
    }
    let mut seen = HashSet::with_capacity(targets.len());
    let mut results = Vec::with_capacity(targets.len());
    for &spec in targets {
        if !seen.insert(spec.pid) {
            continue;
        }
        results.push(end_single_process(spec, peer_pid));
    }
    PrivilegedResponse::EndProcessesResult { results }
}

fn dispatch_request(
    req: PrivilegedRequest,
    cred: PeerCred,
    peer_authorized_manage: bool,
    reader: &Mutex<CachedReader>,
) -> PrivilegedResponse {
    match req {
        PrivilegedRequest::Ping => PrivilegedResponse::Pong {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            protocol: PROTOCOL_VERSION,
            peer_authorized_manage,
        },
        PrivilegedRequest::ReadRapl => {
            let snapshot = reader
                .lock()
                .ok()
                .and_then(|mut guard| guard.sample(Instant::now()));
            PrivilegedResponse::Rapl { snapshot }
        }
        other => {
            if !peer_authorized_manage {
                return err_resp(
                    ErrorCode::Unauthorized,
                    "Caller is not authorized for privileged management operations",
                );
            }
            match other {
                PrivilegedRequest::ServiceControl { unit, action } => {
                    handle_service_control(&unit, action)
                }
                PrivilegedRequest::ServiceSetStartType {
                    unit,
                    unit_file_state,
                    current_disabled,
                    target,
                } => {
                    handle_service_set_start_type(&unit, &unit_file_state, current_disabled, target)
                }
                PrivilegedRequest::ServiceDeleteSystem {
                    unit,
                    fragment_path,
                } => handle_service_delete_system(&unit, fragment_path.as_deref()),
                PrivilegedRequest::ServiceDeleteUserRootFile { unit, unit_path } => {
                    handle_service_delete_user_root_file(&unit, &unit_path)
                }
                PrivilegedRequest::TimerToggle {
                    unit,
                    unit_file_state,
                    is_static,
                    enabled,
                } => handle_timer_toggle(&unit, &unit_file_state, is_static, enabled),
                PrivilegedRequest::TimerDelete {
                    unit,
                    fragment_path,
                } => handle_timer_delete(&unit, &fragment_path),
                PrivilegedRequest::SystemCronToggle {
                    file,
                    raw_line,
                    enabled,
                    occurrence,
                } => handle_system_cron_toggle(&file, &raw_line, enabled, occurrence),
                PrivilegedRequest::CloseConnection {
                    ipv6,
                    local_ip,
                    local_port,
                    remote_ip,
                    remote_port,
                } => handle_close_connection(ipv6, &local_ip, local_port, &remote_ip, remote_port),
                PrivilegedRequest::EndProcesses { targets } => {
                    handle_end_processes(&targets, cred.pid)
                }
                PrivilegedRequest::Ping | PrivilegedRequest::ReadRapl => unreachable!(),
            }
        }
    }
}

fn write_response(stream: &mut UnixStream, resp: &PrivilegedResponse) {
    let mut payload = match serde_json::to_vec(resp) {
        Ok(bytes) => bytes,
        Err(_) => serde_json::to_vec(&err_resp(ErrorCode::Failed, "Failed to serialize response"))
            .unwrap_or_default(),
    };
    if payload.len() + 1 > MAX_RESPONSE_BYTES
        && let PrivilegedResponse::EndProcessesResult { results } = resp
    {
        let compact = PrivilegedResponse::EndProcessesResult {
            results: results
                .iter()
                .map(|item| EndProcessItemResult {
                    pid: item.pid,
                    outcome: item.outcome,
                    message: None,
                })
                .collect(),
        };
        if let Ok(bytes) = serde_json::to_vec(&compact) {
            payload = bytes;
        }
    }
    if payload.len() + 1 > MAX_RESPONSE_BYTES {
        payload = serde_json::to_vec(&err_resp(
            ErrorCode::Failed,
            "Response exceeds maximum wire size",
        ))
        .unwrap_or_default();
    }
    payload.push(b'\n');
    let _ = stream.write_all(&payload);
    let _ = stream.flush();
}

fn handle_client(
    mut stream: UnixStream,
    cred: PeerCred,
    peer_authorized_manage: bool,
    reader: &Mutex<CachedReader>,
) {
    let _ = stream.set_read_timeout(Some(CLIENT_READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));

    let mut buf = Vec::new();
    let read_res = {
        let mut limited = BufReader::new(&stream).take((MAX_REQUEST_BYTES + 1) as u64);
        limited.read_until(b'\n', &mut buf)
    };
    match read_res {
        Ok(0) => return,
        Ok(_) => {
            if buf.len() > MAX_REQUEST_BYTES {
                write_response(
                    &mut stream,
                    &err_resp(ErrorCode::InvalidRequest, "Request exceeds size limit"),
                );
                return;
            }
        }
        Err(_) => return,
    }

    let without_lf = buf.strip_suffix(b"\n").unwrap_or(&buf);
    let trimmed = without_lf.strip_suffix(b"\r").unwrap_or(without_lf);
    if trimmed.is_empty() {
        write_response(
            &mut stream,
            &err_resp(ErrorCode::InvalidRequest, "Empty request"),
        );
        return;
    }

    let resp = match serde_json::from_slice::<PrivilegedRequest>(trimmed) {
        Ok(req) => dispatch_request(req, cred, peer_authorized_manage, reader),
        Err(err) => err_resp(
            ErrorCode::InvalidRequest,
            format!("Invalid JSON request: {err}"),
        ),
    };
    write_response(&mut stream, &resp);
}

struct ActiveConnectionGuard(Arc<AtomicUsize>);

impl Drop for ActiveConnectionGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn serve_listener(
    listener: &UnixListener,
    reader: Arc<Mutex<CachedReader>>,
    idle_timeout: Duration,
    should_stop: impl Fn() -> bool,
) -> Result<(), String> {
    serve_listener_with_policy(
        listener,
        reader,
        idle_timeout,
        peer_uid_allowed,
        |cred| check_manage_authorized(cred, Path::new(CONFIG_PATH)),
        should_stop,
    )
}

fn serve_listener_with_policy(
    listener: &UnixListener,
    reader: Arc<Mutex<CachedReader>>,
    idle_timeout: Duration,
    uid_allowed: impl Fn(u32) -> bool,
    manage_allowed: impl Fn(PeerCred) -> bool + Send + Sync + 'static,
    should_stop: impl Fn() -> bool,
) -> Result<(), String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to set listener non-blocking: {e}"))?;
    let idle_ms = idle_timeout.as_millis().min(u64::MAX as u128) as u64;
    let last_activity_ms = Arc::new(AtomicU64::new(monotonic_ms()));
    let active_connections = Arc::new(AtomicUsize::new(0));
    let manage_allowed = Arc::new(manage_allowed);

    loop {
        if should_stop() {
            return Ok(());
        }
        let active = active_connections.load(Ordering::Acquire);
        let now_ms = monotonic_ms();
        let last_ms = last_activity_ms.load(Ordering::Acquire);
        let elapsed_ms = now_ms.saturating_sub(last_ms);
        if active == 0 && elapsed_ms >= idle_ms {
            return Ok(());
        }
        let wait_ms = if active > 0 {
            idle_ms.min(100).max(1) as i32
        } else {
            idle_ms
                .saturating_sub(elapsed_ms)
                .min(POLL_SLICE_MS as u64)
                .max(1) as i32
        };
        let mut pfd = libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, wait_ms) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("poll failed: {err}"));
        }
        if rc == 0 {
            continue;
        }
        if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            return Err("Listening socket closed unexpectedly".into());
        }
        if (pfd.revents & libc::POLLIN) == 0 {
            continue;
        }
        for _ in 0..32 {
            match listener.accept() {
                Ok((stream, _)) => {
                    if let Some(cred) = peer_cred(stream.as_raw_fd())
                        && uid_allowed(cred.uid)
                    {
                        let mut reserved = false;
                        let mut cur = active_connections.load(Ordering::Acquire);
                        while cur < MAX_ACTIVE_CONNECTIONS {
                            match active_connections.compare_exchange_weak(
                                cur,
                                cur + 1,
                                Ordering::AcqRel,
                                Ordering::Acquire,
                            ) {
                                Ok(_) => {
                                    reserved = true;
                                    break;
                                }
                                Err(actual) => cur = actual,
                            }
                        }
                        if !reserved {
                            let mut s = stream;
                            let _ = s.set_write_timeout(Some(Duration::from_millis(100)));
                            write_response(
                                &mut s,
                                &err_resp(
                                    ErrorCode::Failed,
                                    "Server busy: too many concurrent connections",
                                ),
                            );
                            continue;
                        }
                        last_activity_ms.store(monotonic_ms(), Ordering::Release);
                        let reader_cloned = Arc::clone(&reader);
                        let active_cloned = Arc::clone(&active_connections);
                        let activity_cloned = Arc::clone(&last_activity_ms);
                        let manage_cloned = Arc::clone(&manage_allowed);
                        let spawn_res =
                            thread::Builder::new()
                                .name("argus-priv-req".into())
                                .spawn(move || {
                                    let _guard = ActiveConnectionGuard(active_cloned);
                                    let authorized_manage = manage_cloned(cred);
                                    handle_client(stream, cred, authorized_manage, &reader_cloned);
                                    activity_cloned.store(monotonic_ms(), Ordering::Release);
                                });
                        if spawn_res.is_err() {
                            active_connections.fetch_sub(1, Ordering::AcqRel);
                        }
                    } else {
                        let _ = stream.shutdown(Shutdown::Both);
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::ConnectionAborted
                            | io::ErrorKind::ConnectionReset
                    ) =>
                {
                    continue;
                }
                Err(err) => return Err(format!("accept failed: {err}")),
            }
        }
    }
}

fn main() {
    let _ = std::hint::black_box(BINARY_MARKER);
    if env::args_os().len() != 1 {
        eprintln!("argus-privileged-helper does not accept command-line arguments");
        std::process::exit(2);
    }
    install_signal_handlers();
    let listener = match systemd_activated_listener() {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };
    let reader = Arc::new(Mutex::new(CachedReader::new(
        RaplPaths::system(),
        MIN_RAPL_SAMPLE_INTERVAL,
    )));
    if let Err(err) = serve_listener(&listener, reader, IDLE_TIMEOUT, || {
        SHUTDOWN.load(Ordering::Relaxed)
    }) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use privileged_proto::{PrivilegedConfig, render_config};
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "argus-privileged-helper-test-{}-{}-{}",
            tag,
            std::process::id(),
            monotonic_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mock_rapl_paths(root: &Path, with_core: bool) -> RaplPaths {
        let pkg_dir = root.join("intel-rapl:0");
        let core_dir = root.join("intel-rapl:0:0");
        fs::create_dir_all(&pkg_dir).unwrap();
        fs::write(pkg_dir.join("name"), "package-0\n").unwrap();
        fs::write(pkg_dir.join("energy_uj"), "1000000\n").unwrap();
        fs::write(pkg_dir.join("max_energy_range_uj"), "262143328850\n").unwrap();
        if with_core {
            fs::create_dir_all(&core_dir).unwrap();
            fs::write(core_dir.join("name"), "core\n").unwrap();
            fs::write(core_dir.join("energy_uj"), "500000\n").unwrap();
            fs::write(core_dir.join("max_energy_range_uj"), "262143328850\n").unwrap();
        }
        RaplPaths {
            pkg_name: pkg_dir.join("name"),
            pkg_energy: pkg_dir.join("energy_uj"),
            pkg_max_range: pkg_dir.join("max_energy_range_uj"),
            core_name: core_dir.join("name"),
            core_energy: core_dir.join("energy_uj"),
            core_max_range: core_dir.join("max_energy_range_uj"),
        }
    }

    fn current_uid() -> u32 {
        unsafe { libc::geteuid() }
    }

    #[test]
    fn cached_rapl_reader_rate_limits_and_rejects_symlinks() {
        let dir = temp_dir("rapl");
        let paths = mock_rapl_paths(&dir, true);
        let energy_file = paths.pkg_energy.clone();
        let mut reader = CachedReader::new(paths, Duration::from_millis(500));

        let t0 = Instant::now();
        let first = reader.sample(t0).unwrap();
        assert_eq!(first.pkg_uj, 1_000_000);
        assert_eq!(first.core_uj, Some(500_000));

        fs::write(&energy_file, "2000000\n").unwrap();
        assert_eq!(reader.sample(t0 + Duration::from_millis(200)), Some(first));
        assert_eq!(
            reader
                .sample(t0 + Duration::from_millis(600))
                .unwrap()
                .pkg_uj,
            2_000_000
        );

        let decoy = dir.join("decoy");
        fs::write(&decoy, "9999999\n").unwrap();
        fs::remove_file(&energy_file).unwrap();
        symlink(&decoy, &energy_file).unwrap();
        assert_eq!(reader.sample(t0 + Duration::from_millis(1200)), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn peer_auth_validates_config_uid_exe_and_permissions() {
        let dir = temp_dir("auth");
        let exe = fs::canonicalize(env::current_exe().unwrap()).unwrap();
        let exe_str = exe.to_str().unwrap().to_owned();
        let uid = current_uid();
        let pid = std::process::id() as libc::pid_t;
        let cred = PeerCred { pid, uid };

        let cfg_path = dir.join("privileged.conf");
        let cfg = PrivilegedConfig {
            authorized_uid: uid,
            authorized_exe: exe_str.clone(),
        };
        fs::write(&cfg_path, render_config(&cfg)).unwrap();
        fs::set_permissions(&cfg_path, fs::Permissions::from_mode(0o644)).unwrap();

        struct RestoreExeMode {
            path: PathBuf,
            orig_mode: u32,
        }
        impl Drop for RestoreExeMode {
            fn drop(&mut self) {
                let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(self.orig_mode));
            }
        }

        let orig_exe_mode = fs::metadata(&exe).unwrap().permissions().mode();
        let _restore_guard = if (orig_exe_mode & 0o022) != 0 {
            // Group/world-writable peer binaries must be rejected.
            assert!(!check_manage_authorized_inner(cred, &cfg_path, false));
            fs::set_permissions(&exe, fs::Permissions::from_mode(orig_exe_mode & !0o022)).unwrap();
            Some(RestoreExeMode {
                path: exe.clone(),
                orig_mode: orig_exe_mode,
            })
        } else {
            None
        };

        if uid != 0 {
            // Non-root-owned config must fail production root-owner check.
            assert!(!check_manage_authorized(cred, &cfg_path));
        }
        assert!(check_manage_authorized_inner(cred, &cfg_path, false));

        // Group/world-writable config must be rejected.
        fs::set_permissions(&cfg_path, fs::Permissions::from_mode(0o664)).unwrap();
        assert!(!check_manage_authorized_inner(cred, &cfg_path, false));
        fs::set_permissions(&cfg_path, fs::Permissions::from_mode(0o644)).unwrap();

        // Symlink config must be rejected via O_NOFOLLOW.
        let link_cfg = dir.join("link.conf");
        symlink(&cfg_path, &link_cfg).unwrap();
        assert!(!check_manage_authorized_inner(cred, &link_cfg, false));

        // Mismatched UID must be rejected.
        if uid != 0 {
            let other_uid = PrivilegedConfig {
                authorized_uid: uid + 1,
                authorized_exe: exe_str.clone(),
            };
            fs::write(&cfg_path, render_config(&other_uid)).unwrap();
            assert!(!check_manage_authorized_inner(cred, &cfg_path, false));

            // Mismatched exe must be rejected.
            let other_exe = PrivilegedConfig {
                authorized_uid: uid,
                authorized_exe: "/bin/true".into(),
            };
            fs::write(&cfg_path, render_config(&other_exe)).unwrap();
            assert!(!check_manage_authorized_inner(cred, &cfg_path, false));
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cron_in_place_and_atomic_dir_preserve_mode_and_handle_errors() {
        let dir = temp_dir("cron");
        let crontab_sim = dir.join("crontab");
        fs::write(
            &crontab_sim,
            "# system\n@reboot root /usr/bin/a\n@reboot root /usr/bin/b\n",
        )
        .unwrap();
        fs::set_permissions(&crontab_sim, fs::Permissions::from_mode(0o640)).unwrap();

        toggle_cron_in_place(&crontab_sim, "@reboot root /usr/bin/b", false, 0).unwrap();
        let updated = fs::read_to_string(&crontab_sim).unwrap();
        assert_eq!(
            updated,
            "# system\n@reboot root /usr/bin/a\n# argus-disabled: @reboot root /usr/bin/b\n"
        );
        assert_eq!(
            fs::metadata(&crontab_sim).unwrap().permissions().mode() & 0o777,
            0o640
        );

        let crond_file = dir.join("my-job");
        fs::write(&crond_file, "@reboot root /usr/bin/job\n").unwrap();
        fs::set_permissions(&crond_file, fs::Permissions::from_mode(0o644)).unwrap();

        toggle_cron_atomic_dir(&crond_file, "@reboot root /usr/bin/job", false, 0).unwrap();
        assert_eq!(
            fs::read_to_string(&crond_file).unwrap(),
            "# argus-disabled: @reboot root /usr/bin/job\n"
        );
        assert_eq!(
            fs::metadata(&crond_file).unwrap().permissions().mode() & 0o777,
            0o644
        );

        // Missing entry returns NotFound without altering file.
        let err = toggle_cron_atomic_dir(&crond_file, "@reboot root /usr/bin/nope", false, 0)
            .unwrap_err();
        assert_eq!(err.0, ErrorCode::NotFound);

        // Symlink target is rejected by O_NOFOLLOW.
        let link = dir.join("cron-link");
        symlink(&crond_file, &link).unwrap();
        assert!(toggle_cron_in_place(&link, "@reboot root /usr/bin/job", true, 0).is_err());
        assert!(toggle_cron_atomic_dir(&link, "@reboot root /usr/bin/job", true, 0).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn socket_dispatch_serves_ping_rapl_unauthorized_and_exits_on_idle() {
        let dir = temp_dir("sock");
        let sock_path = dir.join("privileged.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let paths = mock_rapl_paths(&dir, false);
        let stop = AtomicBool::new(false);

        let server = thread::spawn(move || {
            let reader = Arc::new(Mutex::new(CachedReader::new(
                paths,
                Duration::from_millis(200),
            )));
            serve_listener_with_policy(
                &listener,
                reader,
                Duration::from_millis(250),
                |_| true,
                |_| false,
                || stop.load(Ordering::Relaxed),
            )
        });

        let send = |req: &PrivilegedRequest| -> PrivilegedResponse {
            let mut stream = UnixStream::connect(&sock_path).unwrap();
            let mut payload = serde_json::to_vec(req).unwrap();
            payload.push(b'\n');
            stream.write_all(&payload).unwrap();
            stream.shutdown(Shutdown::Write).unwrap();
            let mut resp = String::new();
            stream.read_to_string(&mut resp).unwrap();
            serde_json::from_str(resp.trim()).unwrap()
        };

        match send(&PrivilegedRequest::Ping) {
            PrivilegedResponse::Pong {
                protocol,
                peer_authorized_manage,
                ..
            } => {
                assert_eq!(protocol, PROTOCOL_VERSION);
                assert!(!peer_authorized_manage);
            }
            other => panic!("unexpected ping response: {other:?}"),
        }

        match send(&PrivilegedRequest::ReadRapl) {
            PrivilegedResponse::Rapl { snapshot: Some(s) } => {
                assert_eq!(s.pkg_uj, 1_000_000);
                assert_eq!(s.core_uj, None);
            }
            other => panic!("unexpected rapl response: {other:?}"),
        }

        match send(&PrivilegedRequest::ServiceControl {
            unit: "nginx.service".into(),
            action: ServiceControlAction::Restart,
        }) {
            PrivilegedResponse::Error {
                code: ErrorCode::Unauthorized,
                ..
            } => {}
            other => panic!("unexpected unauthorized response: {other:?}"),
        }

        server.join().unwrap().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_connections_do_not_block_ping_and_delay_idle_exit() {
        let dir = temp_dir("concurrent");
        let sock_path = dir.join("privileged.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let paths = mock_rapl_paths(&dir, false);
        let stop = AtomicBool::new(false);

        let server = thread::spawn(move || {
            let reader = Arc::new(Mutex::new(CachedReader::new(
                paths,
                Duration::from_millis(200),
            )));
            serve_listener_with_policy(
                &listener,
                reader,
                Duration::from_millis(180),
                |_| true,
                |_| false,
                || stop.load(Ordering::Relaxed),
            )
        });

        // Connect a slow client that doesn't send immediately; worker times out at 500ms.
        let slow_stream = UnixStream::connect(&sock_path).unwrap();

        // While slow_stream is held open, Ping on another connection must respond immediately.
        let mut fast = UnixStream::connect(&sock_path).unwrap();
        fast.set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let mut payload = serde_json::to_vec(&PrivilegedRequest::Ping).unwrap();
        payload.push(b'\n');
        fast.write_all(&payload).unwrap();
        fast.shutdown(Shutdown::Write).unwrap();
        let mut resp = String::new();
        fast.read_to_string(&mut resp).unwrap();
        assert!(matches!(
            serde_json::from_str::<PrivilegedResponse>(resp.trim()).unwrap(),
            PrivilegedResponse::Pong { .. }
        ));

        // Even after idle_timeout (180ms), server must still be alive while slow_stream's worker is active.
        thread::sleep(Duration::from_millis(220));
        assert!(!server.is_finished());

        drop(slow_stream);
        server.join().unwrap().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn system_cron_toggle_rejects_non_reboot_lines() {
        match handle_system_cron_toggle("/etc/crontab", "PATH=/usr/bin:/bin", false, 0) {
            PrivilegedResponse::Error {
                code: ErrorCode::InvalidRequest,
                ..
            } => {}
            other => panic!("unexpected response: {other:?}"),
        }
        match handle_system_cron_toggle("/etc/crontab", "0 5 * * * root /bin/true", false, 0) {
            PrivilegedResponse::Error {
                code: ErrorCode::InvalidRequest,
                ..
            } => {}
            other => panic!("unexpected response: {other:?}"),
        }
    }

    #[test]
    fn stat_parser_handles_spaces_and_parens_in_comm() {
        let stat = "1234 (my (weird) proc) S 1 1234 1234 0 -1 4194304 10 0 0 0 1 0 0 0 20 0 1 0 987654 100 10 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0";
        assert_eq!(parse_stat_details(stat), Some(('S', 987654)));
    }
}
