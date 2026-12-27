use std::{
    collections::HashMap,
    env, fs,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

const MAX_CACHE_ENTRIES: usize = 256;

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

/// Compact on-demand icon resolver backed by `.desktop` Exec->Icon mappings and bounded caching.
#[derive(Default)]
pub struct Icons {
    desktop_exec_to_icon: HashMap<String, Vec<String>>,
    icon_dirs: Vec<PathBuf>,
    cache: Mutex<HashMap<String, Option<PathBuf>>>,
}

impl Icons {
    /// Looks up an icon path by process or desktop key, caching both hits and negative misses.
    pub fn get(&self, key: &str) -> Option<PathBuf> {
        // Never treat a raw process name as a filesystem path or traversal pattern.
        if !is_safe_icon_stem(key) {
            return None;
        }
        let lower = key.to_lowercase();
        {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.get(&lower) {
                return cached.clone();
            }
        }

        let resolved = self.resolve_uncached(key, &lower);
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_CACHE_ENTRIES && !cache.contains_key(&lower) {
            cache.clear();
        }
        cache.insert(lower, resolved.clone());
        resolved
    }

    /// Clears the bounded lookup cache and releases excess capacity.
    pub fn clear_cache(&self) {
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.clear();
        cache.shrink_to_fit();
    }

    fn resolve_uncached(&self, raw_key: &str, lower_key: &str) -> Option<PathBuf> {
        if let Some(candidates) = self.desktop_exec_to_icon.get(lower_key) {
            for spec in candidates {
                if let Some(path) = self.resolve_icon_spec(spec) {
                    return Some(path);
                }
            }
        }
        self.resolve_stem(raw_key, lower_key)
    }

    fn resolve_icon_spec(&self, spec: &str) -> Option<PathBuf> {
        let path = Path::new(spec);
        // Only `.desktop`-sourced `Icon=` entries may reference an absolute path.
        if path.is_absolute() {
            return is_supported_icon_file(path).then(|| path.to_owned());
        }
        let lower = spec.to_lowercase();
        self.resolve_stem(spec, &lower)
    }

    fn resolve_stem(&self, raw_stem: &str, lower_stem: &str) -> Option<PathBuf> {
        if !is_safe_icon_stem(raw_stem) || !is_safe_icon_stem(lower_stem) {
            return None;
        }
        let has_upper = raw_stem != lower_stem;
        for dir in &self.icon_dirs {
            if let Some(found) = check_stem_in_dir(dir, raw_stem) {
                return Some(found);
            }
            if has_upper && let Some(found) = check_stem_in_dir(dir, lower_stem) {
                return Some(found);
            }
        }
        for dir in &self.icon_dirs {
            if let Some(found) = find_stem_case_insensitive_in_dir(dir, lower_stem) {
                return Some(found);
            }
        }
        None
    }
}

fn is_safe_icon_stem(stem: &str) -> bool {
    if stem.is_empty() || stem == "." || stem == ".." || stem.contains(['/', '\\', '\0']) {
        return false;
    }
    let mut components = Path::new(stem).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn is_supported_icon_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png") || ext.eq_ignore_ascii_case("svg"))
        && path.is_file()
}

fn check_stem_in_dir(dir: &Path, stem: &str) -> Option<PathBuf> {
    if !is_safe_icon_stem(stem) {
        return None;
    }
    let png = dir.join(format!("{stem}.png"));
    if png.is_file() {
        return Some(png);
    }
    let svg = dir.join(format!("{stem}.svg"));
    if svg.is_file() {
        return Some(svg);
    }
    None
}

fn find_stem_case_insensitive_in_dir(dir: &Path, lower_stem: &str) -> Option<PathBuf> {
    let mut svg_fallback = None;
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let is_png = ext.eq_ignore_ascii_case("png");
        let is_svg = !is_png && ext.eq_ignore_ascii_case("svg");
        if !is_png && !is_svg {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem.to_lowercase() != lower_stem || !path.is_file() {
            continue;
        }
        if is_png {
            return Some(path);
        }
        if svg_fallback.is_none() {
            svg_fallback = Some(path);
        }
    }
    svg_fallback
}

fn strip_icon_extension(name: &str) -> &str {
    for suffix in [".png", ".svg", ".xpm", ".PNG", ".SVG", ".XPM"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped;
        }
    }
    if let Some((stem, ext)) = name.rsplit_once('.')
        && (ext.eq_ignore_ascii_case("png")
            || ext.eq_ignore_ascii_case("svg")
            || ext.eq_ignore_ascii_case("xpm"))
    {
        return stem;
    }
    name
}

fn xdg_data_home() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".local").join("share"))
}

fn push_existing_icon_dir(icon_dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if dir.is_dir() && !icon_dirs.contains(&dir) {
        icon_dirs.push(dir);
    }
}

fn collect_hicolor_dirs(root: &Path, icon_dirs: &mut Vec<PathBuf>) {
    for size in HICOLOR_SIZES {
        push_existing_icon_dir(
            icon_dirs,
            root.join("icons/hicolor").join(size).join("apps"),
        );
    }
}

fn scan_applications_dir(dir: &Path, desktop_exec_to_icon: &mut HashMap<String, Vec<String>>) {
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
        let Some(icon_raw) = field("Icon=").map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(exec) = field("Exec=").and_then(|s| s.split_whitespace().next()) else {
            continue;
        };
        let Some(key) = Path::new(exec.trim_matches('"'))
            .file_name()
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        if matches!(key, "env" | "sh" | "bash" | "python3" | "java" | "flatpak") {
            continue;
        }

        let icon_spec = if Path::new(icon_raw).is_absolute() {
            icon_raw.to_owned()
        } else {
            strip_icon_extension(icon_raw).to_owned()
        };
        let candidates = desktop_exec_to_icon.entry(key.to_lowercase()).or_default();
        if !candidates.contains(&icon_spec) {
            candidates.push(icon_spec);
        }
    }
}

// Only resolve installed icons. Never treat a process name as a filesystem path.
pub fn installed() -> Icons {
    let mut icon_dirs = Vec::new();
    for dir in SYSTEM_ICON_DIRS {
        push_existing_icon_dir(&mut icon_dirs, PathBuf::from(dir));
    }

    let home_dir = env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);

    let data_home = xdg_data_home();
    if let Some(data_dir) = data_home.as_ref() {
        collect_hicolor_dirs(data_dir, &mut icon_dirs);
    }

    let flatpak_system_share = Path::new("/var/lib/flatpak/exports/share");
    collect_hicolor_dirs(flatpak_system_share, &mut icon_dirs);

    let flatpak_user_share = home_dir
        .as_ref()
        .map(|h| h.join(".local/share/flatpak/exports/share"));
    if let Some(fp_share) = flatpak_user_share.as_ref() {
        collect_hicolor_dirs(fp_share, &mut icon_dirs);
    }

    let mut desktop_exec_to_icon = HashMap::new();
    scan_applications_dir(
        Path::new("/usr/share/applications"),
        &mut desktop_exec_to_icon,
    );
    if let Some(data_dir) = data_home.as_ref() {
        scan_applications_dir(&data_dir.join("applications"), &mut desktop_exec_to_icon);
    }
    scan_applications_dir(
        &flatpak_system_share.join("applications"),
        &mut desktop_exec_to_icon,
    );
    if let Some(fp_share) = flatpak_user_share.as_ref() {
        scan_applications_dir(&fp_share.join("applications"), &mut desktop_exec_to_icon);
    }

    icon_dirs.shrink_to_fit();
    for candidates in desktop_exec_to_icon.values_mut() {
        candidates.shrink_to_fit();
    }
    desktop_exec_to_icon.shrink_to_fit();

    Icons {
        desktop_exec_to_icon,
        icon_dirs,
        cache: Mutex::new(HashMap::new()),
    }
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

    fn icons_for_test_root(root: &Path) -> Icons {
        let mut icon_dirs = Vec::new();
        collect_hicolor_dirs(root, &mut icon_dirs);
        let mut desktop_exec_to_icon = HashMap::new();
        scan_applications_dir(&root.join("applications"), &mut desktop_exec_to_icon);
        Icons {
            desktop_exec_to_icon,
            icon_dirs,
            cache: Mutex::new(HashMap::new()),
        }
    }

    #[test]
    fn hicolor_dirs_prefer_compact_sizes_before_large_and_scalable() {
        let tmp = TempDirGuard::new("compact-first");
        let p32 = write_icon(&tmp.0, "32x32", "demo.png");
        let _p48 = write_icon(&tmp.0, "48x48", "demo.png");
        let _p256 = write_icon(&tmp.0, "256x256", "demo.png");
        let _psvg = write_icon(&tmp.0, "scalable", "demo.svg");

        let p48_only = write_icon(&tmp.0, "48x48", "medium.png");
        let _p256_only = write_icon(&tmp.0, "256x256", "medium.png");

        let p256_fallback = write_icon(&tmp.0, "256x256", "huge.png");

        let icons = icons_for_test_root(&tmp.0);

        assert_eq!(icons.get("demo"), Some(p32));
        assert_eq!(icons.get("medium"), Some(p48_only));
        assert_eq!(icons.get("huge"), Some(p256_fallback));
    }

    #[test]
    fn negative_cache_and_clear_cache_behavior() {
        let tmp = TempDirGuard::new("negative-cache");
        let _existing = write_icon(&tmp.0, "32x32", "present.png");

        let icons = icons_for_test_root(&tmp.0);
        assert_eq!(icons.get("latecomer"), None);

        // Creating the file after the miss should still return None from the negative cache.
        let late_path = write_icon(&tmp.0, "32x32", "latecomer.png");
        assert_eq!(icons.get("latecomer"), None);

        // Clearing the cache allows resolving the newly added icon.
        icons.clear_cache();
        assert_eq!(icons.get("latecomer"), Some(late_path));
    }

    #[test]
    fn desktop_exec_to_icon_resolves_stem_and_absolute_paths() {
        let tmp = TempDirGuard::new("desktop-mapping");
        let app_dir = tmp.0.join("applications");
        fs::create_dir_all(&app_dir).unwrap();
        let theme_icon = write_icon(&tmp.0, "48x48", "org.example.app.png");
        let abs_icon = tmp.0.join("custom-icon.svg");
        fs::write(&abs_icon, b"<svg/>").unwrap();

        fs::write(
            app_dir.join("stem.desktop"),
            "[Desktop Entry]\nExec=/usr/bin/my-runner --flag\nIcon=org.example.app.png\n",
        )
        .unwrap();
        fs::write(
            app_dir.join("abs.desktop"),
            format!(
                "[Desktop Entry]\nExec=\"/opt/bin/abs-tool\"\nIcon={}\n",
                abs_icon.display()
            ),
        )
        .unwrap();

        let icons = icons_for_test_root(&tmp.0);
        assert_eq!(icons.get("my-runner"), Some(theme_icon));
        assert_eq!(icons.get("ABS-TOOL"), Some(abs_icon));
    }

    #[test]
    fn rejects_path_traversal_absolute_and_slash_keys() {
        let tmp = TempDirGuard::new("traversal");
        let _inside = write_icon(&tmp.0, "32x32", "safe.png");
        let outside = tmp.0.join("evil.png");
        fs::write(&outside, b"evil").unwrap();

        let icons = icons_for_test_root(&tmp.0);
        let outside_no_ext = tmp.0.join("evil");
        let abs_key = outside_no_ext.to_string_lossy().into_owned();
        let rel_traversal = "../../../../evil";

        assert_eq!(icons.get(&abs_key), None);
        assert_eq!(icons.get(&outside.to_string_lossy()), None);
        assert_eq!(icons.get(rel_traversal), None);
        assert_eq!(icons.get("../../../tmp/evil"), None);
        assert_eq!(icons.get("kworker/0:1"), None);
        assert_eq!(icons.get(".."), None);
        assert_eq!(icons.get("."), None);
        assert_eq!(icons.get(""), None);
        assert_eq!(icons.get("foo\\bar"), None);
        assert_eq!(icons.get("foo\0bar"), None);
        assert_eq!(icons.get("safe"), Some(_inside));
    }

    #[test]
    fn mixed_case_icon_file_resolves_for_both_lowercase_and_mixed_case_queries() {
        let tmp = TempDirGuard::new("mixed-case");
        let mixed_path = write_icon(&tmp.0, "32x32", "MixedApp.png");

        let icons_lower_first = icons_for_test_root(&tmp.0);
        assert_eq!(icons_lower_first.get("mixedapp"), Some(mixed_path.clone()));
        assert_eq!(icons_lower_first.get("MixedApp"), Some(mixed_path.clone()));

        let icons_mixed_first = icons_for_test_root(&tmp.0);
        assert_eq!(icons_mixed_first.get("MixedApp"), Some(mixed_path.clone()));
        assert_eq!(icons_mixed_first.get("mixedapp"), Some(mixed_path));
    }

    #[test]
    fn desktop_fallback_skips_missing_first_candidate_to_valid_second_candidate() {
        let tmp = TempDirGuard::new("desktop-fallback");
        let app_dir = tmp.0.join("applications");
        fs::create_dir_all(&app_dir).unwrap();
        let real_icon = write_icon(&tmp.0, "48x48", "real-icon.png");

        let mut desktop_exec_to_icon = HashMap::new();
        let dir_a = tmp.0.join("apps-a");
        let dir_b = tmp.0.join("apps-b");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        fs::write(
            dir_a.join("first.desktop"),
            "[Desktop Entry]\nExec=/usr/bin/shared-bin\nIcon=missing-icon\n",
        )
        .unwrap();
        fs::write(
            dir_b.join("second.desktop"),
            "[Desktop Entry]\nExec=/usr/local/bin/shared-bin\nIcon=real-icon\n",
        )
        .unwrap();

        scan_applications_dir(&dir_a, &mut desktop_exec_to_icon);
        scan_applications_dir(&dir_b, &mut desktop_exec_to_icon);

        let mut icon_dirs = Vec::new();
        collect_hicolor_dirs(&tmp.0, &mut icon_dirs);
        let icons = Icons {
            desktop_exec_to_icon,
            icon_dirs,
            cache: Mutex::new(HashMap::new()),
        };
        assert_eq!(icons.get("shared-bin"), Some(real_icon));
    }

    #[test]
    fn cache_is_bounded_by_max_cache_entries() {
        let icons = Icons::default();
        for i in 0..(MAX_CACHE_ENTRIES + 40) {
            assert_eq!(icons.get(&format!("nonexistent-proc-{i}")), None);
        }
        {
            let cache = icons.cache.lock().unwrap();
            assert!(cache.len() <= MAX_CACHE_ENTRIES);
        }
        icons.clear_cache();
        assert_eq!(icons.cache.lock().unwrap().len(), 0);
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
