use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    process::{Command, Stdio},
};

pub const INSTALL: &str = "--install-memory-support";
pub const UNINSTALL: &str = "--uninstall-memory-support";
const SOURCE: &str = "/usr/src/argus-memory-1.0";
const SYS_MODULE_DIR: &str = "/sys/module/argus_memory";
const DKMS_STATE_DIR: &str = "/var/lib/dkms/argus-memory/1.0";
const MODULE_LOAD_CONFIG: &str = "/etc/modules-load.d/argus-memory.conf";
const MODULE_LOAD_CONTENTS: &[u8] = b"argus_memory\n";
const INSTALL_LOCK_PATH: &str = "/run/argus-memory-install.lock";
const FILES: [(&str, &[u8]); 3] = [
    ("argus_memory.c", include_bytes!("../dkms/argus_memory.c")),
    ("Makefile", include_bytes!("../dkms/Makefile")),
    ("dkms.conf", include_bytes!("../dkms/dkms.conf")),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Hidden,
    Offer,
    Installing,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleStatus {
    Loaded,
    InstalledNotLoaded,
    NotInstalledSupported,
    Unsupported,
}

fn compatible(cpu: &str, os: &str) -> bool {
    let field = |name: &str| {
        cpu.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim())
    };
    field("vendor_id") == Some("AuthenticAMD")
        && field("cpu family") == Some("25")
        && field("model") == Some("33")
        && os.lines().any(|l| {
            matches!(
                l,
                "ID=debian" | "ID=ubuntu" | "ID=\"debian\"" | "ID=\"ubuntu\""
            )
        })
}

fn supported() -> bool {
    compatible(
        &fs::read_to_string("/proc/cpuinfo").unwrap_or_default(),
        &fs::read_to_string("/etc/os-release").unwrap_or_default(),
    )
}
fn ready() -> bool {
    fs::read_to_string("/sys/kernel/argus_memory/umc").is_ok_and(|s| !s.trim().is_empty())
        || fs::read_to_string("/sys/kernel/argus_memory/spd").is_ok_and(|s| !s.trim().is_empty())
}
fn has_installed_artifacts() -> bool {
    Path::new(SYS_MODULE_DIR).exists()
        || Path::new(SOURCE).exists()
        || Path::new(DKMS_STATE_DIR).exists()
        || Path::new(MODULE_LOAD_CONFIG).exists()
}
pub fn status() -> ModuleStatus {
    if ready() {
        ModuleStatus::Loaded
    } else if has_installed_artifacts() {
        ModuleStatus::InstalledNotLoaded
    } else if supported() {
        ModuleStatus::NotInstalledSupported
    } else {
        ModuleStatus::Unsupported
    }
}

pub fn status_without_sysfs_read() -> ModuleStatus {
    if Path::new(SYS_MODULE_DIR).exists() {
        ModuleStatus::Loaded
    } else if has_installed_artifacts() {
        ModuleStatus::InstalledNotLoaded
    } else if supported() {
        ModuleStatus::NotInstalledSupported
    } else {
        ModuleStatus::Unsupported
    }
}

pub fn setup_from_status(status: ModuleStatus, sensors_enabled: bool) -> Setup {
    if sensors_enabled && status == ModuleStatus::NotInstalledSupported {
        Setup::Offer
    } else {
        Setup::Hidden
    }
}
pub fn detect() -> Setup {
    if !crate::settings::kernel_sensors_enabled()
        || ready()
        || !supported()
        || Path::new(SYS_MODULE_DIR).exists()
    {
        Setup::Hidden
    } else {
        Setup::Offer
    }
}
fn is_euid_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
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
pub fn authorize() -> bool {
    if ready() {
        return true;
    }
    if is_euid_root() {
        return install().is_ok() && ready();
    }
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    Command::new("/usr/bin/pkexec")
        .arg(exe)
        .arg(INSTALL)
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
        && ready()
}
pub fn uninstall_authorize() -> Result<(), String> {
    if !ready() && !has_installed_artifacts() {
        return Ok(());
    }
    if is_euid_root() {
        return uninstall();
    }
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let output = Command::new("/usr/bin/pkexec")
        .arg(exe)
        .arg(UNINSTALL)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    if output.status.code() == Some(126) {
        return Err("授权已取消".into());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if stderr.is_empty() {
        Err(format!("卸载内存模块失败: {}", output.status))
    } else {
        Err(stderr)
    }
}

// Never replace a pre-existing configuration or accept a caller-supplied source path.
fn provision(path: &Path, contents: &[u8]) -> Result<(), String> {
    if path.is_symlink() {
        return Err(format!("Symlink at {}", path.display()));
    }
    if path.exists() {
        if fs::read(path).is_ok_and(|data| data == contents) {
            return Ok(());
        }
        return Err(format!("Conflicting file: {}", path.display()));
    }
    let mut f = fs::File::create_new(path).map_err(|e| e.to_string())?;
    f.write_all(contents)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .current_dir("/")
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program}: {status}"))
    }
}

pub fn install() -> Result<(), String> {
    if !is_euid_root() || !supported() {
        return Err("Requires root and supported AMD hardware on Debian or Ubuntu".into());
    }
    let _lock = open_install_lock(Path::new(INSTALL_LOCK_PATH))?;
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").map_err(|e| e.to_string())?;
    let kernel = kernel.trim();
    if !kernel
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
    {
        return Err("Invalid kernel release".into());
    }
    let config = Path::new(MODULE_LOAD_CONFIG);
    if config.is_symlink()
        || config.exists() && fs::read(config).unwrap_or_default() != MODULE_LOAD_CONTENTS
    {
        return Err("Existing module configuration differs".into());
    }
    if !ready() {
        let source = Path::new(SOURCE);
        if source.is_symlink() {
            return Err("Unexpected module source link".into());
        }
        fs::create_dir_all(source).map_err(|e| e.to_string())?;
        for (file, bytes) in FILES {
            provision(&source.join(file), bytes)?;
        }
        if !Path::new("/usr/sbin/dkms").is_file()
            || !Path::new(&format!("/lib/modules/{kernel}/build/Makefile")).exists()
            || !Path::new("/usr/bin/gcc").is_file()
            || !Path::new("/usr/bin/make").is_file()
        {
            run(
                "/usr/bin/apt-get",
                &[
                    "-y",
                    "--no-remove",
                    "--no-install-recommends",
                    "install",
                    "dkms",
                    "gcc",
                    "make",
                    &format!("linux-headers-{kernel}"),
                ],
            )?;
        }
        if !Path::new("/var/lib/dkms/argus-memory/1.0/source").exists() {
            run("/usr/sbin/dkms", &["add", "argus-memory/1.0"])?;
        }
        run(
            "/usr/sbin/dkms",
            &["install", "argus-memory/1.0", "-k", kernel],
        )?;
        run("/usr/sbin/modprobe", &["argus_memory"])?;
        if !ready() {
            return Err("No readable module snapshot".into());
        }
    }
    fs::create_dir_all(config.parent().unwrap()).map_err(|e| e.to_string())?;
    provision(config, MODULE_LOAD_CONTENTS)
}

fn remove_managed_config(path: &Path, expected: &[u8]) -> Result<(), String> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("Cannot inspect {}: {err}", path.display())),
    };
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err(format!("Refusing non-regular file: {}", path.display()));
    }
    let mut existing = Vec::with_capacity(expected.len());
    file.take((expected.len() + 1) as u64)
        .read_to_end(&mut existing)
        .map_err(|e| e.to_string())?;
    if existing != expected {
        return Err(format!(
            "Existing module configuration differs: {}",
            path.display()
        ));
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}

fn remove_managed_source_dir(source_dir: &Path) -> Result<(), String> {
    let meta = match fs::symlink_metadata(source_dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("Cannot inspect {}: {err}", source_dir.display())),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "Unexpected module source path: {}",
            source_dir.display()
        ));
    }
    let mut files_to_remove = Vec::new();
    for entry in fs::read_dir(source_dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_name = entry.file_name();
        let name = file_name
            .to_str()
            .ok_or_else(|| "Unexpected non-UTF-8 entry in module source directory".to_owned())?;
        if !FILES.iter().any(|(allowed, _)| *allowed == name) {
            return Err(format!(
                "Unexpected file in module source directory: {name}"
            ));
        }
        let path = entry.path();
        let entry_meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !entry_meta.file_type().is_file() {
            return Err(format!(
                "Refusing non-regular entry in module source directory: {name}"
            ));
        }
        files_to_remove.push(path);
    }
    for path in files_to_remove {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    fs::remove_dir(source_dir).map_err(|e| e.to_string())
}

pub fn uninstall() -> Result<(), String> {
    if !is_euid_root() {
        return Err("Requires root privileges".into());
    }
    let _lock = open_install_lock(Path::new(INSTALL_LOCK_PATH))?;
    if Path::new(SYS_MODULE_DIR).exists() {
        run("/usr/sbin/modprobe", &["-r", "argus_memory"])
            .map_err(|e| format!("Failed to unload argus_memory module: {e}"))?;
    }
    remove_managed_config(Path::new(MODULE_LOAD_CONFIG), MODULE_LOAD_CONTENTS)?;
    if Path::new(DKMS_STATE_DIR).exists() && Path::new("/usr/sbin/dkms").is_file() {
        run("/usr/sbin/dkms", &["remove", "argus-memory/1.0", "--all"])?;
    }
    remove_managed_source_dir(Path::new(SOURCE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = env::temp_dir().join(format!(
                "argus-memory-setup-test-{tag}-{}-{seq}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn platform_gate() {
        let cpu = "vendor_id : AuthenticAMD\ncpu family : 25\nmodel : 33\n";
        assert!(compatible(cpu, "ID=debian"));
        assert!(compatible(cpu, "ID=ubuntu"));
        assert!(!compatible(cpu, "ID=fedora"));
        assert!(!compatible(&cpu.replace("33", "34"), "ID=debian"));
    }
    #[test]
    fn preserve_existing_files() {
        let dir = TempDir::new("preserve");
        let file = dir.path().join("config");
        provision(&file, b"existing").unwrap();
        assert!(provision(&file, b"existing").is_ok());
        assert!(provision(&file, b"different").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"existing");
    }

    #[test]
    fn remove_managed_config_checks_content_and_symlinks() {
        let dir = TempDir::new("config");
        let missing = dir.path().join("missing.conf");
        assert!(remove_managed_config(&missing, MODULE_LOAD_CONTENTS).is_ok());

        let exact = dir.path().join("exact.conf");
        fs::write(&exact, MODULE_LOAD_CONTENTS).unwrap();
        assert!(remove_managed_config(&exact, MODULE_LOAD_CONTENTS).is_ok());
        assert!(!exact.exists());

        let modified = dir.path().join("modified.conf");
        fs::write(&modified, b"argus_memory\nother_module\n").unwrap();
        assert!(remove_managed_config(&modified, MODULE_LOAD_CONTENTS).is_err());
        assert!(modified.exists());

        let target = dir.path().join("target.conf");
        fs::write(&target, MODULE_LOAD_CONTENTS).unwrap();
        let link = dir.path().join("link.conf");
        symlink(&target, &link).unwrap();
        assert!(remove_managed_config(&link, MODULE_LOAD_CONTENTS).is_err());
        assert!(link.symlink_metadata().is_ok());
        assert!(target.exists());
    }

    #[test]
    fn remove_managed_source_dir_validates_entries_and_symlinks() {
        let dir = TempDir::new("source");
        let missing = dir.path().join("missing-src");
        assert!(remove_managed_source_dir(&missing).is_ok());

        let valid = dir.path().join("valid-src");
        fs::create_dir(&valid).unwrap();
        for (name, bytes) in FILES {
            fs::write(valid.join(name), bytes).unwrap();
        }
        assert!(remove_managed_source_dir(&valid).is_ok());
        assert!(!valid.exists());

        let unexpected = dir.path().join("unexpected-src");
        fs::create_dir(&unexpected).unwrap();
        fs::write(unexpected.join("Makefile"), b"all:\n").unwrap();
        fs::write(unexpected.join("extra.txt"), b"keep").unwrap();
        assert!(remove_managed_source_dir(&unexpected).is_err());
        assert!(unexpected.join("Makefile").exists());
        assert!(unexpected.join("extra.txt").exists());

        let with_symlink = dir.path().join("symlink-entry-src");
        fs::create_dir(&with_symlink).unwrap();
        let outside = dir.path().join("outside");
        fs::write(&outside, b"keep").unwrap();
        symlink(&outside, with_symlink.join("Makefile")).unwrap();
        assert!(remove_managed_source_dir(&with_symlink).is_err());
        assert!(outside.exists());

        let dir_link = dir.path().join("dir-link");
        symlink(&unexpected, &dir_link).unwrap();
        assert!(remove_managed_source_dir(&dir_link).is_err());
        assert!(unexpected.exists());
    }

    #[test]
    fn open_install_lock_rejects_symlinks() {
        let dir = TempDir::new("lock");
        let lock_file = dir.path().join("argus.lock");
        {
            let _guard = open_install_lock(&lock_file).unwrap();
            assert!(lock_file.is_file());
        }
        let lock_link = dir.path().join("argus.lock.link");
        symlink(&lock_file, &lock_link).unwrap();
        assert!(open_install_lock(&lock_link).is_err());
    }

    #[test]
    fn setup_from_status_maps_all_variants() {
        assert_eq!(setup_from_status(ModuleStatus::Loaded, true), Setup::Hidden);
        assert_eq!(
            setup_from_status(ModuleStatus::InstalledNotLoaded, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(ModuleStatus::NotInstalledSupported, true),
            Setup::Offer
        );
        assert_eq!(
            setup_from_status(ModuleStatus::NotInstalledSupported, false),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(ModuleStatus::Unsupported, true),
            Setup::Hidden
        );
        assert_eq!(
            setup_from_status(ModuleStatus::Unsupported, false),
            Setup::Hidden
        );
    }
}
