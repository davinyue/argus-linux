#![cfg(target_os = "linux")]

#[path = "../rapl_proto.rs"]
mod rapl_proto;

use rapl_proto::{
    CORE_ENERGY_PATH, CORE_MAX_RANGE_PATH, CORE_NAME_PATH, HELPER_BINARY_MARKER, IDLE_TIMEOUT,
    MIN_SAMPLE_INTERVAL, PKG_ENERGY_PATH, PKG_MAX_RANGE_PATH, PKG_NAME_PATH, RaplSnapshot,
    format_snapshot, peer_uid_allowed,
};
use std::{
    env,
    ffi::CString,
    fs::File,
    io::{self, Read, Write},
    mem,
    net::Shutdown,
    os::{
        fd::{AsRawFd, FromRawFd, RawFd},
        unix::{ffi::OsStrExt, net::UnixListener},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const SD_LISTEN_FDS_START: RawFd = 3;
const MAX_SYSFS_BYTES: usize = 64;
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_millis(200);
const POLL_SLICE_MS: i32 = 1000;

#[used]
static BINARY_MARKER: &[u8] = HELPER_BINARY_MARKER;

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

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

    fn read_snapshot(&self, stamp_ms: u64) -> Option<RaplSnapshot> {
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
        Some(RaplSnapshot {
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
    cached: Option<(Instant, RaplSnapshot)>,
}

impl CachedReader {
    fn new(paths: RaplPaths, min_interval: Duration) -> Self {
        Self {
            paths,
            min_interval,
            cached: None,
        }
    }

    fn sample(&mut self, now: Instant) -> Option<RaplSnapshot> {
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

fn peer_uid(fd: RawFd) -> Option<u32> {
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
    (rc == 0 && len as usize == mem::size_of::<libc::ucred>()).then_some(cred.uid)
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
        return Err("argus-rapl-helper must be started via systemd socket activation".into());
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

fn serve_listener(
    listener: &UnixListener,
    reader: &mut CachedReader,
    idle_timeout: Duration,
    should_stop: impl Fn() -> bool,
) -> Result<(), String> {
    serve_listener_with_policy(
        listener,
        reader,
        idle_timeout,
        peer_uid_allowed,
        should_stop,
    )
}

fn serve_listener_with_policy(
    listener: &UnixListener,
    reader: &mut CachedReader,
    idle_timeout: Duration,
    uid_allowed: impl Fn(u32) -> bool,
    should_stop: impl Fn() -> bool,
) -> Result<(), String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to set listener non-blocking: {e}"))?;
    let mut last_activity = Instant::now();
    loop {
        if should_stop() {
            return Ok(());
        }
        let remaining = idle_timeout.saturating_sub(last_activity.elapsed());
        if remaining.is_zero() {
            return Ok(());
        }
        let wait_ms = remaining.as_millis().min(POLL_SLICE_MS as u128) as i32;
        let mut pfd = libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, wait_ms.max(1)) };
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
                Ok((mut stream, _)) => {
                    if peer_uid(stream.as_raw_fd()).is_some_and(&uid_allowed) {
                        // Only extend idle window for authorized clients so unauthorized
                        // accounts cannot pin the helper alive indefinitely.
                        last_activity = Instant::now();
                        if let Some(snapshot) = reader.sample(Instant::now()) {
                            let _ = stream.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT));
                            let payload = format_snapshot(&snapshot);
                            let _ = stream.write_all(payload.as_bytes());
                        }
                    }
                    let _ = stream.shutdown(Shutdown::Both);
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
        eprintln!("argus-rapl-helper does not accept command-line arguments");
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
    let mut reader = CachedReader::new(RaplPaths::system(), MIN_SAMPLE_INTERVAL);
    if let Err(err) = serve_listener(&listener, &mut reader, IDLE_TIMEOUT, || {
        SHUTDOWN.load(Ordering::Relaxed)
    }) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapl_proto::parse_snapshot;
    use std::{
        fs,
        os::unix::{fs::symlink, net::UnixStream},
        thread,
    };

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "argus-rapl-helper-test-{}-{}-{}",
            tag,
            std::process::id(),
            monotonic_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mock_paths(root: &Path, with_core: bool) -> RaplPaths {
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

    #[test]
    fn cached_reader_rate_limits_and_rejects_symlinks() {
        let dir = temp_dir("cache");
        let paths = mock_paths(&dir, true);
        let energy_file = paths.pkg_energy.clone();
        let mut reader = CachedReader::new(paths, Duration::from_millis(500));

        let t0 = Instant::now();
        let first = reader.sample(t0).unwrap();
        assert_eq!(first.pkg_uj, 1_000_000);
        assert_eq!(first.core_uj, Some(500_000));
        assert_eq!(first.pkg_max_uj, Some(262_143_328_850));

        // Update file within rate-limit window; cached snapshot must remain unchanged.
        fs::write(&energy_file, "2000000\n").unwrap();
        let cached = reader.sample(t0 + Duration::from_millis(200)).unwrap();
        assert_eq!(cached, first);

        // Once the rate-limit window elapses, reader refreshes from sysfs.
        let refreshed = reader.sample(t0 + Duration::from_millis(600)).unwrap();
        assert_eq!(refreshed.pkg_uj, 2_000_000);

        // Replacing energy_uj with a symlink must be rejected via O_NOFOLLOW.
        let target = dir.join("decoy");
        fs::write(&target, "9999999\n").unwrap();
        fs::remove_file(&energy_file).unwrap();
        symlink(&target, &energy_file).unwrap();
        assert_eq!(reader.sample(t0 + Duration::from_millis(1200)), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn socket_server_serves_snapshot_and_exits_on_idle_timeout() {
        let dir = temp_dir("sock");
        let sock_path = dir.join("rapl.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let paths = mock_paths(&dir, false);
        let stop = AtomicBool::new(false);

        let server = thread::spawn(move || {
            let mut reader = CachedReader::new(paths, Duration::from_millis(200));
            serve_listener(&listener, &mut reader, Duration::from_millis(180), || {
                stop.load(Ordering::Relaxed)
            })
        });

        // Early-closing client must not crash the server loop.
        let early = UnixStream::connect(&sock_path).unwrap();
        drop(early);

        let mut client = UnixStream::connect(&sock_path).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        let snap = parse_snapshot(&response).expect("valid v1 snapshot");
        assert_eq!(snap.pkg_uj, 1_000_000);
        assert_eq!(snap.core_uj, None);

        // Server exits cleanly after the idle window without requiring a signal.
        server.join().unwrap().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejected_peer_connections_do_not_extend_idle_timeout() {
        let dir = temp_dir("reject-idle");
        let sock_path = dir.join("rapl.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let paths = mock_paths(&dir, false);
        let stop = AtomicBool::new(false);
        let started = Instant::now();

        let server = thread::spawn(move || {
            let mut reader = CachedReader::new(paths, Duration::from_millis(200));
            serve_listener_with_policy(
                &listener,
                &mut reader,
                Duration::from_millis(160),
                |_| false,
                || stop.load(Ordering::Relaxed),
            )
        });

        // Repeatedly poke the socket as a rejected peer past the idle window.
        for _ in 0..4 {
            if let Ok(mut client) = UnixStream::connect(&sock_path) {
                let mut response = String::new();
                let _ = client.read_to_string(&mut response);
                assert!(response.is_empty());
            }
            thread::sleep(Duration::from_millis(60));
        }

        server.join().unwrap().unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        let _ = fs::remove_dir_all(&dir);
    }
}
