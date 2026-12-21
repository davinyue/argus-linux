use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub type Icons = HashMap<String, PathBuf>;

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
    ] {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("png" | "svg")
            ) && let Some(name) = path.file_stem().and_then(|s| s.to_str())
            {
                icons.entry(name.to_lowercase()).or_insert(path);
            }
        }
    }
    for entry in fs::read_dir("/usr/share/applications")
        .into_iter()
        .flatten()
        .flatten()
    {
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
        let Some(name) = field("Icon=") else { continue };
        let icon = icons.get(&name.to_lowercase()).cloned().or_else(|| {
            let p = Path::new(name);
            (p.is_absolute() && matches!(p.extension()?.to_str()?, "png" | "svg") && p.is_file())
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
    icons
}
