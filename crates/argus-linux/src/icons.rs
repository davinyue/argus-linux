use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

pub type Icons = HashMap<String, PathBuf>;

fn xdg_data_home() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".local").join("share"))
}

fn scan_icon_dir(dir: &Path, icons: &mut Icons) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("png") || ext.eq_ignore_ascii_case("svg")
                })
            && let Some(name) = path.file_stem().and_then(|s| s.to_str())
        {
            icons.entry(name.to_lowercase()).or_insert(path);
        }
    }
}

fn scan_applications_dir(dir: &Path, icons: &mut Icons) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "desktop") {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let field = |key: &str| {
            text.lines()
                .skip_while(|l| *l != "[Desktop Entry]")
                .skip(1)
                .take_while(|l| !l.starts_with('['))
                .find_map(|line| line.strip_prefix(key))
        };
        let Some(name) = field("Icon=") else {
            continue;
        };
        let lower_name = name.to_lowercase();
        let stripped_name = lower_name
            .strip_suffix(".png")
            .or_else(|| lower_name.strip_suffix(".svg"))
            .or_else(|| lower_name.strip_suffix(".xpm"))
            .unwrap_or(&lower_name);
        let icon = icons
            .get(&lower_name)
            .or_else(|| icons.get(stripped_name))
            .cloned()
            .or_else(|| {
                let p = Path::new(name);
                (p.is_absolute()
                    && p.extension().and_then(|s| s.to_str()).is_some_and(|e| {
                        e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("svg")
                    })
                    && p.is_file())
                .then(|| p.to_owned())
            });
        if let Some(icon) = icon
            && let Some(exec) = field("Exec=").and_then(|s| s.split_whitespace().next())
            && let Some(key) = Path::new(exec.trim_matches('"'))
                .file_name()
                .and_then(|s| s.to_str())
            && !matches!(key, "env" | "sh" | "bash" | "python3" | "java" | "flatpak")
        {
            icons.entry(key.to_lowercase()).or_insert(icon);
        }
    }
}

const SYSTEM_ICON_DIRS: &[&str] = &[
    "/usr/share/icons/hicolor/32x32/apps",
    "/usr/share/icons/hicolor/48x48/apps",
    "/usr/share/icons/breeze/apps/32",
    "/usr/share/icons/breeze/apps/48",
    "/usr/share/icons/breeze/preferences/32",
    "/usr/share/icons/hicolor/64x64/apps",
    "/usr/share/icons/hicolor/128x128/apps",
    "/usr/share/icons/hicolor/scalable/apps",
    "/usr/share/pixmaps",
    "/usr/share/icons/hicolor/256x256/apps",
    "/usr/share/icons/hicolor/256x256@2/apps",
    "/usr/share/icons/breeze/status/22",
];

const HICOLOR_SIZES: &[&str] = &["32x32", "48x48", "64x64", "128x128", "scalable", "256x256"];

fn scan_hicolor_root(root: &Path, icons: &mut Icons) {
    for size in HICOLOR_SIZES {
        let dir = root.join("icons/hicolor").join(size).join("apps");
        scan_icon_dir(&dir, icons);
    }
}

// Only resolve installed icons. Never treat a process name as a filesystem path.
pub fn installed() -> Icons {
    let mut icons = Icons::new();
    for dir in SYSTEM_ICON_DIRS {
        scan_icon_dir(Path::new(dir), &mut icons);
    }

    let home_dir = env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);

    let data_home = xdg_data_home();
    if let Some(data_dir) = data_home.as_ref() {
        scan_hicolor_root(data_dir, &mut icons);
    }

    let flatpak_system_share = Path::new("/var/lib/flatpak/exports/share");
    scan_hicolor_root(flatpak_system_share, &mut icons);

    let flatpak_user_share = home_dir
        .as_ref()
        .map(|h| h.join(".local/share/flatpak/exports/share"));
    if let Some(fp_share) = flatpak_user_share.as_ref() {
        scan_hicolor_root(fp_share, &mut icons);
    }

    scan_applications_dir(Path::new("/usr/share/applications"), &mut icons);
    if let Some(data_dir) = data_home.as_ref() {
        scan_applications_dir(&data_dir.join("applications"), &mut icons);
    }
    scan_applications_dir(&flatpak_system_share.join("applications"), &mut icons);
    if let Some(fp_share) = flatpak_user_share.as_ref() {
        scan_applications_dir(&fp_share.join("applications"), &mut icons);
    }

    icons
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "argus-icons-test-{prefix}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_icon(root: &Path, size: &str, file: &str) -> PathBuf {
        let dir = root.join("icons/hicolor").join(size).join("apps");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(file);
        fs::write(&path, b"icon").unwrap();
        path
    }

    #[test]
    fn scan_hicolor_root_prefers_compact_sizes_before_large_and_scalable() {
        let tmp = TempDirGuard::new("compact-first");
        let p32 = write_icon(&tmp.0, "32x32", "demo.png");
        let _p48 = write_icon(&tmp.0, "48x48", "demo.png");
        let _p256 = write_icon(&tmp.0, "256x256", "demo.png");
        let _psvg = write_icon(&tmp.0, "scalable", "demo.svg");

        let p48_only = write_icon(&tmp.0, "48x48", "medium.png");
        let _p256_only = write_icon(&tmp.0, "256x256", "medium.png");

        let p256_fallback = write_icon(&tmp.0, "256x256", "huge.png");

        let mut icons = Icons::new();
        scan_hicolor_root(&tmp.0, &mut icons);

        assert_eq!(icons.get("demo"), Some(&p32));
        assert_eq!(icons.get("medium"), Some(&p48_only));
        assert_eq!(icons.get("huge"), Some(&p256_fallback));
    }

    #[test]
    fn system_icon_dirs_prefer_compact_apps_and_place_breeze_status_last() {
        let pos = |needle: &str| {
            SYSTEM_ICON_DIRS
                .iter()
                .position(|dir| *dir == needle)
                .unwrap_or_else(|| panic!("missing {needle} in SYSTEM_ICON_DIRS"))
        };

        let i32 = pos("/usr/share/icons/hicolor/32x32/apps");
        let i48 = pos("/usr/share/icons/hicolor/48x48/apps");
        let i128 = pos("/usr/share/icons/hicolor/128x128/apps");
        let i256 = pos("/usr/share/icons/hicolor/256x256/apps");
        let i256_2x = pos("/usr/share/icons/hicolor/256x256@2/apps");
        let breeze_status = pos("/usr/share/icons/breeze/status/22");

        assert!(i32 < i128);
        assert!(i32 < i256);
        assert!(i48 < i128);
        assert!(i48 < i256);
        assert!(i256 < i256_2x);
        assert_eq!(breeze_status, SYSTEM_ICON_DIRS.len() - 1);
        for (idx, dir) in SYSTEM_ICON_DIRS.iter().enumerate() {
            if dir.contains("/apps") || *dir == "/usr/share/pixmaps" {
                assert!(
                    idx < breeze_status,
                    "{dir} must come before breeze/status/22"
                );
            }
        }
    }
}
