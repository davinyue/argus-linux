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

// Only resolve installed icons. Never treat a process name as a filesystem path.
pub fn installed() -> Icons {
    let mut icons = Icons::new();
    for dir in [
        "/usr/share/icons/hicolor/48x48/apps",
        "/usr/share/icons/hicolor/64x64/apps",
        "/usr/share/icons/hicolor/128x128/apps",
        "/usr/share/icons/hicolor/scalable/apps",
        "/usr/share/icons/breeze/apps/48",
        "/usr/share/pixmaps",
        "/usr/share/icons/hicolor/256x256/apps",
        "/usr/share/icons/hicolor/256x256@2/apps",
        "/usr/share/icons/hicolor/32x32/apps",
        "/usr/share/icons/breeze/apps/32",
        "/usr/share/icons/breeze/preferences/32",
        "/usr/share/icons/breeze/status/22",
    ] {
        scan_icon_dir(Path::new(dir), &mut icons);
    }

    let home_dir = env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);

    let data_home = xdg_data_home();
    if let Some(data_dir) = data_home.as_ref() {
        for size in ["48x48", "64x64", "128x128", "256x256", "scalable"] {
            let dir = data_dir.join("icons/hicolor").join(size).join("apps");
            scan_icon_dir(&dir, &mut icons);
        }
    }

    let flatpak_system_share = Path::new("/var/lib/flatpak/exports/share");
    for size in ["48x48", "64x64", "128x128", "256x256", "scalable"] {
        scan_icon_dir(
            &flatpak_system_share
                .join("icons/hicolor")
                .join(size)
                .join("apps"),
            &mut icons,
        );
    }

    let flatpak_user_share = home_dir
        .as_ref()
        .map(|h| h.join(".local/share/flatpak/exports/share"));
    if let Some(fp_share) = flatpak_user_share.as_ref() {
        for size in ["48x48", "64x64", "128x128", "256x256", "scalable"] {
            scan_icon_dir(
                &fp_share.join("icons/hicolor").join(size).join("apps"),
                &mut icons,
            );
        }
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
