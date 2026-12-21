use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

pub const INSTALL: &str = "--install-memory-support";
const SOURCE: &str = "/usr/src/argus-memory-1.0";
const FILES: [(&str, &[u8]); 3] = [
    ("argus_memory.c", include_bytes!("../dkms/argus_memory.c")),
    ("Makefile", include_bytes!("../dkms/Makefile")),
    ("dkms.conf", include_bytes!("../dkms/dkms.conf")),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Setup {
    Hidden,
    Offer,
    Installing,
    Failed,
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
pub fn detect() -> Setup {
    if ready() || !supported() || Path::new("/sys/module/argus_memory").exists() {
        Setup::Hidden
    } else {
        Setup::Offer
    }
}
pub fn authorize() -> bool {
    if ready() {
        return true;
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
    if !fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(2) == Some("0"))
        || !supported()
    {
        return Err("Requires root and supported AMD hardware on Debian or Ubuntu".into());
    }
    let lock = fs::File::create("/run/argus-memory-install.lock").map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|e| e.to_string())?;
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").map_err(|e| e.to_string())?;
    let kernel = kernel.trim();
    if !kernel
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
    {
        return Err("Invalid kernel release".into());
    }
    let config = Path::new("/etc/modules-load.d/argus-memory.conf");
    if config.is_symlink()
        || config.exists() && fs::read(config).unwrap_or_default() != b"argus_memory\n"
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
    provision(config, b"argus_memory\n")
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let dir = env::temp_dir().join(format!("argus-setup-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("config");
        provision(&file, b"existing").unwrap();
        assert!(provision(&file, b"existing").is_ok());
        assert!(provision(&file, b"different").is_err());
        assert_eq!(fs::read(&file).unwrap(), b"existing");
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
