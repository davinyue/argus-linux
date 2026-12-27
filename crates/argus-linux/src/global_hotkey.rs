use std::env;
use std::fmt;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt, GrabMode, Keycode, Mapping, ModMask, Window,
};
use x11rb::protocol::{ErrorKind, Event};
use x11rb::rust_connection::RustConnection;

use crate::taskmgr_shortcut::{
    self, CINNAMON_CUSTOM_LIST_KEY, CINNAMON_KEYBINDINGS_SCHEMA, DesktopEnv,
    GNOME_CUSTOM_KEYBINDINGS_KEY, GNOME_MEDIA_KEYS_SCHEMA, KDE_INTERFACE, KDE_OBJECT_PATH,
    KDE_SERVICE, KGLOBALACCEL_NO_AUTOLOADING, MANAGED_DESKTOP_MARKER, XFCE_CHANNEL,
};

const GNOME_TOGGLE_SLOT_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/argus-toggle/";
const GNOME_TOGGLE_RELOCATABLE_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/argus-toggle/";

const CINNAMON_TOGGLE_SLOT_ID: &str = "argus-toggle";
const CINNAMON_TOGGLE_RELOCATABLE_SCHEMA: &str = "org.cinnamon.desktop.keybindings.custom-keybinding:/org/cinnamon/desktop/keybindings/custom-keybindings/argus-toggle/";

const KDE_TOGGLE_DESKTOP_ID: &str = "dev.argus.toggle.desktop";
const KDE_TOGGLE_ACTION_ID: [&str; 4] = [
    KDE_TOGGLE_DESKTOP_ID,
    "_launch",
    "Argus Toggle",
    "Argus Toggle",
];

const XK_NUM_LOCK: u32 = 0xff7f;
const X11_COMMAND_TIMEOUT: Duration = Duration::from_secs(2);
const X11_RELEVANT_MOD_MASK: u16 = (1 << 0) | (1 << 2) | (1 << 3) | (1 << 6);

/// Supported non-modifier keys for global window-toggle shortcuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyKey {
    Escape,
    Space,
    Tab,
    Enter,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Letter(char),
    Digit(char),
    Function(u8),
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Backquote,
    Comma,
    Period,
    Slash,
}

impl HotkeyKey {
    fn display_label(self) -> String {
        match self {
            Self::Up => "↑".to_string(),
            Self::Down => "↓".to_string(),
            Self::Left => "←".to_string(),
            Self::Right => "→".to_string(),
            _ => self.canonical_label(),
        }
    }

    fn canonical_label(self) -> String {
        match self {
            Self::Escape => "Esc".to_string(),
            Self::Space => "Space".to_string(),
            Self::Tab => "Tab".to_string(),
            Self::Enter => "Enter".to_string(),
            Self::Insert => "Ins".to_string(),
            Self::Delete => "Del".to_string(),
            Self::Home => "Home".to_string(),
            Self::End => "End".to_string(),
            Self::PageUp => "PgUp".to_string(),
            Self::PageDown => "PgDn".to_string(),
            Self::Up => "Up".to_string(),
            Self::Down => "Down".to_string(),
            Self::Left => "Left".to_string(),
            Self::Right => "Right".to_string(),
            Self::Letter(c) => c.to_ascii_uppercase().to_string(),
            Self::Digit(c) => c.to_string(),
            Self::Function(n) => format!("F{n}"),
            Self::Minus => "-".to_string(),
            Self::Equal => "=".to_string(),
            Self::BracketLeft => "[".to_string(),
            Self::BracketRight => "]".to_string(),
            Self::Backslash => "\\".to_string(),
            Self::Semicolon => ";".to_string(),
            Self::Quote => "'".to_string(),
            Self::Backquote => "`".to_string(),
            Self::Comma => ",".to_string(),
            Self::Period => ".".to_string(),
            Self::Slash => "/".to_string(),
        }
    }

    fn parse_token(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }

        match trimmed {
            "↑" => return Some(Self::Up),
            "↓" => return Some(Self::Down),
            "←" => return Some(Self::Left),
            "→" => return Some(Self::Right),
            _ => {}
        }

        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "esc" | "escape" => Some(Self::Escape),
            "space" => Some(Self::Space),
            "tab" => Some(Self::Tab),
            "enter" | "return" => Some(Self::Enter),
            "ins" | "insert" => Some(Self::Insert),
            "del" | "delete" => Some(Self::Delete),
            "home" => Some(Self::Home),
            "end" => Some(Self::End),
            "pgup" | "pageup" | "page_up" | "page-up" | "prior" => Some(Self::PageUp),
            "pgdn" | "pagedown" | "page_down" | "page-down" | "next" => Some(Self::PageDown),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "-" | "minus" => Some(Self::Minus),
            "=" | "equal" | "equals" | "plus" => Some(Self::Equal),
            "[" | "bracketleft" => Some(Self::BracketLeft),
            "]" | "bracketright" => Some(Self::BracketRight),
            "\\" | "backslash" => Some(Self::Backslash),
            ";" | "semicolon" => Some(Self::Semicolon),
            "'" | "quote" | "apostrophe" => Some(Self::Quote),
            "`" | "backquote" | "grave" => Some(Self::Backquote),
            "," | "comma" => Some(Self::Comma),
            "." | "period" => Some(Self::Period),
            "/" | "slash" => Some(Self::Slash),
            _ => {
                if let Some(num_str) = lower.strip_prefix('f')
                    && let Ok(n) = num_str.parse::<u8>()
                    && (1..=12).contains(&n)
                {
                    return Some(Self::Function(n));
                }
                let mut chars = trimmed.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    if ch.is_ascii_alphabetic() {
                        return Some(Self::Letter(ch.to_ascii_uppercase()));
                    }
                    if ch.is_ascii_digit() {
                        return Some(Self::Digit(ch));
                    }
                }
                None
            }
        }
    }

    fn from_gpui_key_str(raw: &str) -> Option<Self> {
        match raw {
            "!" => return Some(Self::Digit('1')),
            "@" => return Some(Self::Digit('2')),
            "#" => return Some(Self::Digit('3')),
            "$" => return Some(Self::Digit('4')),
            "%" => return Some(Self::Digit('5')),
            "^" => return Some(Self::Digit('6')),
            "&" => return Some(Self::Digit('7')),
            "*" => return Some(Self::Digit('8')),
            "(" => return Some(Self::Digit('9')),
            ")" => return Some(Self::Digit('0')),
            "_" => return Some(Self::Minus),
            "+" => return Some(Self::Equal),
            "{" => return Some(Self::BracketLeft),
            "}" => return Some(Self::BracketRight),
            "|" => return Some(Self::Backslash),
            ":" => return Some(Self::Semicolon),
            "\"" => return Some(Self::Quote),
            "~" => return Some(Self::Backquote),
            "<" => return Some(Self::Comma),
            ">" => return Some(Self::Period),
            "?" => return Some(Self::Slash),
            " " => return Some(Self::Space),
            _ => {}
        }

        let lower = raw.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "" | "backspace"
                | "control"
                | "ctrl"
                | "control_l"
                | "control_r"
                | "shift"
                | "shift_l"
                | "shift_r"
                | "alt"
                | "alt_l"
                | "alt_r"
                | "super"
                | "super_l"
                | "super_r"
                | "meta"
                | "meta_l"
                | "meta_r"
                | "platform"
                | "command"
                | "cmd"
                | "win"
                | "windows"
                | "caps_lock"
                | "num_lock"
                | "scroll_lock"
                | "iso_level3_shift"
                | "mode_switch"
                | "hyper_l"
                | "hyper_r"
                | "fn"
        ) {
            return None;
        }

        Self::parse_token(&lower)
    }

    fn to_gtk_key_name(self) -> String {
        match self {
            Self::Escape => "Escape".to_string(),
            Self::Space => "space".to_string(),
            Self::Tab => "Tab".to_string(),
            Self::Enter => "Return".to_string(),
            Self::Insert => "Insert".to_string(),
            Self::Delete => "Delete".to_string(),
            Self::Home => "Home".to_string(),
            Self::End => "End".to_string(),
            Self::PageUp => "Page_Up".to_string(),
            Self::PageDown => "Page_Down".to_string(),
            Self::Up => "Up".to_string(),
            Self::Down => "Down".to_string(),
            Self::Left => "Left".to_string(),
            Self::Right => "Right".to_string(),
            Self::Letter(c) => c.to_ascii_lowercase().to_string(),
            Self::Digit(c) => c.to_string(),
            Self::Function(n) => format!("F{n}"),
            Self::Minus => "minus".to_string(),
            Self::Equal => "equal".to_string(),
            Self::BracketLeft => "bracketleft".to_string(),
            Self::BracketRight => "bracketright".to_string(),
            Self::Backslash => "backslash".to_string(),
            Self::Semicolon => "semicolon".to_string(),
            Self::Quote => "apostrophe".to_string(),
            Self::Backquote => "grave".to_string(),
            Self::Comma => "comma".to_string(),
            Self::Period => "period".to_string(),
            Self::Slash => "slash".to_string(),
        }
    }

    fn to_qt_key_code(self) -> Option<i32> {
        match self {
            Self::Escape => Some(0x0100_0000),
            Self::Tab => Some(0x0100_0001),
            Self::Enter => Some(0x0100_0004),
            Self::Insert => Some(0x0100_0006),
            Self::Delete => Some(0x0100_0007),
            Self::Home => Some(0x0100_0010),
            Self::End => Some(0x0100_0011),
            Self::Left => Some(0x0100_0012),
            Self::Up => Some(0x0100_0013),
            Self::Right => Some(0x0100_0014),
            Self::Down => Some(0x0100_0015),
            Self::PageUp => Some(0x0100_0016),
            Self::PageDown => Some(0x0100_0017),
            Self::Function(n) if (1..=12).contains(&n) => Some(0x0100_0030 + i32::from(n - 1)),
            Self::Function(_) => None,
            Self::Space => Some(0x20),
            Self::Letter(c) => {
                let upper = c.to_ascii_uppercase();
                upper.is_ascii_uppercase().then_some(i32::from(upper as u8))
            }
            Self::Digit(c) => c.is_ascii_digit().then_some(i32::from(c as u8)),
            Self::Minus => Some(i32::from(b'-')),
            Self::Equal => Some(i32::from(b'=')),
            Self::BracketLeft => Some(i32::from(b'[')),
            Self::BracketRight => Some(i32::from(b']')),
            Self::Backslash => Some(i32::from(b'\\')),
            Self::Semicolon => Some(i32::from(b';')),
            Self::Quote => Some(i32::from(b'\'')),
            Self::Backquote => Some(i32::from(b'`')),
            Self::Comma => Some(i32::from(b',')),
            Self::Period => Some(i32::from(b'.')),
            Self::Slash => Some(i32::from(b'/')),
        }
    }

    fn to_x11_keysym(self) -> u32 {
        match self {
            Self::Escape => 0xff1b,
            Self::Space => 0x0020,
            Self::Tab => 0xff09,
            Self::Enter => 0xff0d,
            Self::Insert => 0xff63,
            Self::Delete => 0xffff,
            Self::Home => 0xff50,
            Self::End => 0xff57,
            Self::PageUp => 0xff55,
            Self::PageDown => 0xff56,
            Self::Left => 0xff51,
            Self::Up => 0xff52,
            Self::Right => 0xff53,
            Self::Down => 0xff54,
            Self::Function(n) => 0xffbe + u32::from(n.saturating_sub(1)),
            Self::Letter(c) => u32::from(c.to_ascii_lowercase() as u8),
            Self::Digit(c) => u32::from(c as u8),
            Self::Minus => u32::from(b'-'),
            Self::Equal => u32::from(b'='),
            Self::BracketLeft => u32::from(b'['),
            Self::BracketRight => u32::from(b']'),
            Self::Backslash => u32::from(b'\\'),
            Self::Semicolon => u32::from(b';'),
            Self::Quote => u32::from(b'\''),
            Self::Backquote => u32::from(b'`'),
            Self::Comma => u32::from(b','),
            Self::Period => u32::from(b'.'),
            Self::Slash => u32::from(b'/'),
        }
    }
}

/// Global keyboard shortcut specification for toggling the main window.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GlobalHotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: HotkeyKey,
}

impl GlobalHotkey {
    /// Default global toggle shortcut (`Ctrl+Alt+Esc`).
    pub fn default_toggle() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            super_key: false,
            key: HotkeyKey::Escape,
        }
    }

    /// Return whether the shortcut has a safe global modifier or is a function key.
    pub fn is_valid(&self) -> bool {
        self.ctrl || self.alt || self.super_key || matches!(self.key, HotkeyKey::Function(_))
    }

    fn modifier_tokens(&self) -> Vec<String> {
        let mut tokens = Vec::with_capacity(5);
        if self.ctrl {
            tokens.push("Ctrl".to_string());
        }
        if self.alt {
            tokens.push("Alt".to_string());
        }
        if self.shift {
            tokens.push("Shift".to_string());
        }
        if self.super_key {
            tokens.push("Super".to_string());
        }
        tokens
    }

    /// Ordered human-readable tokens for UI keycap rendering.
    pub fn display_tokens(&self) -> Vec<String> {
        let mut tokens = self.modifier_tokens();
        tokens.push(self.key.display_label());
        tokens
    }

    /// Canonical `+`-separated representation suitable for persistence and round-trip parsing.
    pub fn to_canonical_string(&self) -> String {
        let mut tokens = self.modifier_tokens();
        tokens.push(self.key.canonical_label());
        tokens.join("+")
    }

    /// Parse a `+`-separated shortcut string (case-insensitive, supporting common aliases).
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }

        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut super_key = false;
        let mut key = None;

        for part in trimmed.split('+') {
            let token = part.trim();
            if token.is_empty() {
                return None;
            }
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "primary" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "super" | "meta" | "win" | "windows" | "command" | "cmd" => super_key = true,
                _ => {
                    if key.is_some() {
                        return None;
                    }
                    key = Some(HotkeyKey::parse_token(token)?);
                }
            }
        }

        let hk = Self {
            ctrl,
            alt,
            shift,
            super_key,
            key: key?,
        };
        hk.is_valid().then_some(hk)
    }

    /// Convert a GPUI keystroke event and tracked modifier state into a valid `GlobalHotkey`.
    pub fn from_gpui_keystroke(k: &gpui::Keystroke, held: gpui::Modifiers) -> Option<Self> {
        let key = HotkeyKey::from_gpui_key_str(&k.key)?;
        let hk = Self {
            ctrl: k.modifiers.control || held.control,
            alt: k.modifiers.alt || held.alt,
            shift: k.modifiers.shift || held.shift,
            super_key: k.modifiers.platform || held.platform,
            key,
        };
        hk.is_valid().then_some(hk)
    }

    /// Format as a GTK/GNOME/Cinnamon/XFCE accelerator string (e.g. `<Primary><Alt>Escape`).
    pub fn to_gtk_accel(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("<Primary>");
        }
        if self.alt {
            out.push_str("<Alt>");
        }
        if self.shift {
            out.push_str("<Shift>");
        }
        if self.super_key {
            out.push_str("<Super>");
        }
        out.push_str(&self.key.to_gtk_key_name());
        out
    }

    /// Encode as a KDE/Qt combined `Qt::Key | Qt::Modifier` integer code.
    pub fn to_kde_qt_code(&self) -> Option<i32> {
        let key_code = self.key.to_qt_key_code()?;
        let mut mods: i32 = 0;
        if self.ctrl {
            mods |= 0x0400_0000;
        }
        if self.shift {
            mods |= 0x0200_0000;
        }
        if self.alt {
            mods |= 0x0800_0000;
        }
        if self.super_key {
            mods |= 0x1000_0000;
        }
        Some(mods | key_code)
    }

    /// Map the non-modifier key to an X11 keysym.
    pub fn to_x11_keysym(&self) -> u32 {
        self.key.to_x11_keysym()
    }

    /// Map the modifier flags to an X11 `ModMask` bitfield.
    pub fn to_x11_modmask(&self) -> u16 {
        let mut mask = 0u16;
        if self.shift {
            mask |= 1 << 0;
        }
        if self.ctrl {
            mask |= 1 << 2;
        }
        if self.alt {
            mask |= 1 << 3;
        }
        if self.super_key {
            mask |= 1 << 6;
        }
        mask
    }
}

/// Errors produced when registering or clearing a global toggle shortcut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyError {
    Conflict(String),
    UnsupportedWayland { desktop: String, command: String },
    Backend(String),
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict(shortcut) => {
                write!(f, "Global shortcut '{shortcut}' is already in use")
            }
            Self::UnsupportedWayland { desktop, command } => write!(
                f,
                "Automatic global shortcut registration is not supported on {desktop} Wayland; bind '{command}' in compositor settings"
            ),
            Self::Backend(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for HotkeyError {}

fn is_wayland_session() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        || env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("wayland"))
}

fn toggle_command_for_exe(exe: &Path) -> Result<String, HotkeyError> {
    let shell_exe = taskmgr_shortcut::format_shell_command(exe).map_err(HotkeyError::Backend)?;
    Ok(format!("{shell_exe} --toggle"))
}

fn toggle_command_display() -> String {
    if let Ok(exe) = taskmgr_shortcut::resolve_argus_executable()
        && let Ok(cmd) = toggle_command_for_exe(&exe)
    {
        return cmd;
    }
    "argus-linux --toggle".to_string()
}

fn is_argus_toggle_command(cmd: &str, current_exe: Option<&Path>) -> bool {
    cmd.split_whitespace().any(|arg| arg == "--toggle")
        && taskmgr_shortcut::is_argus_command(cmd, current_exe)
}

enum X11Command {
    Apply(
        Option<GlobalHotkey>,
        mpsc::SyncSender<Result<(), HotkeyError>>,
    ),
    SetSuspended(bool),
    Shutdown,
}

struct X11ThreadHandle {
    cmd_tx: mpsc::Sender<X11Command>,
    pipe_write_fd: OwnedFd,
    join_handle: Option<JoinHandle<()>>,
}

struct ManagerInner {
    tray: crate::tray::TrayHandle,
    x11: Mutex<Option<X11ThreadHandle>>,
}

impl Drop for ManagerInner {
    fn drop(&mut self) {
        shutdown_x11_thread(&self.x11);
    }
}

/// Thread-safe manager for the system-wide window toggle shortcut across X11 and Wayland DEs.
#[derive(Clone)]
pub struct GlobalHotkeyManager {
    inner: Arc<ManagerInner>,
}

impl GlobalHotkeyManager {
    /// Create a new global hotkey manager wired to `tray` for window toggle delivery.
    pub fn new(tray: crate::tray::TrayHandle) -> Self {
        Self {
            inner: Arc::new(ManagerInner {
                tray,
                x11: Mutex::new(None),
            }),
        }
    }

    /// Register (`Some(hk)`) or unregister (`None`) the global toggle shortcut.
    pub fn apply(
        &self,
        hotkey: Option<GlobalHotkey>,
        saved_xfce: &mut Option<String>,
    ) -> Result<(), HotkeyError> {
        if let Some(ref hk) = hotkey
            && !hk.is_valid()
        {
            return Err(HotkeyError::Backend(format!(
                "Invalid global shortcut '{}'",
                hk.to_canonical_string()
            )));
        }

        if is_wayland_session() {
            shutdown_x11_thread(&self.inner.x11);
            return apply_wayland_hotkey(hotkey, saved_xfce);
        }

        if hotkey.is_none() {
            let guard = self.inner.x11.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(handle) = guard.as_ref() {
                return send_x11_apply(handle, None);
            }
            return Ok(());
        }

        let has_display = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());
        if !has_display {
            return Err(HotkeyError::Backend(
                "X11 DISPLAY environment variable is not set".to_string(),
            ));
        }

        let mut guard = self.inner.x11.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(spawn_x11_thread(self.inner.tray.clone())?);
        }
        let handle = guard
            .as_ref()
            .ok_or_else(|| HotkeyError::Backend("X11 hotkey thread unavailable".to_string()))?;
        let result = send_x11_apply(handle, hotkey);
        if let Err(HotkeyError::Backend(_)) = result {
            // Drop dead handle so a future apply can re-establish X11 if needed.
            if let Some(mut dead) = guard.take() {
                let _ = dead.cmd_tx.send(X11Command::Shutdown);
                write_wakeup_byte(dead.pipe_write_fd.as_raw_fd());
                if let Some(join) = dead.join_handle.take() {
                    let _ = join.join();
                }
            }
        }
        result
    }

    /// Temporarily suspend active hotkey grabs while recording a new shortcut in Settings.
    pub fn set_suspended(&self, suspended: bool) {
        if is_wayland_session() {
            return;
        }

        let guard = self.inner.x11.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = guard.as_ref() {
            let _ = handle.cmd_tx.send(X11Command::SetSuspended(suspended));
            write_wakeup_byte(handle.pipe_write_fd.as_raw_fd());
        }
    }

    /// Stop the background X11 listener and release active X11 key grabs.
    pub fn shutdown(&self) {
        shutdown_x11_thread(&self.inner.x11);
    }
}

fn shutdown_x11_thread(slot: &Mutex<Option<X11ThreadHandle>>) {
    let mut handle = {
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(ref mut handle) = handle {
        let _ = handle.cmd_tx.send(X11Command::Shutdown);
        write_wakeup_byte(handle.pipe_write_fd.as_raw_fd());
        if let Some(join) = handle.join_handle.take()
            && join.thread().id() != std::thread::current().id()
        {
            let _ = join.join();
        }
    }
}

fn send_x11_apply(
    handle: &X11ThreadHandle,
    hotkey: Option<GlobalHotkey>,
) -> Result<(), HotkeyError> {
    let (reply_tx, reply_rx) = mpsc::sync_channel(1);
    handle
        .cmd_tx
        .send(X11Command::Apply(hotkey, reply_tx))
        .map_err(|_| HotkeyError::Backend("X11 hotkey thread disconnected".to_string()))?;
    write_wakeup_byte(handle.pipe_write_fd.as_raw_fd());
    reply_rx
        .recv_timeout(X11_COMMAND_TIMEOUT)
        .map_err(|err| HotkeyError::Backend(format!("X11 hotkey command timed out: {err}")))?
}

fn create_wakeup_pipe() -> Result<(OwnedFd, OwnedFd), HotkeyError> {
    let mut fds = [-1i32; 2];
    // SAFETY: `fds` is a valid mutable 2-element `c_int` array.
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if rc != 0 {
        return Err(HotkeyError::Backend(format!(
            "Failed to create X11 wakeup pipe: {}",
            io::Error::last_os_error()
        )));
    }
    // SAFETY: `pipe2` succeeded and produced two valid owned file descriptors.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // SAFETY: `fds[1]` is the write end of the newly created pipe.
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    Ok((read_fd, write_fd))
}

fn write_wakeup_byte(fd: RawFd) {
    let byte = [1u8; 1];
    // SAFETY: `fd` is a valid non-blocking pipe write descriptor held for the thread's lifetime.
    let _ = unsafe { libc::write(fd, byte.as_ptr().cast(), 1) };
}

fn drain_pipe(fd: RawFd) {
    let mut buf = [0u8; 64];
    loop {
        // SAFETY: `fd` is a valid non-blocking pipe read descriptor and `buf` is valid writable storage.
        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

fn spawn_x11_thread(tray: crate::tray::TrayHandle) -> Result<X11ThreadHandle, HotkeyError> {
    let (pipe_read_fd, pipe_write_fd) = create_wakeup_pipe()?;
    let (cmd_tx, cmd_rx) = mpsc::channel::<X11Command>();
    let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), HotkeyError>>(1);

    let join = std::thread::Builder::new()
        .name("argus-global-hotkey-x11".to_owned())
        .spawn(move || {
            run_x11_hotkey_loop(tray, pipe_read_fd, cmd_rx, init_tx);
        })
        .map_err(|err| HotkeyError::Backend(format!("Failed to spawn X11 hotkey thread: {err}")))?;

    match init_rx.recv_timeout(X11_COMMAND_TIMEOUT) {
        Ok(Ok(())) => Ok(X11ThreadHandle {
            cmd_tx,
            pipe_write_fd,
            join_handle: Some(join),
        }),
        Ok(Err(err)) => {
            let _ = join.join();
            Err(err)
        }
        Err(err) => {
            let _ = cmd_tx.send(X11Command::Shutdown);
            write_wakeup_byte(pipe_write_fd.as_raw_fd());
            drop(cmd_tx);
            drop(pipe_write_fd);
            drop(join);
            Err(HotkeyError::Backend(format!(
                "Timed out initializing X11 hotkey thread: {err}"
            )))
        }
    }
}

struct X11GrabState {
    conn: RustConnection,
    root: Window,
    net_active_window_atom: Option<Atom>,
    net_wm_pid_atom: Option<Atom>,
    numlock_mask: u16,
    active_hotkey: Option<GlobalHotkey>,
    grabbed: Vec<(Keycode, u16)>,
    grabbed_keycodes: Vec<Keycode>,
    suspended: bool,
}

impl X11GrabState {
    fn new(conn: RustConnection, root: Window) -> Self {
        let net_active_window_atom = conn
            .intern_atom(false, b"_NET_ACTIVE_WINDOW")
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.atom);
        let net_wm_pid_atom = conn
            .intern_atom(false, b"_NET_WM_PID")
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.atom);
        let numlock_mask = detect_numlock_mask(&conn);

        Self {
            conn,
            root,
            net_active_window_atom,
            net_wm_pid_atom,
            numlock_mask,
            active_hotkey: None,
            grabbed: Vec::new(),
            grabbed_keycodes: Vec::new(),
            suspended: false,
        }
    }

    fn ungrab_all(&mut self) {
        for (keycode, mask) in self.grabbed.drain(..) {
            let _ = self
                .conn
                .ungrab_key(keycode, self.root, ModMask::from(mask));
        }
        self.grabbed_keycodes.clear();
        let _ = self.conn.flush();
    }

    fn grab_hotkey(&mut self, hk: &GlobalHotkey) -> Result<(), HotkeyError> {
        self.ungrab_all();
        let keycodes = resolve_keycodes(&self.conn, hk.to_x11_keysym())?;
        if keycodes.is_empty() {
            return Err(HotkeyError::Backend(format!(
                "No X11 keycode found for shortcut '{}'",
                hk.to_canonical_string()
            )));
        }

        let base = hk.to_x11_modmask();
        let lock_mask = u16::from(ModMask::LOCK);
        let masks = [
            base,
            base | lock_mask,
            base | self.numlock_mask,
            base | lock_mask | self.numlock_mask,
        ];

        for &keycode in &keycodes {
            for mask in masks {
                if self.grabbed.contains(&(keycode, mask)) {
                    continue;
                }
                let cookie = self
                    .conn
                    .grab_key(
                        false,
                        self.root,
                        ModMask::from(mask),
                        keycode,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .map_err(|err| HotkeyError::Backend(format!("X11 grab_key failed: {err}")))?;

                if let Err(err) = cookie.check() {
                    self.ungrab_all();
                    return Err(map_x11_grab_error(err, hk));
                }
                self.grabbed.push((keycode, mask));
            }
        }

        self.grabbed_keycodes = keycodes;
        let _ = self.conn.flush();
        Ok(())
    }

    fn apply(&mut self, hotkey: Option<GlobalHotkey>) -> Result<(), HotkeyError> {
        self.ungrab_all();
        let Some(hk) = hotkey else {
            self.active_hotkey = None;
            return Ok(());
        };

        if self.suspended {
            self.active_hotkey = Some(hk);
            return Ok(());
        }

        match self.grab_hotkey(&hk) {
            Ok(()) => {
                self.active_hotkey = Some(hk);
                Ok(())
            }
            Err(err) => {
                self.active_hotkey = None;
                Err(err)
            }
        }
    }

    fn set_suspended(&mut self, suspended: bool) {
        if self.suspended == suspended {
            return;
        }
        self.suspended = suspended;
        if suspended {
            self.ungrab_all();
        } else if let Some(hk) = self.active_hotkey.clone() {
            let _ = self.grab_hotkey(&hk);
        }
    }

    fn handle_mapping_notify(&mut self) {
        self.numlock_mask = detect_numlock_mask(&self.conn);
        if !self.suspended
            && let Some(hk) = self.active_hotkey.clone()
        {
            let _ = self.grab_hotkey(&hk);
        }
    }

    fn query_active_window_pid(&self) -> Option<u32> {
        let active_atom = self.net_active_window_atom?;
        let pid_atom = self.net_wm_pid_atom?;
        let active_reply = self
            .conn
            .get_property(false, self.root, active_atom, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let active_win = active_reply.value32()?.next().filter(|&w| w != 0)?;
        let pid_reply = self
            .conn
            .get_property(false, active_win, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        pid_reply.value32()?.next()
    }

    fn matches_key_press(&self, keycode: Keycode, state: u16) -> bool {
        if self.suspended {
            return false;
        }
        let Some(ref hk) = self.active_hotkey else {
            return false;
        };
        if !self.grabbed_keycodes.contains(&keycode) {
            return false;
        }
        (state & X11_RELEVANT_MOD_MASK) == hk.to_x11_modmask()
    }
}

fn map_x11_grab_error(err: ReplyError, hk: &GlobalHotkey) -> HotkeyError {
    match err {
        ReplyError::X11Error(x11_err) if x11_err.error_kind == ErrorKind::Access => {
            HotkeyError::Conflict(hk.to_canonical_string())
        }
        ReplyError::X11Error(x11_err) => {
            HotkeyError::Backend(format!("X11 grab_key rejected: {:?}", x11_err.error_kind))
        }
        ReplyError::ConnectionError(conn_err) => {
            HotkeyError::Backend(format!("X11 connection error: {conn_err}"))
        }
    }
}

fn resolve_keycodes(
    conn: &RustConnection,
    target_keysym: u32,
) -> Result<Vec<Keycode>, HotkeyError> {
    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let max_kc = setup.max_keycode;
    let count = max_kc.saturating_sub(min_kc).saturating_add(1);

    let mapping = conn
        .get_keyboard_mapping(min_kc, count)
        .map_err(|err| HotkeyError::Backend(format!("X11 get_keyboard_mapping failed: {err}")))?
        .reply()
        .map_err(|err| {
            HotkeyError::Backend(format!("X11 get_keyboard_mapping reply failed: {err}"))
        })?;

    let stride = usize::from(mapping.keysyms_per_keycode);
    if stride == 0 {
        return Ok(Vec::new());
    }

    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    for offset in 0..usize::from(count) {
        let start = offset * stride;
        let end = (start + stride).min(mapping.keysyms.len());
        if start >= end {
            break;
        }
        let syms = &mapping.keysyms[start..end];
        let kc = min_kc.saturating_add(offset as u8);
        if syms.first() == Some(&target_keysym) {
            primary.push(kc);
        } else if syms.iter().take(2).any(|&s| s == target_keysym) {
            secondary.push(kc);
        }
    }

    if !primary.is_empty() {
        Ok(primary)
    } else {
        Ok(secondary)
    }
}

fn detect_numlock_mask(conn: &RustConnection) -> u16 {
    let fallback = u16::from(ModMask::M2);
    let Ok(numlock_kcs) = resolve_keycodes(conn, XK_NUM_LOCK) else {
        return fallback;
    };
    if numlock_kcs.is_empty() {
        return fallback;
    }

    let Ok(cookie) = conn.get_modifier_mapping() else {
        return fallback;
    };
    let Ok(reply) = cookie.reply() else {
        return fallback;
    };
    let per_mod = usize::from(reply.keycodes_per_modifier());
    if per_mod == 0 {
        return fallback;
    }

    for mod_idx in 0..8usize {
        let start = mod_idx * per_mod;
        let end = (start + per_mod).min(reply.keycodes.len());
        if start >= end {
            continue;
        }
        if reply.keycodes[start..end]
            .iter()
            .any(|kc| *kc != 0 && numlock_kcs.contains(kc))
        {
            return 1u16 << mod_idx;
        }
    }

    fallback
}

fn run_x11_hotkey_loop(
    tray: crate::tray::TrayHandle,
    pipe_read_fd: OwnedFd,
    cmd_rx: mpsc::Receiver<X11Command>,
    init_tx: mpsc::SyncSender<Result<(), HotkeyError>>,
) {
    let (conn, screen_num) = match RustConnection::connect(None) {
        Ok(pair) => pair,
        Err(err) => {
            let _ = init_tx.try_send(Err(HotkeyError::Backend(format!(
                "Failed to connect to X11 display: {err}"
            ))));
            return;
        }
    };
    let Some(root) = conn.setup().roots.get(screen_num).map(|s| s.root) else {
        let _ = init_tx.try_send(Err(HotkeyError::Backend(
            "X11 screen index out of range".to_string(),
        )));
        return;
    };

    let x11_fd = conn.stream().as_raw_fd();
    let pipe_fd = pipe_read_fd.as_raw_fd();
    let mut state = X11GrabState::new(conn, root);
    let _ = init_tx.try_send(Ok(()));

    let mut running = true;
    while running {
        loop {
            match cmd_rx.try_recv() {
                Ok(cmd) => match cmd {
                    X11Command::Apply(hotkey, reply_tx) => {
                        let res = state.apply(hotkey);
                        let _ = reply_tx.send(res);
                    }
                    X11Command::SetSuspended(suspended) => {
                        state.set_suspended(suspended);
                    }
                    X11Command::Shutdown => {
                        running = false;
                        break;
                    }
                },
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    running = false;
                    break;
                }
            }
        }
        if !running {
            break;
        }

        // Drain any already-queued or immediately readable X11 events before waiting in poll().
        loop {
            match state.conn.poll_for_event() {
                Ok(Some(ev)) => handle_x11_event(&mut state, &tray, ev),
                Ok(None) => break,
                Err(ConnectionError::IoError(ref e))
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.kind() == io::ErrorKind::Interrupted =>
                {
                    break;
                }
                Err(_) => {
                    running = false;
                    break;
                }
            }
        }
        if !running {
            break;
        }

        let mut fds = [
            libc::pollfd {
                fd: x11_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: pipe_fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];

        // SAFETY: `fds` points to 2 valid `pollfd` structs with open descriptors `x11_fd` and `pipe_fd`.
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }

        if (fds[1].revents & libc::POLLIN) != 0 {
            drain_pipe(pipe_fd);
        }
        if (fds[1].revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
            break;
        }

        if (fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            break;
        }

        if (fds[0].revents & libc::POLLIN) != 0 {
            loop {
                match state.conn.poll_for_event() {
                    Ok(Some(ev)) => handle_x11_event(&mut state, &tray, ev),
                    Ok(None) => break,
                    Err(ConnectionError::IoError(ref e))
                        if e.kind() == io::ErrorKind::WouldBlock
                            || e.kind() == io::ErrorKind::Interrupted =>
                    {
                        break;
                    }
                    Err(_) => {
                        running = false;
                        break;
                    }
                }
            }
        }
    }

    state.ungrab_all();
}

fn handle_x11_event(state: &mut X11GrabState, tray: &crate::tray::TrayHandle, event: Event) {
    match event {
        Event::KeyPress(ev) => {
            if state.matches_key_press(ev.detail, u16::from(ev.state)) {
                let was_active = state
                    .query_active_window_pid()
                    .map(|pid| pid == std::process::id());
                tray.toggle_main(was_active);
            }
        }
        Event::MappingNotify(ev) => {
            if matches!(ev.request, Mapping::KEYBOARD | Mapping::MODIFIER) {
                state.handle_mapping_notify();
            }
        }
        _ => {}
    }
}

fn apply_wayland_hotkey(
    hotkey: Option<GlobalHotkey>,
    saved_xfce: &mut Option<String>,
) -> Result<(), HotkeyError> {
    match DesktopEnv::detect() {
        DesktopEnv::Gnome => apply_gnome_toggle_hotkey(hotkey),
        DesktopEnv::Cinnamon => apply_cinnamon_toggle_hotkey(hotkey),
        DesktopEnv::Kde => apply_kde_toggle_hotkey(hotkey),
        DesktopEnv::Xfce => apply_xfce_toggle_hotkey(hotkey, saved_xfce),
        DesktopEnv::Unsupported(name) => match hotkey {
            Some(_) => {
                let desktop = if name.is_empty() {
                    "Wayland".to_string()
                } else {
                    name
                };
                Err(HotkeyError::UnsupportedWayland {
                    desktop,
                    command: toggle_command_display(),
                })
            }
            None => Ok(()),
        },
    }
}

fn apply_gnome_toggle_hotkey(hotkey: Option<GlobalHotkey>) -> Result<(), HotkeyError> {
    let gsettings = match taskmgr_shortcut::ensure_gsettings_schema(GNOME_MEDIA_KEYS_SCHEMA) {
        Ok(bin) => bin,
        Err(detail) => {
            return if hotkey.is_none() {
                Ok(())
            } else {
                Err(HotkeyError::Backend(detail))
            };
        }
    };

    match hotkey {
        Some(hk) => {
            let exe = taskmgr_shortcut::resolve_argus_executable().map_err(HotkeyError::Backend)?;
            let cmd = toggle_command_for_exe(&exe)?;
            let name_gv = taskmgr_shortcut::format_gvariant_str("Argus Toggle");
            let cmd_gv = taskmgr_shortcut::format_gvariant_str(&cmd);
            let binding_gv = taskmgr_shortcut::format_gvariant_str(&hk.to_gtk_accel());

            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["set", GNOME_TOGGLE_RELOCATABLE_SCHEMA, "name", &name_gv],
            )
            .map_err(HotkeyError::Backend)?;
            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["set", GNOME_TOGGLE_RELOCATABLE_SCHEMA, "command", &cmd_gv],
            )
            .map_err(HotkeyError::Backend)?;
            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &[
                    "set",
                    GNOME_TOGGLE_RELOCATABLE_SCHEMA,
                    "binding",
                    &binding_gv,
                ],
            )
            .map_err(HotkeyError::Backend)?;

            let list_raw = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["get", GNOME_MEDIA_KEYS_SCHEMA, GNOME_CUSTOM_KEYBINDINGS_KEY],
            )
            .map_err(HotkeyError::Backend)?;
            let mut slots = taskmgr_shortcut::parse_gvariant_str_array(&list_raw)
                .map_err(HotkeyError::Backend)?;
            if taskmgr_shortcut::add_slot_if_absent(&mut slots, GNOME_TOGGLE_SLOT_PATH) {
                let updated = taskmgr_shortcut::format_gvariant_str_array(&slots);
                taskmgr_shortcut::run_gsettings(
                    &gsettings,
                    &[
                        "set",
                        GNOME_MEDIA_KEYS_SCHEMA,
                        GNOME_CUSTOM_KEYBINDINGS_KEY,
                        &updated,
                    ],
                )
                .map_err(HotkeyError::Backend)?;
            }
            Ok(())
        }
        None => {
            let list_raw = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["get", GNOME_MEDIA_KEYS_SCHEMA, GNOME_CUSTOM_KEYBINDINGS_KEY],
            )
            .map_err(HotkeyError::Backend)?;
            let mut slots = taskmgr_shortcut::parse_gvariant_str_array(&list_raw)
                .map_err(HotkeyError::Backend)?;
            if taskmgr_shortcut::remove_slot(&mut slots, GNOME_TOGGLE_SLOT_PATH) {
                let updated = taskmgr_shortcut::format_gvariant_str_array(&slots);
                taskmgr_shortcut::run_gsettings(
                    &gsettings,
                    &[
                        "set",
                        GNOME_MEDIA_KEYS_SCHEMA,
                        GNOME_CUSTOM_KEYBINDINGS_KEY,
                        &updated,
                    ],
                )
                .map_err(HotkeyError::Backend)?;
            }
            let _ = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["reset-recursively", GNOME_TOGGLE_RELOCATABLE_SCHEMA],
            );
            Ok(())
        }
    }
}

fn apply_cinnamon_toggle_hotkey(hotkey: Option<GlobalHotkey>) -> Result<(), HotkeyError> {
    let gsettings = match taskmgr_shortcut::ensure_gsettings_schema(CINNAMON_KEYBINDINGS_SCHEMA) {
        Ok(bin) => bin,
        Err(detail) => {
            return if hotkey.is_none() {
                Ok(())
            } else {
                Err(HotkeyError::Backend(detail))
            };
        }
    };

    match hotkey {
        Some(hk) => {
            let exe = taskmgr_shortcut::resolve_argus_executable().map_err(HotkeyError::Backend)?;
            let cmd = toggle_command_for_exe(&exe)?;
            let name_gv = taskmgr_shortcut::format_gvariant_str("Argus Toggle");
            let cmd_gv = taskmgr_shortcut::format_gvariant_str(&cmd);
            let binding_gv = taskmgr_shortcut::format_gvariant_str_array(&[hk.to_gtk_accel()]);

            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["set", CINNAMON_TOGGLE_RELOCATABLE_SCHEMA, "name", &name_gv],
            )
            .map_err(HotkeyError::Backend)?;
            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &[
                    "set",
                    CINNAMON_TOGGLE_RELOCATABLE_SCHEMA,
                    "command",
                    &cmd_gv,
                ],
            )
            .map_err(HotkeyError::Backend)?;
            taskmgr_shortcut::run_gsettings(
                &gsettings,
                &[
                    "set",
                    CINNAMON_TOGGLE_RELOCATABLE_SCHEMA,
                    "binding",
                    &binding_gv,
                ],
            )
            .map_err(HotkeyError::Backend)?;

            let list_raw = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["get", CINNAMON_KEYBINDINGS_SCHEMA, CINNAMON_CUSTOM_LIST_KEY],
            )
            .map_err(HotkeyError::Backend)?;
            let mut slots = taskmgr_shortcut::parse_gvariant_str_array(&list_raw)
                .map_err(HotkeyError::Backend)?;
            if taskmgr_shortcut::add_slot_if_absent(&mut slots, CINNAMON_TOGGLE_SLOT_ID) {
                let updated = taskmgr_shortcut::format_gvariant_str_array(&slots);
                taskmgr_shortcut::run_gsettings(
                    &gsettings,
                    &[
                        "set",
                        CINNAMON_KEYBINDINGS_SCHEMA,
                        CINNAMON_CUSTOM_LIST_KEY,
                        &updated,
                    ],
                )
                .map_err(HotkeyError::Backend)?;
            }
            Ok(())
        }
        None => {
            let list_raw = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["get", CINNAMON_KEYBINDINGS_SCHEMA, CINNAMON_CUSTOM_LIST_KEY],
            )
            .map_err(HotkeyError::Backend)?;
            let mut slots = taskmgr_shortcut::parse_gvariant_str_array(&list_raw)
                .map_err(HotkeyError::Backend)?;
            if taskmgr_shortcut::remove_slot(&mut slots, CINNAMON_TOGGLE_SLOT_ID) {
                let updated = taskmgr_shortcut::format_gvariant_str_array(&slots);
                taskmgr_shortcut::run_gsettings(
                    &gsettings,
                    &[
                        "set",
                        CINNAMON_KEYBINDINGS_SCHEMA,
                        CINNAMON_CUSTOM_LIST_KEY,
                        &updated,
                    ],
                )
                .map_err(HotkeyError::Backend)?;
            }
            let _ = taskmgr_shortcut::run_gsettings(
                &gsettings,
                &["reset-recursively", CINNAMON_TOGGLE_RELOCATABLE_SCHEMA],
            );
            Ok(())
        }
    }
}

fn render_kde_toggle_desktop_entry(exe: &Path) -> Result<String, HotkeyError> {
    let exec =
        taskmgr_shortcut::format_desktop_exec_for_shortcut(exe).map_err(HotkeyError::Backend)?;
    Ok(format!(
        "[Desktop Entry]\n\
         {MANAGED_DESKTOP_MARKER}\n\
         Type=Application\n\
         Name=Argus Toggle\n\
         Exec={exec} --toggle\n\
         Icon=dev.argus.taskmanager\n\
         Terminal=false\n\
         NoDisplay=true\n"
    ))
}

fn ensure_kde_toggle_desktop_entry(exe: &Path, apps_dir: &Path) -> Result<bool, HotkeyError> {
    let user_file = apps_dir.join(KDE_TOGGLE_DESKTOP_ID);
    let newly_created = match taskmgr_shortcut::read_regular_nofollow_text(&user_file) {
        Ok(None) => true,
        Ok(Some(existing)) if taskmgr_shortcut::has_managed_marker(&existing) => false,
        Ok(Some(_)) => return Ok(false),
        Err(err) if err.raw_os_error() == Some(libc::ELOOP) => {
            return Err(HotkeyError::Backend(format!(
                "Refusing to overwrite symlink desktop entry '{}'",
                user_file.display()
            )));
        }
        Err(err) => {
            return Err(HotkeyError::Backend(format!(
                "Failed to inspect desktop entry '{}': {err}",
                user_file.display()
            )));
        }
    };

    let content = render_kde_toggle_desktop_entry(exe)?;
    taskmgr_shortcut::atomic_write_file(
        &user_file,
        "argus-toggle-desktop",
        0o644,
        content.as_bytes(),
    )
    .map_err(|err| {
        HotkeyError::Backend(format!(
            "Failed to write desktop entry '{}': {err}",
            user_file.display()
        ))
    })?;
    Ok(newly_created)
}

fn apply_kde_toggle_hotkey(hotkey: Option<GlobalHotkey>) -> Result<(), HotkeyError> {
    match hotkey {
        Some(hk) => {
            let qt_code = hk.to_kde_qt_code().ok_or_else(|| {
                HotkeyError::Backend(format!(
                    "Unsupported key in KDE shortcut '{}'",
                    hk.to_canonical_string()
                ))
            })?;
            let exe = taskmgr_shortcut::resolve_argus_executable().map_err(HotkeyError::Backend)?;
            let apps_dir = taskmgr_shortcut::user_data_applications_dir().ok_or_else(|| {
                HotkeyError::Backend("Unable to determine user applications directory".to_string())
            })?;
            let desktop_path = apps_dir.join(KDE_TOGGLE_DESKTOP_ID);
            let created_desktop = ensure_kde_toggle_desktop_entry(&exe, &apps_dir)?;
            let shortcut_display = hk.to_canonical_string();

            let dbus_result = zbus::block_on(async move {
                let conn = taskmgr_shortcut::connect_session_bus()
                    .await
                    .map_err(HotkeyError::Backend)?;

                conn.call_method(
                    Some(KDE_SERVICE),
                    KDE_OBJECT_PATH,
                    Some(KDE_INTERFACE),
                    "doRegister",
                    &(&KDE_TOGGLE_ACTION_ID[..],),
                )
                .await
                .map_err(|err| {
                    HotkeyError::Backend(format!("KDE KGlobalAccel doRegister failed: {err}"))
                })?;

                let assign_result = async {
                    let assigned_reply = conn
                        .call_method(
                            Some(KDE_SERVICE),
                            KDE_OBJECT_PATH,
                            Some(KDE_INTERFACE),
                            "setShortcut",
                            &(
                                &KDE_TOGGLE_ACTION_ID[..],
                                &[qt_code][..],
                                KGLOBALACCEL_NO_AUTOLOADING,
                            ),
                        )
                        .await
                        .map_err(|err| {
                            HotkeyError::Backend(format!(
                                "KDE KGlobalAccel setShortcut failed: {err}"
                            ))
                        })?;
                    let assigned = assigned_reply
                        .body()
                        .deserialize::<Vec<i32>>()
                        .unwrap_or_default();
                    if assigned.contains(&qt_code) {
                        return Ok(());
                    }

                    let _ = conn
                        .call_method(
                            Some(KDE_SERVICE),
                            KDE_OBJECT_PATH,
                            Some(KDE_INTERFACE),
                            "setForeignShortcut",
                            &(&KDE_TOGGLE_ACTION_ID[..], &[qt_code][..]),
                        )
                        .await;

                    let reply = conn
                        .call_method(
                            Some(KDE_SERVICE),
                            KDE_OBJECT_PATH,
                            Some(KDE_INTERFACE),
                            "shortcut",
                            &(&KDE_TOGGLE_ACTION_ID[..],),
                        )
                        .await
                        .map_err(|err| {
                            HotkeyError::Backend(format!(
                                "Failed to verify KDE shortcut assignment: {err}"
                            ))
                        })?;
                    let verified = reply.body().deserialize::<Vec<i32>>().unwrap_or_default();
                    if verified.contains(&qt_code) {
                        Ok(())
                    } else {
                        Err(HotkeyError::Conflict(shortcut_display))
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
                            &(KDE_TOGGLE_DESKTOP_ID, "_launch"),
                        )
                        .await;
                }

                assign_result
            });

            if dbus_result.is_err() && created_desktop {
                let _ = taskmgr_shortcut::remove_managed_desktop_entry(&desktop_path);
            }

            dbus_result
        }
        None => {
            let dbus_res = zbus::block_on(async move {
                let conn = taskmgr_shortcut::connect_session_bus()
                    .await
                    .map_err(HotkeyError::Backend)?;

                let empty_keys: &[i32] = &[];
                if let Err(err) = conn
                    .call_method(
                        Some(KDE_SERVICE),
                        KDE_OBJECT_PATH,
                        Some(KDE_INTERFACE),
                        "setShortcut",
                        &(
                            &KDE_TOGGLE_ACTION_ID[..],
                            empty_keys,
                            KGLOBALACCEL_NO_AUTOLOADING,
                        ),
                    )
                    .await
                    && !taskmgr_shortcut::is_kglobalaccel_unavailable(&err)
                {
                    return Err(HotkeyError::Backend(format!(
                        "KDE KGlobalAccel setShortcut clear failed: {err}"
                    )));
                }

                if let Err(err) = conn
                    .call_method(
                        Some(KDE_SERVICE),
                        KDE_OBJECT_PATH,
                        Some(KDE_INTERFACE),
                        "unregister",
                        &(KDE_TOGGLE_DESKTOP_ID, "_launch"),
                    )
                    .await
                    && !taskmgr_shortcut::is_kglobalaccel_unavailable(&err)
                {
                    return Err(HotkeyError::Backend(format!(
                        "KDE KGlobalAccel unregister failed: {err}"
                    )));
                }

                Ok(())
            });

            if let Some(apps_dir) = taskmgr_shortcut::user_data_applications_dir() {
                taskmgr_shortcut::remove_managed_desktop_entry(
                    &apps_dir.join(KDE_TOGGLE_DESKTOP_ID),
                )
                .map_err(HotkeyError::Backend)?;
            }

            dbus_res
        }
    }
}

fn encode_saved_xfce_toggle(property: &str, prev_cmd: Option<&str>) -> String {
    match prev_cmd.map(str::trim).filter(|s| !s.is_empty()) {
        Some(prev) => format!("{property}\n{prev}"),
        None => property.to_string(),
    }
}

fn decode_saved_xfce_toggle(raw: &str) -> (&str, Option<&str>) {
    match raw.split_once('\n') {
        Some((prop, prev)) => {
            let trimmed = prev.trim();
            (prop.trim(), (!trimmed.is_empty()).then_some(trimmed))
        }
        None => (raw.trim(), None),
    }
}

fn restore_previous_xfce_toggle(
    xfconf: &Path,
    current_exe: Option<&Path>,
    saved_xfce: &mut Option<String>,
) -> Result<(), HotkeyError> {
    let Some(stored) = saved_xfce.clone() else {
        return Ok(());
    };
    let (old_prop, old_prev) = decode_saved_xfce_toggle(&stored);
    if !old_prop.is_empty() {
        let current_val = taskmgr_shortcut::query_xfce_property_at(xfconf, old_prop)
            .map_err(HotkeyError::Backend)?;
        let owned_by_argus = current_val
            .as_deref()
            .is_some_and(|v| is_argus_toggle_command(v, current_exe));

        if owned_by_argus || current_val.is_none() {
            if let Some(prev) = old_prev.filter(|p| !is_argus_toggle_command(p, current_exe)) {
                taskmgr_shortcut::set_xfce_property_string_at(
                    xfconf,
                    old_prop,
                    prev,
                    current_val.is_some(),
                )
                .map_err(HotkeyError::Backend)?;
            } else if current_val.is_some() {
                taskmgr_shortcut::run_xfconf_write(
                    xfconf,
                    &["-c", XFCE_CHANNEL, "-p", old_prop, "-r"],
                )
                .map_err(HotkeyError::Backend)?;
            }
        }
    }
    *saved_xfce = None;
    Ok(())
}

fn apply_xfce_toggle_hotkey(
    hotkey: Option<GlobalHotkey>,
    saved_xfce: &mut Option<String>,
) -> Result<(), HotkeyError> {
    let Some(xfconf) = taskmgr_shortcut::find_tool("xfconf-query") else {
        return if hotkey.is_none() {
            *saved_xfce = None;
            Ok(())
        } else {
            Err(HotkeyError::Backend(
                "xfconf-query command not found in PATH or standard directories".to_string(),
            ))
        };
    };

    let current_exe = taskmgr_shortcut::resolve_argus_executable().ok();
    restore_previous_xfce_toggle(&xfconf, current_exe.as_deref(), saved_xfce)?;

    let Some(hk) = hotkey else {
        return Ok(());
    };

    let exe = taskmgr_shortcut::resolve_argus_executable().map_err(HotkeyError::Backend)?;
    let cmd = toggle_command_for_exe(&exe)?;
    let property = format!("/commands/custom/{}", hk.to_gtk_accel());

    let existing = taskmgr_shortcut::query_xfce_property_at(&xfconf, &property)
        .map_err(HotkeyError::Backend)?;
    let prev_to_save = existing
        .as_deref()
        .map(str::trim)
        .filter(|prev| !prev.is_empty() && !is_argus_toggle_command(prev, Some(&exe)));

    taskmgr_shortcut::set_xfce_property_string_at(&xfconf, &property, &cmd, existing.is_some())
        .map_err(HotkeyError::Backend)?;
    *saved_xfce = Some(encode_saved_xfce_toggle(&property, prev_to_save));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_keys() -> Vec<HotkeyKey> {
        let mut keys = vec![
            HotkeyKey::Escape,
            HotkeyKey::Space,
            HotkeyKey::Tab,
            HotkeyKey::Enter,
            HotkeyKey::Insert,
            HotkeyKey::Delete,
            HotkeyKey::Home,
            HotkeyKey::End,
            HotkeyKey::PageUp,
            HotkeyKey::PageDown,
            HotkeyKey::Up,
            HotkeyKey::Down,
            HotkeyKey::Left,
            HotkeyKey::Right,
            HotkeyKey::Minus,
            HotkeyKey::Equal,
            HotkeyKey::BracketLeft,
            HotkeyKey::BracketRight,
            HotkeyKey::Backslash,
            HotkeyKey::Semicolon,
            HotkeyKey::Quote,
            HotkeyKey::Backquote,
            HotkeyKey::Comma,
            HotkeyKey::Period,
            HotkeyKey::Slash,
        ];
        for c in 'A'..='Z' {
            keys.push(HotkeyKey::Letter(c));
        }
        for c in '0'..='9' {
            keys.push(HotkeyKey::Digit(c));
        }
        for n in 1..=12 {
            keys.push(HotkeyKey::Function(n));
        }
        keys
    }

    #[test]
    fn default_toggle_and_validation_rules() {
        let def = GlobalHotkey::default_toggle();
        assert!(def.ctrl && def.alt && !def.shift && !def.super_key);
        assert_eq!(def.key, HotkeyKey::Escape);
        assert!(def.is_valid());
        assert_eq!(def.to_canonical_string(), "Ctrl+Alt+Esc");
        assert_eq!(def.display_tokens(), vec!["Ctrl", "Alt", "Esc"]);

        // Bare or Shift-only non-function keys are invalid.
        let bare_a = GlobalHotkey {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
            key: HotkeyKey::Letter('A'),
        };
        assert!(!bare_a.is_valid());

        let shift_a = GlobalHotkey {
            ctrl: false,
            alt: false,
            shift: true,
            super_key: false,
            key: HotkeyKey::Letter('A'),
        };
        assert!(!shift_a.is_valid());

        // Function keys are valid even without Ctrl/Alt/Super.
        let f12 = GlobalHotkey {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
            key: HotkeyKey::Function(12),
        };
        assert!(f12.is_valid());

        let super_space = GlobalHotkey {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: true,
            key: HotkeyKey::Space,
        };
        assert!(super_space.is_valid());
    }

    #[test]
    fn canonical_round_trip_for_every_key_variant() {
        for key in all_keys() {
            let hk = GlobalHotkey {
                ctrl: true,
                alt: false,
                shift: true,
                super_key: false,
                key,
            };
            let canonical = hk.to_canonical_string();
            assert_eq!(
                GlobalHotkey::parse(&canonical).as_ref(),
                Some(&hk),
                "round-trip failed for {key:?} -> {canonical}"
            );
        }

        let arrows = [
            (HotkeyKey::Up, "Ctrl+↑", "Ctrl+Up", "↑"),
            (HotkeyKey::Down, "Ctrl+↓", "Ctrl+Down", "↓"),
            (HotkeyKey::Left, "Ctrl+←", "Ctrl+Left", "←"),
            (HotkeyKey::Right, "Ctrl+→", "Ctrl+Right", "→"),
        ];
        for (key, arrow_str, canonical_str, symbol) in arrows {
            let hk = GlobalHotkey {
                ctrl: true,
                alt: false,
                shift: false,
                super_key: false,
                key,
            };
            assert_eq!(hk.to_canonical_string(), canonical_str);
            assert_eq!(hk.display_tokens(), vec!["Ctrl", symbol]);
            assert_eq!(GlobalHotkey::parse(arrow_str).as_ref(), Some(&hk));
            assert_eq!(GlobalHotkey::parse(canonical_str).as_ref(), Some(&hk));
        }
    }

    #[test]
    fn parse_supports_aliases_and_rejects_invalid_inputs() {
        assert_eq!(
            GlobalHotkey::parse("control+alt+escape"),
            Some(GlobalHotkey::default_toggle())
        );
        assert_eq!(
            GlobalHotkey::parse("Primary + Meta + Return"),
            Some(GlobalHotkey {
                ctrl: true,
                alt: false,
                shift: false,
                super_key: true,
                key: HotkeyKey::Enter,
            })
        );
        assert_eq!(
            GlobalHotkey::parse("win+shift+pgup"),
            Some(GlobalHotkey {
                ctrl: false,
                alt: false,
                shift: true,
                super_key: true,
                key: HotkeyKey::PageUp,
            })
        );
        assert_eq!(
            GlobalHotkey::parse("f9"),
            Some(GlobalHotkey {
                ctrl: false,
                alt: false,
                shift: false,
                super_key: false,
                key: HotkeyKey::Function(9),
            })
        );

        assert_eq!(GlobalHotkey::parse(""), None);
        assert_eq!(GlobalHotkey::parse("   "), None);
        assert_eq!(GlobalHotkey::parse("Ctrl"), None);
        assert_eq!(GlobalHotkey::parse("Shift+A"), None);
        assert_eq!(GlobalHotkey::parse("A"), None);
        assert_eq!(GlobalHotkey::parse("Ctrl+"), None);
        assert_eq!(GlobalHotkey::parse("Ctrl+A+B"), None);
        assert_eq!(GlobalHotkey::parse("Ctrl+F13"), None);
    }

    #[test]
    fn from_gpui_keystroke_normalizes_shifted_symbols_and_ignores_modifiers() {
        let mut ctrl_shift = gpui::Modifiers::none();
        ctrl_shift.control = true;
        ctrl_shift.shift = true;

        let shifted_bang = gpui::Keystroke {
            modifiers: gpui::Modifiers::none(),
            key: "!".to_string(),
            key_char: None,
        };
        assert_eq!(
            GlobalHotkey::from_gpui_keystroke(&shifted_bang, ctrl_shift),
            Some(GlobalHotkey {
                ctrl: true,
                alt: false,
                shift: true,
                super_key: false,
                key: HotkeyKey::Digit('1'),
            })
        );

        let shifted_question = gpui::Keystroke {
            modifiers: gpui::Modifiers::none(),
            key: "?".to_string(),
            key_char: None,
        };
        assert_eq!(
            GlobalHotkey::from_gpui_keystroke(&shifted_question, ctrl_shift),
            Some(GlobalHotkey {
                ctrl: true,
                alt: false,
                shift: true,
                super_key: false,
                key: HotkeyKey::Slash,
            })
        );

        for ignored in ["control", "shift", "alt", "super", "meta", "backspace"] {
            let ks = gpui::Keystroke {
                modifiers: ctrl_shift,
                key: ignored.to_string(),
                key_char: None,
            };
            assert_eq!(GlobalHotkey::from_gpui_keystroke(&ks, ctrl_shift), None);
        }

        // Bare keystroke without ctrl/alt/super/function is rejected.
        let bare = gpui::Keystroke {
            modifiers: gpui::Modifiers::none(),
            key: "a".to_string(),
            key_char: Some("a".to_string()),
        };
        assert_eq!(
            GlobalHotkey::from_gpui_keystroke(&bare, gpui::Modifiers::none()),
            None
        );
    }

    #[test]
    fn platform_converters_produce_expected_codes() {
        let def = GlobalHotkey::default_toggle();
        assert_eq!(def.to_gtk_accel(), "<Primary><Alt>Escape");
        assert_eq!(def.to_kde_qt_code(), Some(0x0d00_0000));
        assert_eq!(def.to_x11_keysym(), 0xff1b);
        assert_eq!(def.to_x11_modmask(), (1 << 2) | (1 << 3));

        let ctrl_shift_a = GlobalHotkey {
            ctrl: true,
            alt: false,
            shift: true,
            super_key: false,
            key: HotkeyKey::Letter('A'),
        };
        assert_eq!(ctrl_shift_a.to_gtk_accel(), "<Primary><Shift>a");
        assert_eq!(
            ctrl_shift_a.to_kde_qt_code(),
            Some(0x0400_0000 | 0x0200_0000 | 0x41)
        );
        assert_eq!(ctrl_shift_a.to_x11_keysym(), 0x0061);
        assert_eq!(ctrl_shift_a.to_x11_modmask(), (1 << 2) | (1 << 0));

        let super_f12 = GlobalHotkey {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: true,
            key: HotkeyKey::Function(12),
        };
        assert_eq!(super_f12.to_gtk_accel(), "<Super>F12");
        assert_eq!(super_f12.to_kde_qt_code(), Some(0x1000_0000 | 0x0100_003b));
        assert_eq!(super_f12.to_x11_keysym(), 0xffc9);
        assert_eq!(super_f12.to_x11_modmask(), 1 << 6);

        let alt_space = GlobalHotkey {
            ctrl: false,
            alt: true,
            shift: false,
            super_key: false,
            key: HotkeyKey::Space,
        };
        assert_eq!(alt_space.to_gtk_accel(), "<Alt>space");
        assert_eq!(alt_space.to_kde_qt_code(), Some(0x0800_0000 | 0x20));
        assert_eq!(alt_space.to_x11_keysym(), 0x0020);
        assert_eq!(alt_space.to_x11_modmask(), 1 << 3);

        let ctrl_minus = GlobalHotkey::parse("Ctrl+-").unwrap();
        assert_eq!(ctrl_minus.to_gtk_accel(), "<Primary>minus");
        let ctrl_equal = GlobalHotkey::parse("Ctrl+=").unwrap();
        assert_eq!(ctrl_equal.to_gtk_accel(), "<Primary>equal");
    }

    #[test]
    fn xfce_saved_state_and_toggle_command_helpers() {
        let encoded_only_prop =
            encode_saved_xfce_toggle("/commands/custom/<Primary><Alt>Escape", None);
        assert_eq!(
            decode_saved_xfce_toggle(&encoded_only_prop),
            ("/commands/custom/<Primary><Alt>Escape", None)
        );

        let encoded_with_prev =
            encode_saved_xfce_toggle("/commands/custom/<Primary><Alt>t", Some("xfce4-terminal"));
        assert_eq!(
            decode_saved_xfce_toggle(&encoded_with_prev),
            ("/commands/custom/<Primary><Alt>t", Some("xfce4-terminal"))
        );

        assert!(is_argus_toggle_command(
            "/usr/bin/argus-linux --toggle",
            None
        ));
        assert!(is_argus_toggle_command(
            "\"/opt/My App/argus-linux\" --toggle",
            None
        ));
        assert!(!is_argus_toggle_command("/usr/bin/argus-linux", None));
        assert!(!is_argus_toggle_command("xfce4-terminal --toggle", None));
    }
}
