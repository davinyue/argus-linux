use crate::rapl_proto::{
    HELPER_BINARY_MARKER, LOCAL_HELPER_PATH, LOCAL_SERVICE_UNIT_PATH, LOCAL_SOCKET_UNIT_PATH,
    MAX_RESPONSE_BYTES, PACKAGED_HELPER_PATH, PACKAGED_SERVICE_UNIT_PATH,
    PACKAGED_SOCKET_UNIT_PATH, PKG_ENERGY_PATH, PKG_NAME_PATH, RaplSnapshot, SOCKET_PATH,
    parse_snapshot, render_service_unit, render_socket_unit,
};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

pub const INSTALL: &str = "--install-rapl-support";
const UNIT_SIGNATURE: &str = "Description=Argus Read-Only CPU RAPL Energy";
const SOCKET_READ_TIMEOUT: Duration = Duration::from_millis(500);
const COLD_START_ATTEMPTS: usize = 4;
const COLD_START_DELAY: Duration = Duration::from_millis(250);
const MAX_HELPER_BYTES: usize = 16 * 1024 * 1024;
const MAX_UNIT_BYTES: usize = 64 * 1024;
const SOCKET_UNIT_NAME: &str = "argus-rapl.socket";
const SERVICE_UNIT_NAME: &str = "argus-rapl.service";

static RETRY_RESET: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Hidden,
    Offer,
    Enabling,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaplStatus {
    DirectReadable,
    PrivilegedService,
    RaplService,
    AvailableToEnable,
    Unavailable,
    Unsupported,
}

/// Signal `cpu.rs` to probe the RAPL socket immediately on the next tick.
pub fn reset_retry() {
    RETRY_RESET.store(true, Ordering::Release);
}

pub fn take_retry_reset() -> bool {
    RETRY_RESET.swap(false, Ordering::AcqRel)
}

pub fn read_via_socket() -> Option<RaplSnapshot> {
    read_via_socket_at(Path::new(SOCKET_PATH))
}

pub(crate) fn read_via_socket_at(path: &Path) -> Option<RaplSnapshot> {
    if !path.exists() {
        return None;
    }
    let stream = UnixStream::connect(path).ok()?;
    let _ = stream.set_read_timeout(Some(SOCKET_READ_TIMEOUT));
    let mut response = String::new();
    stream
        .take(MAX_RESPONSE_BYTES as u64)
        .read_to_string(&mut response)
        .ok()?;
    parse_snapshot(&response)
}

fn wait_for_socket_ready() -> bool {
    for attempt in 0..COLD_START_ATTEMPTS {
        if read_via_socket().is_some() {
            return true;
        }
        if attempt + 1 < COLD_START_ATTEMPTS {
            thread::sleep(COLD_START_DELAY);
        }
    }
    false
}

fn has_package_rapl() -> bool {
    fs::read_to_string(PKG_NAME_PATH).is_ok_and(|v| v.trim() == "package-0")
}

fn direct_readable() -> bool {
    fs::read_to_string(PKG_ENERGY_PATH)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .is_some()
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

fn systemd_available() -> bool {
    Path::new("/run/systemd/system").is_dir()
        && Path::new("/usr/bin/systemctl").is_file()
        && Path::new("/usr/bin/pkexec").is_file()
}

fn packaged_units_ready() -> bool {
    is_regular_file(Path::new(PACKAGED_HELPER_PATH))
        && is_regular_file(Path::new(PACKAGED_SOCKET_UNIT_PATH))
        && is_regular_file(Path::new(PACKAGED_SERVICE_UNIT_PATH))
}

fn has_local_unit_override() -> bool {
    Path::new(LOCAL_SOCKET_UNIT_PATH).exists() || Path::new(LOCAL_SERVICE_UNIT_PATH).exists()
}

fn find_sibling_helper_from(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let direct = dir.join("argus-rapl-helper");
    if is_regular_file(&direct) {
        return Some(direct);
    }
    let libexec = dir.parent()?.join("libexec").join("argus-rapl-helper");
    if is_regular_file(&libexec) {
        return Some(libexec);
    }
    None
}

fn find_sibling_helper() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    find_sibling_helper_from(&exe)
}

pub fn status() -> RaplStatus {
    if !has_package_rapl() {
        RaplStatus::Unsupported
    } else if direct_readable() {
        RaplStatus::DirectReadable
    } else if crate::privileged::read_rapl().is_some() {
        RaplStatus::PrivilegedService
    } else if read_via_socket().is_some() {
        RaplStatus::RaplService
    } else if systemd_available() && (packaged_units_ready() || find_sibling_helper().is_some()) {
        RaplStatus::AvailableToEnable
    } else {
        RaplStatus::Unavailable
    }
}

pub fn setup_from_status(status: RaplStatus, sensors_enabled: bool) -> Setup {
    if sensors_enabled && status == RaplStatus::AvailableToEnable {
        Setup::Offer
    } else {
        Setup::Hidden
    }
}

pub fn detect() -> Setup {
    if !crate::settings::kernel_sensors_enabled()
        || !has_package_rapl()
        || direct_readable()
        || crate::privileged::read_rapl().is_some()
        || read_via_socket().is_some()
    {
        return Setup::Hidden;
    }
    if !systemd_available() {
        return Setup::Hidden;
    }
    if packaged_units_ready() || find_sibling_helper().is_some() {
        Setup::Offer
    } else {
        Setup::Hidden
    }
}

pub fn authorize() -> bool {
    if direct_readable() || crate::privileged::read_rapl().is_some() || read_via_socket().is_some()
    {
        reset_retry();
        return true;
    }
    if !has_package_rapl() || !systemd_available() {
        return false;
    }
    // Prefer enabling already-packaged systemd units directly when no `/etc/systemd/system`
    // local override shadows the packaged units.
    if packaged_units_ready() && !has_local_unit_override() {
        let enabled = Command::new("/usr/bin/pkexec")
            .args(["/usr/bin/systemctl", "enable", "--now", SOCKET_UNIT_NAME])
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if enabled {
            reset_retry();
            return wait_for_socket_ready();
        }
        return false;
    }

    let Ok(exe) = env::current_exe() else {
        return false;
    };
    if !packaged_units_ready() && find_sibling_helper_from(&exe).is_none() {
        return false;
    }
    let ok = Command::new("/usr/bin/pkexec")
        .arg(exe)
        .arg(INSTALL)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        reset_retry();
        return wait_for_socket_ready();
    }
    false
}

fn is_euid_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
}

fn run_clean(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir("/")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .stdin(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {}: {status}", args.join(" ")))
    }
}

/// Open a regular file without following symlinks and read at most `max_bytes`.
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

/// Validate a candidate helper binary opened safely via `O_NOFOLLOW`.
fn read_and_validate_helper(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = read_regular_bounded(path, MAX_HELPER_BYTES)?;
    if bytes.len() < 4 || &bytes[..4] != b"\x7fELF" {
        return Err("Invalid argus-rapl-helper binary (not ELF)".into());
    }
    if !contains_bytes(&bytes, HELPER_BINARY_MARKER) {
        return Err("Invalid argus-rapl-helper binary (missing helper signature)".into());
    }
    Ok(bytes)
}

/// Remove an Argus-managed file if present and owned by Argus; refuse unrelated files or symlinks.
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

/// Atomically install or update an Argus-managed file without following symlinks
/// or overwriting unrelated administrator files.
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
        Err(err) => {
            return Err(format!("Refusing target {}: {err}", dst.display()));
        }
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
        dst.file_name().and_then(|n| n.to_str()).unwrap_or("rapl"),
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
    if !has_package_rapl() {
        return Err("CPU package-0 RAPL powercap interface is not present".into());
    }
    if !Path::new("/run/systemd/system").is_dir() || !Path::new("/usr/bin/systemctl").is_file() {
        return Err("systemd is not active on this host".into());
    }

    let _lock = open_install_lock(Path::new("/run/argus-rapl-install.lock"))?;

    if packaged_units_ready() {
        // Never copy a caller-writable binary when root-owned packaged units exist;
        // remove any older Argus-managed local overrides in `/etc/systemd/system` so
        // the packaged units under `/usr/lib/systemd/system` take effect cleanly.
        cleanup_local_overrides_in(
            Path::new(LOCAL_SOCKET_UNIT_PATH),
            Path::new(LOCAL_SERVICE_UNIT_PATH),
            Path::new(LOCAL_HELPER_PATH),
        )?;
    } else {
        // Local/portable fallback: derive helper strictly from the running executable
        // and validate via O_NOFOLLOW + size cap + embedded helper marker.
        let helper_src = find_sibling_helper()
            .ok_or_else(|| "Sibling argus-rapl-helper binary not found".to_owned())?;
        let helper_bytes = read_and_validate_helper(&helper_src)?;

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
    }

    run_clean("/usr/bin/systemctl", &["daemon-reload"])?;
    run_clean("/usr/bin/systemctl", &["enable", "--now", SOCKET_UNIT_NAME])?;
    let _ = run_clean("/usr/bin/systemctl", &["try-restart", SERVICE_UNIT_NAME]);

    if !wait_for_socket_ready() {
        return Err("RAPL socket activated but returned no readable snapshot".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rapl_proto::format_snapshot;
    use std::os::unix::{fs::symlink, net::UnixListener};

    fn test_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "argus-rapl-client-test-{}-{}-{}",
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
    fn socket_client_reads_v1_snapshot_and_handles_missing_socket() {
        let dir = test_dir("sock");
        let missing = dir.join("missing.sock");
        assert_eq!(read_via_socket_at(&missing), None);

        let sock = dir.join("rapl.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let expected = RaplSnapshot {
            stamp_ms: 42_000,
            pkg_uj: 55_000_000,
            pkg_max_uj: Some(262_143_328_850),
            core_uj: Some(22_000_000),
            core_max_uj: Some(262_143_328_850),
        };
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .write_all(format_snapshot(&expected).as_bytes())
                .unwrap();
        });
        assert_eq!(read_via_socket_at(&sock), Some(expected));
        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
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

        let libexec_helper = libexec_dir.join("argus-rapl-helper");
        fs::write(&libexec_helper, b"helper").unwrap();
        assert_eq!(find_sibling_helper_from(&exe), Some(libexec_helper));

        let direct_helper = bin_dir.join("argus-rapl-helper");
        fs::write(&direct_helper, b"helper2").unwrap();
        assert_eq!(find_sibling_helper_from(&exe), Some(direct_helper));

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

        // Symlink to a valid helper must still be rejected by O_NOFOLLOW.
        let link_path = dir.join("link-helper");
        symlink(&valid_path, &link_path).unwrap();
        assert!(read_and_validate_helper(&link_path).is_err());

        // Generic ELF without our marker must be rejected.
        let other_elf = dir.join("other-elf");
        fs::write(&other_elf, b"\x7fELF\x02\x01\x01\x00unrelated").unwrap();
        assert!(read_and_validate_helper(&other_elf).is_err());

        // Size cap enforcement via read_regular_bounded.
        let too_big = dir.join("big");
        fs::write(&too_big, vec![b'a'; 128]).unwrap();
        assert!(read_regular_bounded(&too_big, 64).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provision_and_cleanup_respect_argus_ownership_and_reject_conflicts() {
        let dir = test_dir("provision");
        let unit = dir.join("argus-rapl.socket");
        let svc = dir.join("argus-rapl.service");
        let helper = dir.join("argus-rapl-helper");
        let sig = Some(UNIT_SIGNATURE.as_bytes());

        // Initial install and idempotent re-install succeed.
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

        // Updating an older Argus-owned unit succeeds.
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

        // Cleanup removes Argus-owned local overrides when packaged units take over.
        fs::write(&svc, render_service_unit(LOCAL_HELPER_PATH)).unwrap();
        let mut fake_helper = b"\x7fELF".to_vec();
        fake_helper.extend_from_slice(HELPER_BINARY_MARKER);
        fs::write(&helper, &fake_helper).unwrap();
        cleanup_local_overrides_in(&unit, &svc, &helper).unwrap();
        assert!(!unit.exists() && !svc.exists() && !helper.exists());

        // Unrelated admin file is never overwritten or removed.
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

        // Symlink destination is always rejected.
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

        // Lock file rejects symlink without truncating target.
        let lock_link = dir.join("lock.link");
        symlink(&target, &lock_link).unwrap();
        assert!(open_install_lock(&lock_link).is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retry_reset_flag_is_single_shot() {
        let _ = take_retry_reset();
        assert!(!take_retry_reset());
        reset_retry();
        assert!(take_retry_reset());
        assert!(!take_retry_reset());
    }

    #[test]
    fn setup_from_status_maps_all_variants() {
        assert_eq!(
            setup_from_status(RaplStatus::DirectReadable, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::PrivilegedService, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::RaplService, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::AvailableToEnable, true),
            Setup::Offer
        );
        assert_eq!(
            setup_from_status(RaplStatus::AvailableToEnable, false),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::Unavailable, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::Unsupported, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(RaplStatus::Unsupported, false),
            Setup::Hidden
        );
    }
}
