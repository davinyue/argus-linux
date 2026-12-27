use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ACCEL_PRIMARY: &str = "<Primary><Shift>Escape";
const ACCEL_CONTROL: &str = "<Control><Shift>Escape";

pub(crate) const GNOME_MEDIA_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
pub(crate) const GNOME_CUSTOM_KEYBINDINGS_KEY: &str = "custom-keybindings";
const GNOME_SLOT_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/argus-taskmgr/";
const GNOME_RELOCATABLE_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/argus-taskmgr/";

pub(crate) const CINNAMON_KEYBINDINGS_SCHEMA: &str = "org.cinnamon.desktop.keybindings";
pub(crate) const CINNAMON_CUSTOM_LIST_KEY: &str = "custom-list";
const CINNAMON_SLOT_ID: &str = "argus-taskmgr";
const CINNAMON_RELOCATABLE_SCHEMA: &str = "org.cinnamon.desktop.keybindings.custom-keybinding:/org/cinnamon/desktop/keybindings/custom-keybindings/argus-taskmgr/";

pub(crate) const XFCE_CHANNEL: &str = "xfce4-keyboard-shortcuts";
const XFCE_PROPERTY: &str = "/commands/custom/<Primary><Shift>Escape";

pub(crate) const KDE_SERVICE: &str = "org.kde.kglobalaccel";
pub(crate) const KDE_OBJECT_PATH: &str = "/kglobalaccel";
pub(crate) const KDE_INTERFACE: &str = "org.kde.KGlobalAccel";
const KDE_DESKTOP_ID: &str = "dev.argus.taskmanager.desktop";
const KDE_ACTION_ID: [&str; 4] = [KDE_DESKTOP_ID, "_launch", "Argus", "Argus"];
const KDE_SYSTEM_DESKTOP_PATH: &str = "/usr/share/applications/dev.argus.taskmanager.desktop";
const KDE_CANONICAL_BIN_PATH: &str = "/usr/bin/argus-linux";
const QT_CTRL_SHIFT_ESC: i32 = 0x0700_0000;
pub(crate) const KGLOBALACCEL_NO_AUTOLOADING: u32 = 0x4;

pub(crate) const MANAGED_DESKTOP_MARKER: &str = "# Managed by Argus Linux shortcut";
const MAX_DESKTOP_ENTRY_BYTES: u64 = 64 * 1024;
const DBUS_TIMEOUT: Duration = Duration::from_secs(3);

const STANDARD_BIN_DIRS: &[&str] = &["/usr/bin", "/usr/local/bin", "/bin"];

const KDE_MONITORS: &[&str] = &[
    "plasma-systemmonitor",
    "ksysguard",
    "gnome-system-monitor",
    "xfce4-taskmanager",
    "mate-system-monitor",
    "qps",
];
const XFCE_MONITORS: &[&str] = &[
    "xfce4-taskmanager",
    "gnome-system-monitor",
    "plasma-systemmonitor",
    "mate-system-monitor",
    "qps",
];
const DEFAULT_MONITORS: &[&str] = &[
    "gnome-system-monitor",
    "plasma-systemmonitor",
    "xfce4-taskmanager",
    "mate-system-monitor",
    "qps",
    "ksysguard",
];

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Supported Linux desktop environments for Task Manager shortcut integration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopEnv {
    Gnome,
    Kde,
    Xfce,
    Cinnamon,
    Unsupported(String),
}

impl DesktopEnv {
    /// Detect the active desktop environment from XDG session variables.
    pub fn detect() -> Self {
        let xdg_current = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let desktop_session = std::env::var("DESKTOP_SESSION").ok();
        detect_desktop_env(xdg_current.as_deref(), desktop_session.as_deref())
    }

    /// Return a human-readable desktop environment name.
    pub fn display_name(&self) -> &str {
        match self {
            Self::Gnome => "GNOME",
            Self::Kde => "KDE Plasma",
            Self::Xfce => "XFCE",
            Self::Cinnamon => "Cinnamon",
            Self::Unsupported(name) => name.as_str(),
        }
    }
}

/// Discovered native system monitor executable on the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMonitor {
    pub id: &'static str,
    pub bin: PathBuf,
}

/// Current state of the global `Ctrl+Shift+Esc` Task Manager shortcut binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutState {
    Replaced,
    Default,
    Unsupported,
}

/// Aggregated status returned by [`detect_status`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutStatus {
    pub desktop: DesktopEnv,
    pub state: ShortcutState,
    pub native_monitor: Option<NativeMonitor>,
    pub detail: Option<String>,
}

fn detect_desktop_env(
    xdg_current_desktop: Option<&str>,
    desktop_session: Option<&str>,
) -> DesktopEnv {
    let raw = xdg_current_desktop
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| desktop_session.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("");

    if raw.is_empty() {
        return DesktopEnv::Unsupported(String::new());
    }

    let tokens: Vec<String> = raw
        .split(':')
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect();

    // Check Cinnamon before GNOME because some Cinnamon sessions include GNOME hints.
    if tokens.iter().any(|t| {
        t == "cinnamon"
            || t == "x-cinnamon"
            || t.starts_with("cinnamon-")
            || t.starts_with("x-cinnamon-")
    }) {
        return DesktopEnv::Cinnamon;
    }
    if tokens
        .iter()
        .any(|t| t == "kde" || t.starts_with("kde-") || t == "plasma" || t.starts_with("plasma"))
    {
        return DesktopEnv::Kde;
    }
    if tokens
        .iter()
        .any(|t| t == "xfce" || t.starts_with("xfce") || t == "xubuntu")
    {
        return DesktopEnv::Xfce;
    }
    if tokens.iter().any(|t| {
        t == "gnome"
            || t.starts_with("gnome-")
            || t == "ubuntu"
            || t.starts_with("ubuntu-")
            || t == "pop"
            || t.starts_with("pop-")
            || t == "zorin"
            || t.starts_with("zorin-")
            || t == "budgie"
            || t.starts_with("budgie-")
    }) {
        return DesktopEnv::Gnome;
    }

    DesktopEnv::Unsupported(raw.to_string())
}

fn native_monitor_candidates(desktop: &DesktopEnv) -> &'static [&'static str] {
    match desktop {
        DesktopEnv::Kde => KDE_MONITORS,
        DesktopEnv::Xfce => XFCE_MONITORS,
        DesktopEnv::Gnome | DesktopEnv::Cinnamon | DesktopEnv::Unsupported(_) => DEFAULT_MONITORS,
    }
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
}

fn standard_and_path_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push_unique = |dir: PathBuf| {
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };

    for dir in STANDARD_BIN_DIRS {
        push_unique(PathBuf::from(dir));
    }
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            push_unique(dir);
        }
    }
    dirs
}

fn find_executable_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable_file(candidate))
}

fn find_native_monitor_in(desktop: &DesktopEnv, dirs: &[PathBuf]) -> Option<NativeMonitor> {
    for &id in native_monitor_candidates(desktop) {
        if let Some(bin) = find_executable_in_dirs(id, dirs) {
            return Some(NativeMonitor { id, bin });
        }
    }
    None
}

fn find_native_monitor(desktop: &DesktopEnv) -> Option<NativeMonitor> {
    let dirs = standard_and_path_dirs();
    find_native_monitor_in(desktop, &dirs)
}

pub(crate) fn find_tool(name: &str) -> Option<PathBuf> {
    find_executable_in_dirs(name, &standard_and_path_dirs())
}

/// Spawn a native system monitor detached without waiting for exit.
pub fn launch_native_monitor(monitor: &NativeMonitor) -> Result<(), String> {
    Command::new(&monitor.bin)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Failed to launch {}: {err}", monitor.id))
}

fn resolve_argus_executable_from(
    current_exe: &Path,
    appimage: Option<&OsStr>,
    appdir: Option<&OsStr>,
) -> Result<PathBuf, String> {
    let resolved = if let Some(appdir) = appdir.filter(|v| !v.is_empty())
        && let Some(appimage) = appimage.filter(|v| !v.is_empty())
    {
        let appdir_path = Path::new(appdir);
        let appimage_path = Path::new(appimage);
        if appdir_path.is_absolute() && appimage_path.is_absolute() {
            let exe_cmp =
                fs::canonicalize(current_exe).unwrap_or_else(|_| current_exe.to_path_buf());
            let appdir_cmp =
                fs::canonicalize(appdir_path).unwrap_or_else(|_| appdir_path.to_path_buf());
            let inside_appdir =
                exe_cmp.starts_with(&appdir_cmp) || current_exe.starts_with(appdir_path);
            if inside_appdir && is_executable_file(appimage_path) {
                Some(appimage_path.to_path_buf())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let candidate = match resolved {
        Some(path) => path,
        None => {
            if let Some(raw) = current_exe.to_str()
                && raw.ends_with(" (deleted)")
            {
                return Err("Current executable path is marked as (deleted)".to_string());
            }
            current_exe.to_path_buf()
        }
    };

    let canonical = fs::canonicalize(&candidate).unwrap_or(candidate);
    let raw = canonical
        .to_str()
        .ok_or_else(|| "Executable path is not valid UTF-8".to_string())?;
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return Err("Executable path contains invalid control characters".to_string());
    }
    if !is_executable_file(&canonical) {
        return Err(format!(
            "Resolved executable '{}' is not an existing regular executable file",
            canonical.display()
        ));
    }

    Ok(canonical)
}

pub(crate) fn resolve_argus_executable() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|err| format!("Failed to locate current executable: {err}"))?;
    resolve_argus_executable_from(
        &exe,
        std::env::var_os("APPIMAGE").as_deref(),
        std::env::var_os("APPDIR").as_deref(),
    )
}

fn try_current_argus_executable() -> Option<PathBuf> {
    resolve_argus_executable().ok()
}

pub(crate) fn format_shell_command(exe: &Path) -> Result<String, String> {
    let raw = exe
        .to_str()
        .ok_or_else(|| "Executable path is not valid UTF-8".to_string())?;
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return Err("Executable path contains invalid control characters".to_string());
    }

    const QUOTE_CHARS: &[char] = &[
        ' ', '\t', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')',
        '`', '=',
    ];
    if !raw.chars().any(|c| QUOTE_CHARS.contains(&c)) {
        return Ok(raw.to_string());
    }

    let mut out = String::with_capacity(raw.len() + 8);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' | '"' | '$' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out.push('"');
    Ok(out)
}

pub(crate) fn format_desktop_exec_for_shortcut(exe: &Path) -> Result<String, String> {
    let raw = exe
        .to_str()
        .ok_or_else(|| "Executable path is not valid UTF-8".to_string())?;
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return Err("Executable path contains invalid control characters".to_string());
    }

    let pct_escaped = raw.replace('%', "%%");
    const QUOTE_CHARS: &[char] = &[
        ' ', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`', '=',
    ];
    if !pct_escaped.chars().any(|c| QUOTE_CHARS.contains(&c)) {
        return Ok(pct_escaped);
    }

    let mut out = String::with_capacity(pct_escaped.len() + 12);
    out.push('"');
    for ch in pct_escaped.chars() {
        match ch {
            '\\' => out.push_str("\\\\\\\\"),
            '"' => out.push_str("\\\\\""),
            '`' => out.push_str("\\\\`"),
            '$' => out.push_str("\\\\$"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    Ok(out)
}

pub(crate) fn unquote_first_arg(cmd: &str) -> String {
    let trimmed = cmd.trim();
    if let Some(quote) = trimmed.chars().next().filter(|&c| c == '"' || c == '\'') {
        let mut out = String::new();
        let mut escaped = false;
        for ch in trimmed[quote.len_utf8()..].chars() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' && quote == '"' {
                escaped = true;
            } else if ch == quote {
                return out;
            } else {
                out.push(ch);
            }
        }
        return out;
    }

    trimmed
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn is_argus_command(cmd: &str, current_exe: Option<&Path>) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains("argus-linux") {
        return true;
    }
    if let Some(exe) = current_exe
        && let Some(exe_str) = exe.to_str()
    {
        if trimmed == exe_str || unquote_first_arg(trimmed) == exe_str {
            return true;
        }
        if let Ok(formatted) = format_shell_command(exe)
            && trimmed == formatted
        {
            return true;
        }
    }
    false
}

fn is_ctrl_shift_esc_accel(accel: &str) -> bool {
    let lower = accel.trim().to_ascii_lowercase();
    lower == ACCEL_PRIMARY.to_ascii_lowercase() || lower == ACCEL_CONTROL.to_ascii_lowercase()
}

fn parse_gvariant_string_literal<'a>(input: &'a str) -> Result<(String, &'a str), String> {
    let mut chars = input.char_indices();
    let Some((_, quote)) = chars.next() else {
        return Err("Unexpected end of GVariant string".to_string());
    };
    if quote != '\'' && quote != '"' {
        return Err(format!("Expected GVariant string quote, got '{quote}'"));
    }

    let mut out = String::new();
    while let Some((idx, ch)) = chars.next() {
        if ch == quote {
            return Ok((out, &input[idx + ch.len_utf8()..]));
        }
        if ch == '\\' {
            let Some((_, esc)) = chars.next() else {
                return Err("Unterminated escape sequence in GVariant string".to_string());
            };
            match esc {
                '\\' => out.push('\\'),
                '\'' => out.push('\''),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\x08'),
                'f' => out.push('\x0c'),
                other => out.push(other),
            }
        } else {
            out.push(ch);
        }
    }

    Err("Unterminated GVariant string literal".to_string())
}

pub(crate) fn parse_gvariant_str(raw: &str) -> Result<String, String> {
    let mut rest = raw.trim();
    if let Some(after_type) = rest.strip_prefix("@s") {
        let trimmed = after_type.trim_start();
        if trimmed.len() == after_type.len() {
            return Err("Invalid @s GVariant prefix".to_string());
        }
        rest = trimmed;
    }

    let (value, trailing) = parse_gvariant_string_literal(rest)?;
    if !trailing.trim().is_empty() {
        return Err("Unexpected trailing characters in GVariant string".to_string());
    }
    Ok(value)
}

pub(crate) fn format_gvariant_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('\'');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            _ => out.push(ch),
        }
    }
    out.push('\'');
    out
}

pub(crate) fn parse_gvariant_str_array(raw: &str) -> Result<Vec<String>, String> {
    let mut rest = raw.trim();
    if let Some(after_type) = rest.strip_prefix("@as") {
        let trimmed = after_type.trim_start();
        if trimmed.len() == after_type.len() {
            return Err("Invalid @as GVariant prefix".to_string());
        }
        rest = trimmed;
    }

    rest = rest
        .strip_prefix('[')
        .ok_or_else(|| "Expected '[' at start of GVariant string array".to_string())?;
    let mut items = Vec::new();

    loop {
        rest = rest.trim_start();
        if let Some(after_close) = rest.strip_prefix(']') {
            if !after_close.trim().is_empty() {
                return Err("Unexpected trailing characters after GVariant array".to_string());
            }
            return Ok(items);
        }

        let (item, after_item) = parse_gvariant_string_literal(rest)?;
        items.push(item);
        rest = after_item.trim_start();

        if let Some(after_comma) = rest.strip_prefix(',') {
            rest = after_comma;
        } else if !rest.starts_with(']') {
            return Err("Expected ',' or ']' in GVariant string array".to_string());
        }
    }
}

pub(crate) fn format_gvariant_str_array(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let formatted: Vec<String> = items.iter().map(|s| format_gvariant_str(s)).collect();
    format!("[{}]", formatted.join(", "))
}

pub(crate) fn add_slot_if_absent(items: &mut Vec<String>, slot: &str) -> bool {
    if items.iter().any(|existing| existing == slot) {
        false
    } else {
        items.push(slot.to_string());
        true
    }
}

pub(crate) fn remove_slot(items: &mut Vec<String>, slot: &str) -> bool {
    let before = items.len();
    items.retain(|existing| existing != slot);
    items.len() != before
}

fn run_command_output(bin: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Failed to execute '{}': {err}", bin.display()))
}

pub(crate) fn run_gsettings(gsettings: &Path, args: &[&str]) -> Result<String, String> {
    let output = run_command_output(gsettings, args)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("gsettings {:?} failed with {}", args, output.status)
        } else {
            stderr
        })
    }
}

pub(crate) fn ensure_gsettings_schema(required_schema: &str) -> Result<PathBuf, String> {
    let gsettings = find_tool("gsettings")
        .ok_or_else(|| "gsettings command not found in PATH or standard directories".to_string())?;
    let schemas = run_gsettings(&gsettings, &["list-schemas"])?;
    if schemas.lines().map(str::trim).any(|s| s == required_schema) {
        Ok(gsettings)
    } else {
        Err(format!(
            "GSettings schema '{required_schema}' is not installed"
        ))
    }
}

fn detect_gnome_status(current_exe: Option<&Path>) -> (ShortcutState, Option<String>) {
    let gsettings = match ensure_gsettings_schema(GNOME_MEDIA_KEYS_SCHEMA) {
        Ok(bin) => bin,
        Err(detail) => return (ShortcutState::Unsupported, Some(detail)),
    };

    let Ok(list_raw) = run_gsettings(
        &gsettings,
        &["get", GNOME_MEDIA_KEYS_SCHEMA, GNOME_CUSTOM_KEYBINDINGS_KEY],
    ) else {
        return (ShortcutState::Default, None);
    };
    let Ok(slots) = parse_gvariant_str_array(&list_raw) else {
        return (ShortcutState::Default, None);
    };
    if !slots.iter().any(|s| s == GNOME_SLOT_PATH) {
        return (ShortcutState::Default, None);
    }

    let Ok(binding_raw) = run_gsettings(&gsettings, &["get", GNOME_RELOCATABLE_SCHEMA, "binding"])
    else {
        return (ShortcutState::Default, None);
    };
    let Ok(binding) = parse_gvariant_str(&binding_raw) else {
        return (ShortcutState::Default, None);
    };
    if !is_ctrl_shift_esc_accel(&binding) {
        return (ShortcutState::Default, None);
    }

    let Ok(cmd_raw) = run_gsettings(&gsettings, &["get", GNOME_RELOCATABLE_SCHEMA, "command"])
    else {
        return (ShortcutState::Default, None);
    };
    let Ok(cmd) = parse_gvariant_str(&cmd_raw) else {
        return (ShortcutState::Default, None);
    };

    if is_argus_command(&cmd, current_exe) {
        (ShortcutState::Replaced, None)
    } else {
        (ShortcutState::Default, None)
    }
}

fn enable_gnome_shortcut() -> Result<(), String> {
    let gsettings = ensure_gsettings_schema(GNOME_MEDIA_KEYS_SCHEMA)?;
    let exe = resolve_argus_executable()?;
    let cmd = format_shell_command(&exe)?;

    let name_gv = format_gvariant_str("Argus");
    let cmd_gv = format_gvariant_str(&cmd);
    let binding_gv = format_gvariant_str(ACCEL_PRIMARY);

    run_gsettings(
        &gsettings,
        &["set", GNOME_RELOCATABLE_SCHEMA, "name", &name_gv],
    )?;
    run_gsettings(
        &gsettings,
        &["set", GNOME_RELOCATABLE_SCHEMA, "command", &cmd_gv],
    )?;
    run_gsettings(
        &gsettings,
        &["set", GNOME_RELOCATABLE_SCHEMA, "binding", &binding_gv],
    )?;

    let list_raw = run_gsettings(
        &gsettings,
        &["get", GNOME_MEDIA_KEYS_SCHEMA, GNOME_CUSTOM_KEYBINDINGS_KEY],
    )?;
    let mut slots = parse_gvariant_str_array(&list_raw)?;
    if add_slot_if_absent(&mut slots, GNOME_SLOT_PATH) {
        let updated = format_gvariant_str_array(&slots);
        run_gsettings(
            &gsettings,
            &[
                "set",
                GNOME_MEDIA_KEYS_SCHEMA,
                GNOME_CUSTOM_KEYBINDINGS_KEY,
                &updated,
            ],
        )?;
    }
    Ok(())
}

fn restore_gnome_shortcut() -> Result<(), String> {
    let gsettings = ensure_gsettings_schema(GNOME_MEDIA_KEYS_SCHEMA)?;
    let list_raw = run_gsettings(
        &gsettings,
        &["get", GNOME_MEDIA_KEYS_SCHEMA, GNOME_CUSTOM_KEYBINDINGS_KEY],
    )?;
    let mut slots = parse_gvariant_str_array(&list_raw)?;
    if remove_slot(&mut slots, GNOME_SLOT_PATH) {
        let updated = format_gvariant_str_array(&slots);
        run_gsettings(
            &gsettings,
            &[
                "set",
                GNOME_MEDIA_KEYS_SCHEMA,
                GNOME_CUSTOM_KEYBINDINGS_KEY,
                &updated,
            ],
        )?;
    }
    run_gsettings(&gsettings, &["reset-recursively", GNOME_RELOCATABLE_SCHEMA])?;
    Ok(())
}

fn detect_cinnamon_status(current_exe: Option<&Path>) -> (ShortcutState, Option<String>) {
    let gsettings = match ensure_gsettings_schema(CINNAMON_KEYBINDINGS_SCHEMA) {
        Ok(bin) => bin,
        Err(detail) => return (ShortcutState::Unsupported, Some(detail)),
    };

    let Ok(list_raw) = run_gsettings(
        &gsettings,
        &["get", CINNAMON_KEYBINDINGS_SCHEMA, CINNAMON_CUSTOM_LIST_KEY],
    ) else {
        return (ShortcutState::Default, None);
    };
    let Ok(slots) = parse_gvariant_str_array(&list_raw) else {
        return (ShortcutState::Default, None);
    };
    if !slots.iter().any(|s| s == CINNAMON_SLOT_ID) {
        return (ShortcutState::Default, None);
    }

    let Ok(binding_raw) =
        run_gsettings(&gsettings, &["get", CINNAMON_RELOCATABLE_SCHEMA, "binding"])
    else {
        return (ShortcutState::Default, None);
    };
    let Ok(bindings) = parse_gvariant_str_array(&binding_raw) else {
        return (ShortcutState::Default, None);
    };
    if !bindings.iter().any(|b| is_ctrl_shift_esc_accel(b)) {
        return (ShortcutState::Default, None);
    }

    let Ok(cmd_raw) = run_gsettings(&gsettings, &["get", CINNAMON_RELOCATABLE_SCHEMA, "command"])
    else {
        return (ShortcutState::Default, None);
    };
    let Ok(cmd) = parse_gvariant_str(&cmd_raw) else {
        return (ShortcutState::Default, None);
    };

    if is_argus_command(&cmd, current_exe) {
        (ShortcutState::Replaced, None)
    } else {
        (ShortcutState::Default, None)
    }
}

fn enable_cinnamon_shortcut() -> Result<(), String> {
    let gsettings = ensure_gsettings_schema(CINNAMON_KEYBINDINGS_SCHEMA)?;
    let exe = resolve_argus_executable()?;
    let cmd = format_shell_command(&exe)?;

    let name_gv = format_gvariant_str("Argus");
    let cmd_gv = format_gvariant_str(&cmd);
    let binding_gv = format_gvariant_str_array(&[ACCEL_PRIMARY.to_string()]);

    run_gsettings(
        &gsettings,
        &["set", CINNAMON_RELOCATABLE_SCHEMA, "name", &name_gv],
    )?;
    run_gsettings(
        &gsettings,
        &["set", CINNAMON_RELOCATABLE_SCHEMA, "command", &cmd_gv],
    )?;
    run_gsettings(
        &gsettings,
        &["set", CINNAMON_RELOCATABLE_SCHEMA, "binding", &binding_gv],
    )?;

    let list_raw = run_gsettings(
        &gsettings,
        &["get", CINNAMON_KEYBINDINGS_SCHEMA, CINNAMON_CUSTOM_LIST_KEY],
    )?;
    let mut slots = parse_gvariant_str_array(&list_raw)?;
    if add_slot_if_absent(&mut slots, CINNAMON_SLOT_ID) {
        let updated = format_gvariant_str_array(&slots);
        run_gsettings(
            &gsettings,
            &[
                "set",
                CINNAMON_KEYBINDINGS_SCHEMA,
                CINNAMON_CUSTOM_LIST_KEY,
                &updated,
            ],
        )?;
    }
    Ok(())
}

fn restore_cinnamon_shortcut() -> Result<(), String> {
    let gsettings = ensure_gsettings_schema(CINNAMON_KEYBINDINGS_SCHEMA)?;
    let list_raw = run_gsettings(
        &gsettings,
        &["get", CINNAMON_KEYBINDINGS_SCHEMA, CINNAMON_CUSTOM_LIST_KEY],
    )?;
    let mut slots = parse_gvariant_str_array(&list_raw)?;
    if remove_slot(&mut slots, CINNAMON_SLOT_ID) {
        let updated = format_gvariant_str_array(&slots);
        run_gsettings(
            &gsettings,
            &[
                "set",
                CINNAMON_KEYBINDINGS_SCHEMA,
                CINNAMON_CUSTOM_LIST_KEY,
                &updated,
            ],
        )?;
    }
    run_gsettings(
        &gsettings,
        &["reset-recursively", CINNAMON_RELOCATABLE_SCHEMA],
    )?;
    Ok(())
}

pub(crate) fn query_xfce_property_at(
    xfconf: &Path,
    property: &str,
) -> Result<Option<String>, String> {
    let output = run_command_output(xfconf, &["-c", XFCE_CHANNEL, "-p", property])?;
    if output.status.success() {
        Ok(Some(
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        ))
    } else {
        Ok(None)
    }
}

fn query_xfce_property(xfconf: &Path) -> Result<Option<String>, String> {
    query_xfce_property_at(xfconf, XFCE_PROPERTY)
}

pub(crate) fn run_xfconf_write(xfconf: &Path, args: &[&str]) -> Result<(), String> {
    let output = run_command_output(xfconf, args)?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("xfconf-query {:?} failed with {}", args, output.status)
        } else {
            stderr
        })
    }
}

pub(crate) fn set_xfce_property_string_at(
    xfconf: &Path,
    property: &str,
    value: &str,
    existed: bool,
) -> Result<(), String> {
    if existed {
        if run_xfconf_write(xfconf, &["-c", XFCE_CHANNEL, "-p", property, "-s", value]).is_ok() {
            return Ok(());
        }
        return run_xfconf_write(
            xfconf,
            &[
                "-c",
                XFCE_CHANNEL,
                "-p",
                property,
                "-n",
                "-t",
                "string",
                "-s",
                value,
            ],
        );
    }

    if run_xfconf_write(
        xfconf,
        &[
            "-c",
            XFCE_CHANNEL,
            "-p",
            property,
            "-n",
            "-t",
            "string",
            "-s",
            value,
        ],
    )
    .is_ok()
    {
        return Ok(());
    }
    run_xfconf_write(xfconf, &["-c", XFCE_CHANNEL, "-p", property, "-s", value])
}

fn set_xfce_property_string(xfconf: &Path, value: &str, existed: bool) -> Result<(), String> {
    set_xfce_property_string_at(xfconf, XFCE_PROPERTY, value, existed)
}

fn detect_xfce_status(current_exe: Option<&Path>) -> (ShortcutState, Option<String>) {
    let Some(xfconf) = find_tool("xfconf-query") else {
        return (
            ShortcutState::Unsupported,
            Some("xfconf-query command not found in PATH or standard directories".to_string()),
        );
    };

    let Ok(Some(cmd)) = query_xfce_property(&xfconf) else {
        return (ShortcutState::Default, None);
    };
    if is_argus_command(&cmd, current_exe) {
        (ShortcutState::Replaced, None)
    } else {
        (ShortcutState::Default, None)
    }
}

fn enable_xfce_shortcut_with(
    xfconf: &Path,
    exe: &Path,
    saved_xfce_prev: &mut Option<String>,
) -> Result<(), String> {
    let cmd = format_shell_command(exe)?;

    let existing = query_xfce_property(xfconf)?;
    let prev_to_save = match &existing {
        Some(prev) if !prev.trim().is_empty() && !is_argus_command(prev, Some(exe)) => {
            Some(prev.trim().to_owned())
        }
        _ => None,
    };

    set_xfce_property_string(xfconf, &cmd, existing.is_some())?;
    if let Some(prev) = prev_to_save {
        *saved_xfce_prev = Some(prev);
    }
    Ok(())
}

fn enable_xfce_shortcut(saved_xfce_prev: &mut Option<String>) -> Result<(), String> {
    let xfconf = find_tool("xfconf-query").ok_or_else(|| {
        "xfconf-query command not found in PATH or standard directories".to_string()
    })?;
    let exe = resolve_argus_executable()?;
    enable_xfce_shortcut_with(&xfconf, &exe, saved_xfce_prev)
}

fn restore_xfce_shortcut_with(
    xfconf: &Path,
    current_exe: Option<&Path>,
    saved_xfce_prev: &mut Option<String>,
) -> Result<(), String> {
    if let Some(prev) = saved_xfce_prev.as_deref() {
        let trimmed = prev.trim();
        if !trimmed.is_empty() && !is_argus_command(trimmed, current_exe) {
            let existed = query_xfce_property(xfconf)?.is_some();
            set_xfce_property_string(xfconf, trimmed, existed)?;
            *saved_xfce_prev = None;
            return Ok(());
        }
    }

    if query_xfce_property(xfconf)?.is_some() {
        run_xfconf_write(xfconf, &["-c", XFCE_CHANNEL, "-p", XFCE_PROPERTY, "-r"])?;
    }
    *saved_xfce_prev = None;
    Ok(())
}

fn restore_xfce_shortcut(saved_xfce_prev: &mut Option<String>) -> Result<(), String> {
    let xfconf = find_tool("xfconf-query").ok_or_else(|| {
        "xfconf-query command not found in PATH or standard directories".to_string()
    })?;
    let current_exe = try_current_argus_executable();
    restore_xfce_shortcut_with(&xfconf, current_exe.as_deref(), saved_xfce_prev)
}

fn user_data_applications_dir_from(
    xdg_data_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    xdg_data_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            home.filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".local").join("share"))
        })
        .map(|base| base.join("applications"))
}

pub(crate) fn user_data_applications_dir() -> Option<PathBuf> {
    user_data_applications_dir_from(
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

pub(crate) fn atomic_write_file(
    path: &Path,
    prefix: &str,
    mode: u32,
    content: &[u8],
) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = dir.join(format!(
        ".{prefix}-{}-{seq}-{nanos}.tmp",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)?;
    let result = (|| {
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.write_all(content)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn read_regular_nofollow_text(path: &Path) -> io::Result<Option<String>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };

    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Desktop entry path is not a regular file",
        ));
    }

    let mut bytes = Vec::new();
    file.take(MAX_DESKTOP_ENTRY_BYTES).read_to_end(&mut bytes)?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

pub(crate) fn has_managed_marker(content: &str) -> bool {
    content
        .lines()
        .any(|line| line.trim() == MANAGED_DESKTOP_MARKER)
}

fn render_kde_desktop_entry(exe: &Path) -> Result<String, String> {
    let exec = format_desktop_exec_for_shortcut(exe)?;
    Ok(format!(
        "[Desktop Entry]\n\
         {MANAGED_DESKTOP_MARKER}\n\
         Type=Application\n\
         Name=Argus\n\
         GenericName=Task Manager\n\
         Exec={exec}\n\
         Icon=dev.argus.taskmanager\n\
         Terminal=false\n\
         Categories=System;Monitor;\n\
         StartupWMClass=dev.argus.taskmanager\n\
         NoDisplay=false\n"
    ))
}

fn system_kde_desktop_matches(exe: &Path, system_desktop: &Path, canonical_bin: &Path) -> bool {
    if !fs::metadata(system_desktop).is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    let expected_bin =
        fs::canonicalize(canonical_bin).unwrap_or_else(|_| canonical_bin.to_path_buf());
    exe == canonical_bin || exe == expected_bin
}

fn ensure_kde_desktop_entry_in(
    exe: &Path,
    apps_dir: &Path,
    system_desktop: &Path,
    canonical_bin: &Path,
) -> Result<bool, String> {
    let user_file = apps_dir.join(KDE_DESKTOP_ID);
    if system_kde_desktop_matches(exe, system_desktop, canonical_bin) {
        let _ = remove_managed_desktop_entry(&user_file);
        return Ok(false);
    }

    let newly_created = match read_regular_nofollow_text(&user_file) {
        Ok(None) => true,
        Ok(Some(existing)) if has_managed_marker(&existing) => false,
        Ok(Some(_)) => {
            // Preserve user-customized desktop entries lacking the Argus marker.
            return Ok(false);
        }
        Err(err) if err.raw_os_error() == Some(libc::ELOOP) => {
            return Err(format!(
                "Refusing to overwrite symlink desktop entry '{}'",
                user_file.display()
            ));
        }
        Err(err) => {
            return Err(format!(
                "Failed to inspect desktop entry '{}': {err}",
                user_file.display()
            ));
        }
    };

    let content = render_kde_desktop_entry(exe)?;
    atomic_write_file(&user_file, "argus-desktop", 0o644, content.as_bytes()).map_err(|err| {
        format!(
            "Failed to write desktop entry '{}': {err}",
            user_file.display()
        )
    })?;
    Ok(newly_created)
}

pub(crate) fn remove_managed_desktop_entry(path: &Path) -> Result<(), String> {
    match read_regular_nofollow_text(path) {
        Ok(None) => Ok(()),
        Ok(Some(content)) if has_managed_marker(&content) => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(format!(
                "Failed to remove managed desktop entry '{}': {err}",
                path.display()
            )),
        },
        Ok(Some(_)) => Ok(()),
        Err(err) if err.raw_os_error() == Some(libc::ELOOP) => Ok(()),
        Err(err) => Err(format!(
            "Failed to inspect desktop entry '{}': {err}",
            path.display()
        )),
    }
}

pub(crate) async fn connect_session_bus() -> Result<zbus::Connection, String> {
    let builder = zbus::connection::Builder::session()
        .map_err(|err| format!("Failed to configure session D-Bus connection: {err}"))?;
    builder
        .method_timeout(DBUS_TIMEOUT)
        .build()
        .await
        .map_err(|err| format!("Failed to connect to session D-Bus: {err}"))
}

async fn kde_get_shortcut(conn: &zbus::Connection) -> Result<Vec<i32>, zbus::Error> {
    let reply = conn
        .call_method(
            Some(KDE_SERVICE),
            KDE_OBJECT_PATH,
            Some(KDE_INTERFACE),
            "shortcut",
            &(&KDE_ACTION_ID[..],),
        )
        .await?;
    reply.body().deserialize::<Vec<i32>>()
}

pub(crate) fn is_kglobalaccel_unavailable(err: &zbus::Error) -> bool {
    if let zbus::Error::MethodError(name, _, _) = err {
        let name_str = name.as_str();
        return matches!(
            name_str,
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
                | "org.freedesktop.DBus.Error.UnknownObject"
                | "org.freedesktop.DBus.Error.UnknownInterface"
                | "org.freedesktop.DBus.Error.UnknownMethod"
        );
    }
    false
}

fn detect_kde_status() -> (ShortcutState, Option<String>) {
    zbus::block_on(async move {
        let conn = match connect_session_bus().await {
            Ok(conn) => conn,
            Err(detail) => return (ShortcutState::Unsupported, Some(detail)),
        };

        match kde_get_shortcut(&conn).await {
            Ok(keys) => {
                if keys.contains(&QT_CTRL_SHIFT_ESC) {
                    (ShortcutState::Replaced, None)
                } else {
                    (ShortcutState::Default, None)
                }
            }
            Err(err) if is_kglobalaccel_unavailable(&err) => (
                ShortcutState::Unsupported,
                Some(format!("KDE KGlobalAccel service unavailable: {err}")),
            ),
            Err(err) => (
                ShortcutState::Unsupported,
                Some(format!("Failed to query KDE KGlobalAccel: {err}")),
            ),
        }
    })
}

fn enable_kde_shortcut() -> Result<(), String> {
    let exe = resolve_argus_executable()?;
    let apps_dir = user_data_applications_dir()
        .ok_or_else(|| "Unable to determine user applications directory".to_string())?;
    let desktop_path = apps_dir.join(KDE_DESKTOP_ID);
    let created_desktop_entry = ensure_kde_desktop_entry_in(
        &exe,
        &apps_dir,
        Path::new(KDE_SYSTEM_DESKTOP_PATH),
        Path::new(KDE_CANONICAL_BIN_PATH),
    )?;

    let dbus_result = zbus::block_on(async move {
        let conn = connect_session_bus().await?;

        conn.call_method(
            Some(KDE_SERVICE),
            KDE_OBJECT_PATH,
            Some(KDE_INTERFACE),
            "doRegister",
            &(&KDE_ACTION_ID[..],),
        )
        .await
        .map_err(|err| format!("KDE KGlobalAccel doRegister failed: {err}"))?;

        let assign_result = async {
            let assigned_reply = conn
                .call_method(
                    Some(KDE_SERVICE),
                    KDE_OBJECT_PATH,
                    Some(KDE_INTERFACE),
                    "setShortcut",
                    &(
                        &KDE_ACTION_ID[..],
                        &[QT_CTRL_SHIFT_ESC][..],
                        KGLOBALACCEL_NO_AUTOLOADING,
                    ),
                )
                .await
                .map_err(|err| format!("KDE KGlobalAccel setShortcut failed: {err}"))?;
            let assigned = assigned_reply
                .body()
                .deserialize::<Vec<i32>>()
                .unwrap_or_default();

            if assigned.contains(&QT_CTRL_SHIFT_ESC) {
                return Ok(());
            }

            // Fall back to setForeignShortcut on Plasma 6 when setShortcut yields no key.
            let _ = conn
                .call_method(
                    Some(KDE_SERVICE),
                    KDE_OBJECT_PATH,
                    Some(KDE_INTERFACE),
                    "setForeignShortcut",
                    &(&KDE_ACTION_ID[..], &[QT_CTRL_SHIFT_ESC][..]),
                )
                .await;

            let verified = kde_get_shortcut(&conn)
                .await
                .map_err(|err| format!("Failed to verify KDE shortcut assignment: {err}"))?;
            if verified.contains(&QT_CTRL_SHIFT_ESC) {
                Ok(())
            } else {
                Err(
                    "KDE KGlobalAccel did not assign Ctrl+Shift+Esc (it may conflict with another shortcut)"
                        .to_string(),
                )
            }
        }
        .await;

        if assign_result.is_err() {
            let _ = conn
                .call_method(
                    Some(KDE_SERVICE),
                    KDE_OBJECT_PATH,
                    Some(KDE_INTERFACE),
                    "unregister",
                    &(KDE_DESKTOP_ID, "_launch"),
                )
                .await;
        }

        assign_result
    });

    if dbus_result.is_err() && created_desktop_entry {
        let _ = remove_managed_desktop_entry(&desktop_path);
    }

    dbus_result
}

fn restore_kde_shortcut() -> Result<(), String> {
    zbus::block_on(async move {
        let conn = connect_session_bus().await?;

        let empty_keys: &[i32] = &[];
        conn.call_method(
            Some(KDE_SERVICE),
            KDE_OBJECT_PATH,
            Some(KDE_INTERFACE),
            "setShortcut",
            &(&KDE_ACTION_ID[..], empty_keys, KGLOBALACCEL_NO_AUTOLOADING),
        )
        .await
        .map_err(|err| format!("KDE KGlobalAccel setShortcut clear failed: {err}"))?;

        conn.call_method(
            Some(KDE_SERVICE),
            KDE_OBJECT_PATH,
            Some(KDE_INTERFACE),
            "unregister",
            &(KDE_DESKTOP_ID, "_launch"),
        )
        .await
        .map_err(|err| format!("KDE KGlobalAccel unregister failed: {err}"))?;

        Ok::<(), String>(())
    })?;

    if let Some(apps_dir) = user_data_applications_dir() {
        remove_managed_desktop_entry(&apps_dir.join(KDE_DESKTOP_ID))?;
    }
    Ok(())
}

/// Detect the active desktop environment, native monitor, and shortcut status.
pub fn detect_status() -> ShortcutStatus {
    let desktop = DesktopEnv::detect();
    let native_monitor = find_native_monitor(&desktop);
    let current_exe = try_current_argus_executable();

    let (state, detail) = match &desktop {
        DesktopEnv::Gnome => detect_gnome_status(current_exe.as_deref()),
        DesktopEnv::Cinnamon => detect_cinnamon_status(current_exe.as_deref()),
        DesktopEnv::Xfce => detect_xfce_status(current_exe.as_deref()),
        DesktopEnv::Kde => detect_kde_status(),
        DesktopEnv::Unsupported(name) => {
            let msg = if name.is_empty() {
                "Unsupported or undetected desktop environment".to_string()
            } else {
                format!("Unsupported desktop environment: {name}")
            };
            (ShortcutState::Unsupported, Some(msg))
        }
    };

    ShortcutStatus {
        desktop,
        state,
        native_monitor,
        detail,
    }
}

/// Bind the global `Ctrl+Shift+Esc` shortcut to launch Argus.
pub fn enable_shortcut(saved_xfce_prev: &mut Option<String>) -> Result<(), String> {
    match DesktopEnv::detect() {
        DesktopEnv::Gnome => enable_gnome_shortcut(),
        DesktopEnv::Cinnamon => enable_cinnamon_shortcut(),
        DesktopEnv::Xfce => enable_xfce_shortcut(saved_xfce_prev),
        DesktopEnv::Kde => enable_kde_shortcut(),
        DesktopEnv::Unsupported(name) => Err(if name.is_empty() {
            "Unsupported or undetected desktop environment".to_string()
        } else {
            format!("Unsupported desktop environment: {name}")
        }),
    }
}

/// Restore the global `Ctrl+Shift+Esc` shortcut and clean up Argus bindings.
pub fn restore_shortcut(saved_xfce_prev: &mut Option<String>) -> Result<(), String> {
    match DesktopEnv::detect() {
        DesktopEnv::Gnome => restore_gnome_shortcut(),
        DesktopEnv::Cinnamon => restore_cinnamon_shortcut(),
        DesktopEnv::Xfce => restore_xfce_shortcut(saved_xfce_prev),
        DesktopEnv::Kde => restore_kde_shortcut(),
        DesktopEnv::Unsupported(name) => Err(if name.is_empty() {
            "Unsupported or undetected desktop environment".to_string()
        } else {
            format!("Unsupported desktop environment: {name}")
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "argus-taskmgr-shortcut-{name}-{}-{seq}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn desktop_env_detection_handles_variants_and_fallbacks() {
        assert_eq!(
            detect_desktop_env(Some("ubuntu:GNOME"), None),
            DesktopEnv::Gnome
        );
        assert_eq!(detect_desktop_env(Some("KDE"), None), DesktopEnv::Kde);
        assert_eq!(detect_desktop_env(Some("XFCE"), None), DesktopEnv::Xfce);
        assert_eq!(
            detect_desktop_env(Some("X-Cinnamon"), None),
            DesktopEnv::Cinnamon
        );
        // Cinnamon sessions with GNOME hints must still resolve to Cinnamon.
        assert_eq!(
            detect_desktop_env(Some("GNOME:X-Cinnamon"), None),
            DesktopEnv::Cinnamon
        );
        assert_eq!(
            detect_desktop_env(Some("Hyprland"), Some("gnome")),
            DesktopEnv::Unsupported("Hyprland".to_string())
        );
        assert_eq!(
            detect_desktop_env(Some(""), Some("plasma")),
            DesktopEnv::Kde
        );
        assert_eq!(
            detect_desktop_env(None, Some("plasmawayland")),
            DesktopEnv::Kde
        );
        assert_eq!(detect_desktop_env(Some("xubuntu"), None), DesktopEnv::Xfce);
        assert_eq!(
            detect_desktop_env(Some("lubuntu"), None),
            DesktopEnv::Unsupported("lubuntu".to_string())
        );
        assert_eq!(
            detect_desktop_env(None, Some("kubuntu")),
            DesktopEnv::Unsupported("kubuntu".to_string())
        );
        assert_eq!(
            detect_desktop_env(Some("KDE"), Some("kubuntu")),
            DesktopEnv::Kde
        );
        assert_eq!(
            detect_desktop_env(None, Some("cinnamon")),
            DesktopEnv::Cinnamon
        );
        assert_eq!(
            detect_desktop_env(None, None),
            DesktopEnv::Unsupported(String::new())
        );
        assert_eq!(DesktopEnv::Kde.display_name(), "KDE Plasma");
        assert_eq!(DesktopEnv::Cinnamon.display_name(), "Cinnamon");
        assert_eq!(
            DesktopEnv::Unsupported("Hyprland".to_string()).display_name(),
            "Hyprland"
        );
    }

    #[test]
    fn gvariant_str_array_parse_format_and_slot_idempotency() {
        assert_eq!(
            parse_gvariant_str_array("@as []").unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(
            parse_gvariant_str_array("[]").unwrap(),
            Vec::<String>::new()
        );

        let parsed = parse_gvariant_str_array(r#"['/org/gnome/a/', "b'c", 'x\\y\'z',]"#).unwrap();
        assert_eq!(parsed, vec!["/org/gnome/a/", "b'c", "x\\y'z"]);

        let formatted = format_gvariant_str_array(&parsed);
        assert_eq!(parse_gvariant_str_array(&formatted).unwrap(), parsed);
        assert_eq!(format_gvariant_str_array(&[]), "@as []");

        let mut list = Vec::new();
        assert!(add_slot_if_absent(&mut list, GNOME_SLOT_PATH));
        assert!(!add_slot_if_absent(&mut list, GNOME_SLOT_PATH));
        assert_eq!(list.len(), 1);
        assert!(remove_slot(&mut list, GNOME_SLOT_PATH));
        assert!(!remove_slot(&mut list, GNOME_SLOT_PATH));
        assert!(list.is_empty());
    }

    #[test]
    fn gvariant_str_unquoting_accel_and_argus_command_matching() {
        assert_eq!(
            parse_gvariant_str("'<Primary><Shift>Escape'").unwrap(),
            "<Primary><Shift>Escape"
        );
        assert_eq!(parse_gvariant_str(r#""foo'bar""#).unwrap(), "foo'bar");

        assert!(is_ctrl_shift_esc_accel("<Primary><Shift>Escape"));
        assert!(is_ctrl_shift_esc_accel("<control><shift>escape"));
        assert!(!is_ctrl_shift_esc_accel("<Primary>Escape"));

        let appimage = Path::new("/home/user/My Apps/Argus.AppImage");
        assert!(is_argus_command("/usr/bin/argus-linux", None));
        assert!(is_argus_command("\"/opt/argus dir/argus-linux\"", None));
        assert!(is_argus_command(
            "\"/home/user/My Apps/Argus.AppImage\"",
            Some(appimage)
        ));
        assert!(!is_argus_command("gnome-system-monitor", Some(appimage)));
    }

    #[test]
    fn managed_desktop_entry_creation_and_safe_cleanup() {
        let dir = TempDir::new("desktop");
        let apps_dir = dir.0.join("apps");
        let fake_exe = dir.0.join("argus linux");
        fs::write(&fake_exe, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&fake_exe, fs::Permissions::from_mode(0o755)).unwrap();

        let sys_desktop = dir.0.join("sys.desktop");
        let canonical_bin = dir.0.join("sys-bin");

        // Creates managed desktop file when absent and reports created = true.
        assert!(
            ensure_kde_desktop_entry_in(&fake_exe, &apps_dir, &sys_desktop, &canonical_bin)
                .unwrap()
        );
        // Existing managed file returns created = false.
        assert!(
            !ensure_kde_desktop_entry_in(&fake_exe, &apps_dir, &sys_desktop, &canonical_bin)
                .unwrap()
        );
        let target = apps_dir.join(KDE_DESKTOP_ID);
        let written = fs::read_to_string(&target).unwrap();
        assert!(has_managed_marker(&written));
        assert!(written.contains("Type=Application"));
        assert!(written.contains("Name=Argus"));
        assert!(written.contains("StartupWMClass=dev.argus.taskmanager"));
        assert!(written.contains("NoDisplay=false"));

        // Safe cleanup removes Argus-managed file.
        remove_managed_desktop_entry(&target).unwrap();
        assert!(!target.exists());

        // Never overwrites or removes a user-customized file lacking the marker.
        let custom_content =
            "[Desktop Entry]\nType=Application\nName=Custom Argus\nExec=/custom/bin\n";
        fs::write(&target, custom_content).unwrap();
        assert!(
            !ensure_kde_desktop_entry_in(&fake_exe, &apps_dir, &sys_desktop, &canonical_bin)
                .unwrap()
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), custom_content);
        remove_managed_desktop_entry(&target).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), custom_content);

        // Symlink is neither overwritten nor removed.
        fs::remove_file(&target).unwrap();
        let outside = dir.0.join("outside.desktop");
        fs::write(&outside, custom_content).unwrap();
        symlink(&outside, &target).unwrap();
        assert!(
            ensure_kde_desktop_entry_in(&fake_exe, &apps_dir, &sys_desktop, &canonical_bin)
                .is_err()
        );
        remove_managed_desktop_entry(&target).unwrap();
        assert!(fs::symlink_metadata(&target).is_ok());
        assert_eq!(fs::read_to_string(&outside).unwrap(), custom_content);
    }

    #[test]
    fn native_monitor_preference_ordering_per_de() {
        assert_eq!(native_monitor_candidates(&DesktopEnv::Kde), KDE_MONITORS);
        assert_eq!(native_monitor_candidates(&DesktopEnv::Xfce), XFCE_MONITORS);
        assert_eq!(
            native_monitor_candidates(&DesktopEnv::Gnome),
            DEFAULT_MONITORS
        );
        assert_eq!(
            native_monitor_candidates(&DesktopEnv::Cinnamon),
            DEFAULT_MONITORS
        );
        assert_eq!(
            native_monitor_candidates(&DesktopEnv::Unsupported("Hyprland".to_string())),
            DEFAULT_MONITORS
        );
        assert_eq!(KDE_MONITORS[0], "plasma-systemmonitor");
        assert_eq!(XFCE_MONITORS[0], "xfce4-taskmanager");
        assert_eq!(DEFAULT_MONITORS[0], "gnome-system-monitor");

        // Verify executable resolution ignores non-executable files and respects priority.
        let dir = TempDir::new("monitors");
        let non_exec = dir.0.join("plasma-systemmonitor");
        fs::write(&non_exec, b"not exec").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();

        let fallback = dir.0.join("ksysguard");
        fs::write(&fallback, b"exec").unwrap();
        fs::set_permissions(&fallback, fs::Permissions::from_mode(0o755)).unwrap();

        let found = find_native_monitor_in(&DesktopEnv::Kde, &[dir.0.clone()]).unwrap();
        assert_eq!(found.id, "ksysguard");
        assert_eq!(found.bin, fallback);
    }

    #[test]
    fn executable_resolution_and_command_formatting() {
        let dir = TempDir::new("exe");
        let appdir = dir.0.join("mount");
        let inner_bin = appdir.join("usr/bin/argus-linux");
        fs::create_dir_all(inner_bin.parent().unwrap()).unwrap();
        fs::write(&inner_bin, b"bin").unwrap();
        fs::set_permissions(&inner_bin, fs::Permissions::from_mode(0o755)).unwrap();

        let appimage = dir.0.join("My Apps/Argus.AppImage");
        fs::create_dir_all(appimage.parent().unwrap()).unwrap();
        fs::write(&appimage, b"appimage").unwrap();
        fs::set_permissions(&appimage, fs::Permissions::from_mode(0o755)).unwrap();

        let resolved = resolve_argus_executable_from(
            &inner_bin,
            Some(appimage.as_os_str()),
            Some(appdir.as_os_str()),
        )
        .unwrap();
        assert_eq!(resolved, fs::canonicalize(&appimage).unwrap());

        let formatted = format_shell_command(&resolved).unwrap();
        assert!(formatted.starts_with('"') && formatted.ends_with('"'));
        assert!(is_argus_command(&formatted, Some(&resolved)));

        let outside_bin = dir.0.join("argus-linux");
        fs::write(&outside_bin, b"bin").unwrap();
        fs::set_permissions(&outside_bin, fs::Permissions::from_mode(0o755)).unwrap();
        let resolved_outside = resolve_argus_executable_from(
            &outside_bin,
            Some(appimage.as_os_str()),
            Some(appdir.as_os_str()),
        )
        .unwrap();
        assert_eq!(resolved_outside, fs::canonicalize(&outside_bin).unwrap());

        let deleted = PathBuf::from("/usr/bin/argus-linux (deleted)");
        assert!(resolve_argus_executable_from(&deleted, None, None).is_err());
    }

    #[test]
    fn xfce_shortcut_preserves_saved_state_on_command_failure_and_updates_on_success() {
        let dir = TempDir::new("xfce");
        let fake_exe = dir.0.join("argus-linux");
        fs::write(&fake_exe, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&fake_exe, fs::Permissions::from_mode(0o755)).unwrap();

        let state_file = dir.0.join("xfce-state");
        fs::write(&state_file, "xfce4-taskmanager\n").unwrap();

        let fail_flag = dir.0.join("fail-write");
        let mock_xfconf = dir.0.join("xfconf-query");
        let script = format!(
            "#!/bin/sh\n\
             STATE=\"{}\"\n\
             FAIL=\"{}\"\n\
             mode=\"query\"\n\
             val=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in\n\
                 -s) mode=\"set\"; val=\"$2\"; shift 2 ;;\n\
                 -r) mode=\"reset\"; shift ;;\n\
                 -c|-p|-t) shift 2 ;;\n\
                 -n) shift ;;\n\
                 *) shift ;;\n\
               esac\n\
             done\n\
             if [ \"$mode\" = \"query\" ]; then\n\
               [ -f \"$STATE\" ] && cat \"$STATE\" && exit 0\n\
               exit 1\n\
             elif [ \"$mode\" = \"set\" ]; then\n\
               [ -f \"$FAIL\" ] && echo \"mock write failure\" >&2 && exit 1\n\
               printf '%s\\n' \"$val\" > \"$STATE\"\n\
               exit 0\n\
             elif [ \"$mode\" = \"reset\" ]; then\n\
               [ -f \"$FAIL\" ] && echo \"mock reset failure\" >&2 && exit 1\n\
               rm -f \"$STATE\"\n\
               exit 0\n\
             fi\n",
            state_file.display(),
            fail_flag.display()
        );
        fs::write(&mock_xfconf, script).unwrap();
        fs::set_permissions(&mock_xfconf, fs::Permissions::from_mode(0o755)).unwrap();

        let mut saved_prev = Some("old-monitor".to_string());

        // Failed enable must NOT overwrite saved_prev.
        fs::write(&fail_flag, b"1").unwrap();
        assert!(enable_xfce_shortcut_with(&mock_xfconf, &fake_exe, &mut saved_prev).is_err());
        assert_eq!(saved_prev.as_deref(), Some("old-monitor"));

        // Successful enable updates saved_prev with the latest non-Argus shortcut.
        fs::remove_file(&fail_flag).unwrap();
        enable_xfce_shortcut_with(&mock_xfconf, &fake_exe, &mut saved_prev).unwrap();
        assert_eq!(saved_prev.as_deref(), Some("xfce4-taskmanager"));
        assert!(
            fs::read_to_string(&state_file)
                .unwrap()
                .contains("argus-linux")
        );

        // Failed restore must NOT clear saved_prev.
        fs::write(&fail_flag, b"1").unwrap();
        assert!(
            restore_xfce_shortcut_with(&mock_xfconf, Some(&fake_exe), &mut saved_prev).is_err()
        );
        assert_eq!(saved_prev.as_deref(), Some("xfce4-taskmanager"));

        // Successful restore restores the saved command and clears saved_prev.
        fs::remove_file(&fail_flag).unwrap();
        restore_xfce_shortcut_with(&mock_xfconf, Some(&fake_exe), &mut saved_prev).unwrap();
        assert_eq!(saved_prev, None);
        assert_eq!(
            fs::read_to_string(&state_file).unwrap().trim(),
            "xfce4-taskmanager"
        );
    }
}
