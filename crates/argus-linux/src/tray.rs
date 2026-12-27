use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{Cursor, ErrorKind, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread::JoinHandle;
use std::time::Duration;

use zbus::export::futures_core::Stream;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Str, Structure, Value};
use zbus::{Connection, MatchRule, MessageStream, interface};

pub const APP_ID: &str = "dev.argus.taskmanager";
pub const SINGLE_INSTANCE_BUS_NAME: &str = "dev.argus.TaskManager";
pub const SINGLE_INSTANCE_OBJECT_PATH: &str = "/dev/argus/TaskManager";
pub const SNI_OBJECT_PATH: &str = "/StatusNotifierItem";
pub const DBUSMENU_OBJECT_PATH: &str = "/MenuBar";

pub const MENU_ID_ROOT: i32 = 0;
pub const MENU_ID_SHOW: i32 = 1;
pub const MENU_ID_SEPARATOR: i32 = 2;
pub const MENU_ID_QUIT: i32 = 3;

const SNI_WATCHER_BUS_NAME: &str = "org.kde.StatusNotifierWatcher";
const SNI_WATCHER_OBJECT_PATH: &str = "/StatusNotifierWatcher";
const LOCK_FILE_NAME: &str = "argus-linux.lock";
const SOCK_FILE_NAME: &str = "argus-linux.sock";
const SOCKET_CONNECT_ATTEMPTS: usize = 15;
const SOCKET_RETRY_DELAY: Duration = Duration::from_millis(30);
const SOCKET_IO_TIMEOUT: Duration = Duration::from_millis(500);
const SOCKET_ACCEPT_READ_TIMEOUT: Duration = Duration::from_millis(300);
const SOCKET_SHUTDOWN_WAIT_TIMEOUT: Duration = Duration::from_millis(300);
const SOCKET_MAX_LINE_BYTES: usize = 64;
const INIT_WAIT_TIMEOUT: Duration = Duration::from_millis(600);
const ACTIVATE_DBUS_TIMEOUT: Duration = Duration::from_millis(1000);
const SERVICE_DBUS_TIMEOUT: Duration = Duration::from_millis(1500);
const SHUTDOWN_WAIT_TIMEOUT: Duration = Duration::from_millis(400);
const MAX_ICON_DIMENSION: u32 = 512;
const MAX_ICON_DECODE_BYTES: usize = 4 * 1024 * 1024;

const TRAY_ICON_PNGS: &[&[u8]] = &[
    include_bytes!("../../../resources/icons/16x16.png"),
    include_bytes!("../../../resources/icons/24x24.png"),
    include_bytes!("../../../resources/icons/32x32.png"),
    include_bytes!("../../../resources/icons/48x48.png"),
    include_bytes!("../../../resources/icons/64x64.png"),
];
const WINDOW_ICON_PNGS: &[&[u8]] = &[
    include_bytes!("../../../resources/icons/64x64.png"),
    include_bytes!("../../../resources/icons/48x48.png"),
    include_bytes!("../../../resources/icons/32x32.png"),
];

/// Icon bitmap entry in KDE StatusNotifierItem ARGB32 network byte order: `(width, height, bytes)`.
pub type IconPixmap = (i32, i32, Vec<u8>);

/// Command line and environment options controlling tray behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchOptions {
    pub hidden: bool,
    pub enable_tray: bool,
    pub toggle: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            hidden: false,
            enable_tray: true,
            toggle: false,
        }
    }
}

impl LaunchOptions {
    /// Parse launch flags from an argument iterator without reading environment variables.
    pub fn parse_args<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut opts = Self::default();
        for arg in args {
            match arg.as_ref() {
                "--hidden" | "--minimized" => opts.hidden = true,
                "--no-tray" => opts.enable_tray = false,
                "--toggle" => opts.toggle = true,
                _ => {}
            }
        }
        opts
    }

    /// Build launch options from `std::env::args()` and `ARGUS_NO_TRAY`.
    pub fn from_env_and_args() -> Self {
        let mut opts = Self::parse_args(std::env::args().skip(1));
        if std::env::var_os("ARGUS_NO_TRAY").is_some_and(|v| v == "1") {
            opts.enable_tray = false;
        }
        opts
    }
}

#[derive(Clone)]
struct TrayStrings {
    show: String,
    quit: String,
    tooltip: String,
}

fn tray_strings() -> TrayStrings {
    let active = crate::i18n::value(crate::i18n::LocaleFile::Native);
    let en = crate::i18n::value_for(
        crate::i18n::ResolvedLanguage::En,
        crate::i18n::LocaleFile::Native,
    );
    let zh = crate::i18n::value_for(
        crate::i18n::ResolvedLanguage::ZhCn,
        crate::i18n::LocaleFile::Native,
    );
    let get_str = |key: &str, fallback: &str| -> String {
        for root in [active, en, zh] {
            if let Some(val) = root
                .get("tray")
                .and_then(|obj| obj.get(key))
                .and_then(|val| val.as_str())
            {
                return val.to_owned();
            }
        }
        fallback.to_owned()
    };
    TrayStrings {
        show: get_str("show", "Show Argus"),
        quit: get_str("quit", "Quit"),
        tooltip: get_str("tooltip", "CPU {cpu}%  Memory {memory}%"),
    }
}

/// Decode a PNG image into `(width, height, rgba_bytes)`.
fn decode_png_to_rgba(png_bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let header_info = reader.info();
    if header_info.width == 0
        || header_info.height == 0
        || header_info.width > MAX_ICON_DIMENSION
        || header_info.height > MAX_ICON_DIMENSION
    {
        return None;
    }
    let buf_size = reader.output_buffer_size()?;
    if buf_size > MAX_ICON_DECODE_BYTES {
        return None;
    }
    let mut raw = vec![0u8; buf_size];
    let info = reader.next_frame(&mut raw).ok()?;
    if info.bit_depth != png::BitDepth::Eight {
        return None;
    }

    let pixel_count = usize::try_from(info.width)
        .ok()?
        .checked_mul(usize::try_from(info.height).ok()?)?;
    let bytes = &raw[..info.buffer_size()];
    let mut rgba = Vec::with_capacity(pixel_count.checked_mul(4)?);

    match info.color_type {
        png::ColorType::Rgba => {
            if bytes.len() != pixel_count * 4 {
                return None;
            }
            rgba.extend_from_slice(bytes);
        }
        png::ColorType::Rgb => {
            if bytes.len() != pixel_count * 3 {
                return None;
            }
            for px in bytes.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 0xff]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if bytes.len() != pixel_count * 2 {
                return None;
            }
            for px in bytes.chunks_exact(2) {
                rgba.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
        }
        png::ColorType::Grayscale => {
            if bytes.len() != pixel_count {
                return None;
            }
            for &luma in bytes {
                rgba.extend_from_slice(&[luma, luma, luma, 0xff]);
            }
        }
        png::ColorType::Indexed => return None,
    }

    Some((info.width, info.height, rgba))
}

/// Decode a PNG image into `(width, height, argb32_network_endian_bytes)`.
pub fn decode_png_to_argb32(png_bytes: &[u8]) -> Option<IconPixmap> {
    let (width, height, rgba) = decode_png_to_rgba(png_bytes)?;
    let w = i32::try_from(width).ok()?;
    let h = i32::try_from(height).ok()?;
    let mut argb = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        argb.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
    }
    Some((w, h, argb))
}

/// Load a high-resolution RGBA icon for the X11 `_NET_WM_ICON` window property.
pub fn load_window_icon() -> Option<Arc<image::RgbaImage>> {
    for &png_bytes in WINDOW_ICON_PNGS {
        if let Some((w, h, rgba)) = decode_png_to_rgba(png_bytes)
            && let Some(img) = image::RgbaImage::from_raw(w, h, rgba)
        {
            return Some(Arc::new(img));
        }
    }
    None
}

/// Alert severity level reflected by the system tray icon color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayAlertLevel {
    #[default]
    Normal,
    High,
    Critical,
}

/// Recolor an ARGB32 tray icon pixmap to reflect the active alert severity level.
pub fn tint_tray_pixmap(pixmap: &IconPixmap, level: TrayAlertLevel) -> IconPixmap {
    if level == TrayAlertLevel::Normal {
        return pixmap.clone();
    }

    let ((tr, tg, tb), (hr, hg, hb)) = match level {
        TrayAlertLevel::Normal => unreachable!(),
        TrayAlertLevel::High => ((245.0_f32, 158.0, 11.0), (251.0_f32, 191.0, 36.0)),
        TrayAlertLevel::Critical => ((239.0_f32, 68.0, 68.0), (248.0_f32, 113.0, 113.0)),
    };

    const HIGHLIGHT_BLEND: f32 = 0.28;
    let mut out = pixmap.clone();
    for px in out.2.chunks_exact_mut(4) {
        let (a, r, g, b) = (px[0], px[1], px[2], px[3]);
        if a == 0 {
            continue;
        }
        let blue_excess = i32::from(b) - i32::from(r);
        if blue_excess > 14 {
            // Recover anti-aliased cyan coverage over the #1f2228 tile base.
            let t = ((blue_excess as f32 - 9.0) / 170.0).clamp(0.0, 1.0);
            px[1] = (31.0 + (tr - 31.0) * t).round().clamp(0.0, 255.0) as u8;
            px[2] = (34.0 + (tg - 34.0) * t).round().clamp(0.0, 255.0) as u8;
            px[3] = (40.0 + (tb - 40.0) * t).round().clamp(0.0, 255.0) as u8;
        } else if r >= 165 && g >= 165 && b >= 165 {
            // Gently warm bright neutral bars while keeping the dark tile background untouched.
            px[1] = (f32::from(r) + (hr - f32::from(r)) * HIGHLIGHT_BLEND)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[2] = (f32::from(g) + (hg - f32::from(g)) * HIGHLIGHT_BLEND)
                .round()
                .clamp(0.0, 255.0) as u8;
            px[3] = (f32::from(b) + (hb - f32::from(b)) * HIGHLIGHT_BLEND)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
    out
}

struct TrayIconPixmaps {
    normal: Vec<IconPixmap>,
    high: Vec<IconPixmap>,
    critical: Vec<IconPixmap>,
}

impl TrayIconPixmaps {
    fn from_normal(normal: Vec<IconPixmap>) -> Self {
        let high = normal
            .iter()
            .map(|pixmap| tint_tray_pixmap(pixmap, TrayAlertLevel::High))
            .collect();
        let critical = normal
            .iter()
            .map(|pixmap| tint_tray_pixmap(pixmap, TrayAlertLevel::Critical))
            .collect();
        Self {
            normal,
            high,
            critical,
        }
    }

    fn for_level(&self, level: TrayAlertLevel) -> &[IconPixmap] {
        match level {
            TrayAlertLevel::Normal => &self.normal,
            TrayAlertLevel::High => &self.high,
            TrayAlertLevel::Critical => &self.critical,
        }
    }
}

/// Load multi-resolution tray icons from the embedded PNG resources.
pub fn load_tray_pixmaps() -> Vec<IconPixmap> {
    TRAY_ICON_PNGS
        .iter()
        .filter_map(|png_bytes| decode_png_to_argb32(png_bytes))
        .collect()
}

/// Format CPU and memory usage into a tray tooltip string.
pub fn format_usage_tooltip(
    template: &str,
    cpu_percent: Option<f64>,
    mem_percent: Option<f64>,
) -> String {
    let (Some(cpu), Some(mem)) = (cpu_percent, mem_percent) else {
        return String::new();
    };
    if !cpu.is_finite() || !mem.is_finite() {
        return String::new();
    }
    let cpu_rounded = cpu.clamp(0.0, 100.0).round() as u32;
    let mem_rounded = mem.clamp(0.0, 100.0).round() as u32;
    template
        .replace("{cpu}", &cpu_rounded.to_string())
        .replace("{memory}", &mem_rounded.to_string())
}

/// Commands emitted from tray interactions or secondary-instance activations to the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    OpenMain,
    OpenComponents,
    ShowCurrent,
    ToggleMain { was_active: Option<bool> },
    Quit,
    HostOffline,
}

#[derive(Debug, PartialEq, Eq)]
enum ControlMessage {
    TooltipUpdate(String),
    AlertLevelUpdate(TrayAlertLevel),
    RefreshLocale,
    SetEnabled(bool),
    Shutdown,
}

#[derive(Default)]
struct ControlQueue {
    items: VecDeque<ControlMessage>,
    closed: bool,
    waker: Option<Waker>,
}

#[derive(Clone)]
struct ControlSender {
    queue: Arc<Mutex<ControlQueue>>,
}

struct ControlReceiver {
    queue: Arc<Mutex<ControlQueue>>,
}

fn control_channel() -> (ControlSender, ControlReceiver) {
    let queue = Arc::new(Mutex::new(ControlQueue::default()));
    (
        ControlSender {
            queue: queue.clone(),
        },
        ControlReceiver { queue },
    )
}

impl ControlSender {
    fn send(&self, msg: ControlMessage) {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if guard.closed {
            return;
        }
        if matches!(msg, ControlMessage::TooltipUpdate(_))
            && matches!(guard.items.back(), Some(ControlMessage::TooltipUpdate(_)))
        {
            guard.items.pop_back();
        } else if msg == ControlMessage::RefreshLocale
            && matches!(guard.items.back(), Some(ControlMessage::RefreshLocale))
        {
            guard.items.pop_back();
        }
        guard.items.push_back(msg);
        if let Some(waker) = guard.waker.take() {
            drop(guard);
            waker.wake();
        }
    }

    fn close(&self) {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        guard.closed = true;
        if let Some(waker) = guard.waker.take() {
            drop(guard);
            waker.wake();
        }
    }
}

impl ControlReceiver {
    fn poll_recv(&self, cx: &mut Context<'_>) -> Poll<Option<ControlMessage>> {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(msg) = guard.items.pop_front() {
            return Poll::Ready(Some(msg));
        }
        if guard.closed {
            return Poll::Ready(None);
        }
        guard.waker = Some(cx.waker().clone());
        Poll::Pending
    }

    #[cfg(test)]
    fn try_recv(&self) -> Option<ControlMessage> {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        guard.items.pop_front()
    }
}

/// Controller for updating and shutting down the background D-Bus tray/single-instance service.
#[derive(Clone)]
pub struct TrayHandle {
    active: Arc<AtomicBool>,
    ever_active: Arc<AtomicBool>,
    sni_item_count: Arc<AtomicUsize>,
    cmd_tx: TrayCommandSender,
    last_tooltip: Arc<Mutex<String>>,
    last_usage: Arc<Mutex<Option<(Option<f64>, Option<f64>)>>>,
    last_alert_level: Arc<Mutex<TrayAlertLevel>>,
    tooltip_template: Option<String>,
    control_tx: ControlSender,
    thread_handle: Arc<Mutex<Option<JoinHandle<()>>>>,
    finished: Arc<(Mutex<bool>, Condvar)>,
    sock_shutting_down: Arc<AtomicBool>,
    sock_thread: Arc<Mutex<Option<JoinHandle<()>>>>,
    sock_finished: Arc<(Mutex<bool>, Condvar)>,
    lock_files: Arc<Mutex<LockFiles>>,
}

impl TrayHandle {
    /// Return whether the StatusNotifierItem is currently registered with a Watcher and host.
    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Return whether the StatusNotifierItem has ever been active during this run.
    pub fn was_ever_active(&self) -> bool {
        self.ever_active.load(Ordering::Acquire)
    }

    /// Return the latest count of items registered with StatusNotifierWatcher.
    pub fn sni_item_count(&self) -> usize {
        self.sni_item_count.load(Ordering::Acquire)
    }

    pub fn open_main(&self, components: bool) {
        self.cmd_tx.send(if components {
            TrayCommand::OpenComponents
        } else {
            TrayCommand::OpenMain
        });
    }

    /// Show or focus the main window while preserving the page already selected on `Monitor`.
    pub fn show_main(&self) {
        self.cmd_tx.send(TrayCommand::ShowCurrent);
    }

    /// Toggle the main window visibility, optionally passing whether Argus was focused on X11.
    pub fn toggle_main(&self, was_active: Option<bool>) {
        self.cmd_tx.send(TrayCommand::ToggleMain { was_active });
    }

    /// Change tray registration without stopping the single-instance service.
    pub fn set_enabled(&self, enabled: bool) {
        self.control_tx.send(ControlMessage::SetEnabled(enabled));
    }

    /// Update the tray tooltip only if the formatted string differs from the last sent value.
    pub fn update_tooltip(&self, cpu_percent: Option<f64>, mem_percent: Option<f64>) {
        *self.last_usage.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((cpu_percent, mem_percent));
        let dynamic_tmpl;
        let tmpl = match self.tooltip_template.as_deref() {
            Some(t) => t,
            None => {
                dynamic_tmpl = tray_strings().tooltip;
                &dynamic_tmpl
            }
        };
        let formatted = format_usage_tooltip(tmpl, cpu_percent, mem_percent);
        let mut guard = self.last_tooltip.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == formatted {
            return;
        }
        *guard = formatted.clone();
        drop(guard);
        self.control_tx
            .send(ControlMessage::TooltipUpdate(formatted));
    }

    /// Refresh tray menu labels and tooltip after the active UI language changes.
    pub fn refresh_locale(&self) {
        let last_usage = *self.last_usage.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cpu, mem)) = last_usage {
            self.update_tooltip(cpu, mem);
        }
        self.control_tx.send(ControlMessage::RefreshLocale);
    }

    /// Update the tray icon alert level only if it differs from the last sent level.
    pub fn update_alert_level(&self, level: TrayAlertLevel) {
        let mut guard = self
            .last_alert_level
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if *guard == level {
            return;
        }
        *guard = level;
        drop(guard);
        self.control_tx
            .send(ControlMessage::AlertLevelUpdate(level));
    }

    /// Signal background threads to shut down and release the socket before the exclusive lock.
    pub fn shutdown(&self) {
        self.active.store(false, Ordering::Release);
        self.control_tx.send(ControlMessage::Shutdown);
        self.control_tx.close();
        let handle = self
            .thread_handle
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(handle) = handle
            && handle.thread().id() != std::thread::current().id()
        {
            let (lock, cvar) = &*self.finished;
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            let (guard, _) = cvar
                .wait_timeout_while(guard, SHUTDOWN_WAIT_TIMEOUT, |done| !*done)
                .unwrap_or_else(|e| e.into_inner());
            let exited = *guard;
            drop(guard);
            if exited {
                let _ = handle.join();
            }
        }

        self.sock_shutting_down.store(true, Ordering::Release);
        let sock_path = self
            .lock_files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sock_path
            .clone();
        if let Some(path) = sock_path {
            let _ = UnixStream::connect(path);
        }
        let sock_handle = self
            .sock_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(sock_handle) = sock_handle
            && sock_handle.thread().id() != std::thread::current().id()
        {
            let (lock, cvar) = &*self.sock_finished;
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            let (guard, _) = cvar
                .wait_timeout_while(guard, SOCKET_SHUTDOWN_WAIT_TIMEOUT, |done| !*done)
                .unwrap_or_else(|e| e.into_inner());
            let exited = *guard;
            drop(guard);
            if exited {
                let _ = sock_handle.join();
            }
        }

        // Remove the socket before dropping the exclusive lock file so we never unlink a new instance's socket.
        self.lock_files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .release();
    }
}

#[derive(Default)]
struct TrayCommandQueue {
    items: VecDeque<TrayCommand>,
    closed: bool,
    waker: Option<Waker>,
}

#[derive(Clone)]
struct TrayCommandSender {
    queue: Arc<Mutex<TrayCommandQueue>>,
}

/// Async receiver for tray and single-instance commands delivered to the UI loop.
pub struct TrayCommandReceiver {
    queue: Arc<Mutex<TrayCommandQueue>>,
}

fn tray_command_channel() -> (TrayCommandSender, TrayCommandReceiver) {
    let queue = Arc::new(Mutex::new(TrayCommandQueue::default()));
    (
        TrayCommandSender {
            queue: queue.clone(),
        },
        TrayCommandReceiver { queue },
    )
}

impl TrayCommandSender {
    fn send(&self, msg: TrayCommand) {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if guard.closed {
            return;
        }
        guard.items.push_back(msg);
        if let Some(waker) = guard.waker.take() {
            drop(guard);
            waker.wake();
        }
    }

    fn close(&self) {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        guard.closed = true;
        if let Some(waker) = guard.waker.take() {
            drop(guard);
            waker.wake();
        }
    }
}

impl TrayCommandReceiver {
    /// Wait asynchronously until the next command arrives or the sender closes.
    pub async fn recv(&self) -> Option<TrayCommand> {
        std::future::poll_fn(|cx| {
            let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cmd) = guard.items.pop_front() {
                return Poll::Ready(Some(cmd));
            }
            if guard.closed {
                return Poll::Ready(None);
            }
            guard.waker = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }

    /// Pop a pending command without blocking (used in unit tests).
    #[cfg(test)]
    pub fn try_recv(&self) -> Option<TrayCommand> {
        let mut guard = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        guard.items.pop_front()
    }
}

#[derive(Default)]
struct LockFiles {
    sock_path: Option<PathBuf>,
    lock_file: Option<File>,
}

impl LockFiles {
    fn release(&mut self) {
        if let Some(sock_path) = self.sock_path.take() {
            let _ = fs::remove_file(sock_path);
        }
        self.lock_file.take();
    }
}

impl Drop for LockFiles {
    fn drop(&mut self) {
        self.release();
    }
}

/// Kernel file lock and bound Unix socket held by the single primary Argus instance.
pub struct InstanceLock {
    files: LockFiles,
    listener: Option<UnixListener>,
}

impl InstanceLock {
    fn fallback() -> Self {
        Self {
            files: LockFiles::default(),
            listener: None,
        }
    }
}

/// Result of attempting to claim the single-instance lock at startup.
pub enum SingleInstanceResult {
    Primary(InstanceLock),
    Secondary,
}

fn current_uid() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut fields = rest.split_whitespace();
            let real = fields.next();
            let effective = fields.next();
            if let Some(uid) = effective.or(real).and_then(|v| v.parse::<u32>().ok()) {
                return Some(uid);
            }
        }
    }
    None
}

/// Resolve a safe per-user runtime directory for the instance lock and Unix socket.
pub fn runtime_instance_dir() -> Option<PathBuf> {
    let uid = current_uid();
    if let Some(xdg) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(xdg);
        if path.is_absolute()
            && let Ok(meta) = fs::symlink_metadata(&path)
            && !meta.file_type().is_symlink()
            && meta.is_dir()
            && uid.is_none_or(|expected| meta.uid() == expected)
        {
            return Some(path);
        }
    }

    let uid = uid?;
    let fallback = PathBuf::from(format!("/tmp/argus-linux-uid-{uid}"));
    let mut builder = fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    match builder.create(&fallback) {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
        Err(_) => return None,
    }

    let meta = fs::symlink_metadata(&fallback).ok()?;
    if meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != uid {
        return None;
    }
    if (meta.mode() & 0o077) != 0 {
        fs::set_permissions(&fallback, Permissions::from_mode(0o700)).ok()?;
        let refreshed = fs::symlink_metadata(&fallback).ok()?;
        if refreshed.file_type().is_symlink()
            || !refreshed.is_dir()
            || refreshed.uid() != uid
            || (refreshed.mode() & 0o077) != 0
        {
            return None;
        }
    }
    Some(fallback)
}

fn send_command_to_socket(sock_path: &Path, command: &[u8]) -> bool {
    for attempt in 0..SOCKET_CONNECT_ATTEMPTS {
        match UnixStream::connect(sock_path) {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT));
                if stream.write_all(command).is_ok() && stream.flush().is_ok() {
                    return true;
                }
                return false;
            }
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::ConnectionRefused | ErrorKind::NotFound
                ) =>
            {
                if attempt + 1 < SOCKET_CONNECT_ATTEMPTS {
                    std::thread::sleep(SOCKET_RETRY_DELAY);
                }
            }
            Err(_) => return false,
        }
    }
    false
}

/// Acquire the forced single-instance lock in `dir` (with D-Bus fallback if `dir` is unusable).
pub fn acquire_single_instance_in(dir: &Path, hidden: bool, toggle: bool) -> SingleInstanceResult {
    let valid_dir =
        fs::symlink_metadata(dir).is_ok_and(|meta| !meta.file_type().is_symlink() && meta.is_dir());
    if !valid_dir {
        return if try_activate_existing_instance(hidden, toggle) {
            SingleInstanceResult::Secondary
        } else {
            SingleInstanceResult::Primary(InstanceLock::fallback())
        };
    }

    let lock_path = dir.join(LOCK_FILE_NAME);
    if let Ok(meta) = fs::symlink_metadata(&lock_path)
        && (meta.file_type().is_symlink() || meta.is_dir())
    {
        return if try_activate_existing_instance(hidden, toggle) {
            SingleInstanceResult::Secondary
        } else {
            SingleInstanceResult::Primary(InstanceLock::fallback())
        };
    }

    let Ok(file) = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&lock_path)
    else {
        return if try_activate_existing_instance(hidden, toggle) {
            SingleInstanceResult::Secondary
        } else {
            SingleInstanceResult::Primary(InstanceLock::fallback())
        };
    };
    let _ = file.set_permissions(Permissions::from_mode(0o600));

    match file.try_lock() {
        Ok(()) => {
            let sock_path = dir.join(SOCK_FILE_NAME);
            if let Ok(meta) = fs::symlink_metadata(&sock_path)
                && !meta.is_dir()
            {
                let _ = fs::remove_file(&sock_path);
            }
            match UnixListener::bind(&sock_path) {
                Ok(listener) => {
                    let _ = fs::set_permissions(&sock_path, Permissions::from_mode(0o600));
                    SingleInstanceResult::Primary(InstanceLock {
                        files: LockFiles {
                            sock_path: Some(sock_path),
                            lock_file: Some(file),
                        },
                        listener: Some(listener),
                    })
                }
                Err(_) => SingleInstanceResult::Primary(InstanceLock {
                    files: LockFiles {
                        sock_path: None,
                        lock_file: Some(file),
                    },
                    listener: None,
                }),
            }
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            if toggle {
                let sock_path = dir.join(SOCK_FILE_NAME);
                if !send_command_to_socket(&sock_path, b"TOGGLE\n") {
                    let _ = try_activate_existing_instance(false, true);
                }
            } else if !hidden {
                let sock_path = dir.join(SOCK_FILE_NAME);
                if !send_command_to_socket(&sock_path, b"SHOW\n") {
                    let _ = try_activate_existing_instance(false, false);
                }
            }
            SingleInstanceResult::Secondary
        }
        Err(std::fs::TryLockError::Error(_)) => {
            if try_activate_existing_instance(hidden, toggle) {
                SingleInstanceResult::Secondary
            } else {
                SingleInstanceResult::Primary(InstanceLock::fallback())
            }
        }
    }
}

/// Acquire the forced single-instance lock; if already running, wake the primary instance and return `Secondary`.
pub fn acquire_single_instance(hidden: bool, toggle: bool) -> SingleInstanceResult {
    match runtime_instance_dir() {
        Some(dir) => acquire_single_instance_in(&dir, hidden, toggle),
        None => {
            if try_activate_existing_instance(hidden, toggle) {
                SingleInstanceResult::Secondary
            } else {
                SingleInstanceResult::Primary(InstanceLock::fallback())
            }
        }
    }
}

/// Running tray service handle paired with the async UI command receiver.
pub struct TrayRuntime {
    pub handle: TrayHandle,
    pub receiver: TrayCommandReceiver,
    pub duplicate_instance: bool,
}

/// Detect an already running Argus instance on the session bus and activate or toggle it.
pub fn try_activate_existing_instance(hidden: bool, toggle: bool) -> bool {
    zbus::block_on(async move {
        let Ok(builder) = zbus::connection::Builder::session() else {
            return false;
        };
        let Ok(conn) = builder.method_timeout(ACTIVATE_DBUS_TIMEOUT).build().await else {
            return false;
        };
        if toggle {
            return call_toggle_main(&conn).await;
        }
        if hidden {
            let Ok(dbus) = zbus::fdo::DBusProxy::new(&conn).await else {
                return false;
            };
            let Ok(bus_name) = zbus::names::BusName::try_from(SINGLE_INSTANCE_BUS_NAME) else {
                return false;
            };
            return dbus.name_has_owner(bus_name).await.unwrap_or(false);
        }
        call_show_main(&conn).await
    })
}

async fn call_show_main(conn: &Connection) -> bool {
    conn.call_method(
        Some(SINGLE_INSTANCE_BUS_NAME),
        SINGLE_INSTANCE_OBJECT_PATH,
        Some(SINGLE_INSTANCE_BUS_NAME),
        "ShowMain",
        &(),
    )
    .await
    .is_ok()
}

async fn call_toggle_main(conn: &Connection) -> bool {
    conn.call_method(
        Some(SINGLE_INSTANCE_BUS_NAME),
        SINGLE_INSTANCE_OBJECT_PATH,
        Some(SINGLE_INSTANCE_BUS_NAME),
        "ToggleMain",
        &(),
    )
    .await
    .is_ok()
}

struct SingleInstanceService {
    cmd_tx: TrayCommandSender,
}

#[interface(name = "dev.argus.TaskManager")]
impl SingleInstanceService {
    async fn show_main(&self) {
        self.cmd_tx.send(TrayCommand::OpenMain);
    }

    async fn toggle_main(&self) {
        self.cmd_tx
            .send(TrayCommand::ToggleMain { was_active: None });
    }
}

struct StatusNotifierItemService {
    pixmaps: TrayIconPixmaps,
    alert_level: Arc<Mutex<TrayAlertLevel>>,
    tooltip: Arc<Mutex<String>>,
    cmd_tx: TrayCommandSender,
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl StatusNotifierItemService {
    #[zbus(property)]
    fn category(&self) -> &'static str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &'static str {
        APP_ID
    }

    #[zbus(property)]
    fn title(&self) -> &'static str {
        "Argus"
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<IconPixmap> {
        let level = *self.alert_level.lock().unwrap_or_else(|e| e.into_inner());
        self.pixmaps.for_level(level).to_vec()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<IconPixmap> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<IconPixmap> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<IconPixmap>, String, String) {
        let text = self
            .tooltip
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        (String::new(), Vec::new(), "Argus".to_owned(), text)
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(DBUSMENU_OBJECT_PATH).expect("valid dbusmenu object path")
    }

    async fn activate(&self, _x: i32, _y: i32) {
        self.cmd_tx.send(TrayCommand::OpenMain);
    }

    async fn secondary_activate(&self, _x: i32, _y: i32) {
        self.cmd_tx.send(TrayCommand::OpenMain);
    }

    async fn context_menu(&self, _x: i32, _y: i32) {}

    async fn scroll(&self, _delta: i32, _orientation: &str) {}

    async fn provide_xdg_activation_token(&self, _token: &str) {}

    #[zbus(signal)]
    async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_attention_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_overlay_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_status(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

struct DBusMenuService {
    static_labels: Option<(String, String)>,
    revision: Arc<AtomicU32>,
    cmd_tx: TrayCommandSender,
}

impl DBusMenuService {
    #[cfg(test)]
    fn new(show_label: String, quit_label: String, cmd_tx: TrayCommandSender) -> Self {
        Self {
            static_labels: Some((show_label, quit_label)),
            revision: Arc::new(AtomicU32::new(1)),
            cmd_tx,
        }
    }

    fn dynamic(revision: Arc<AtomicU32>, cmd_tx: TrayCommandSender) -> Self {
        Self {
            static_labels: None,
            revision,
            cmd_tx,
        }
    }

    fn item_properties(
        &self,
        id: i32,
        property_names: &[String],
    ) -> Option<HashMap<String, OwnedValue>> {
        let wants =
            |name: &str| property_names.is_empty() || property_names.iter().any(|p| p == name);
        let (show_label, quit_label) = match &self.static_labels {
            Some((show, quit)) => (show.clone(), quit.clone()),
            None => {
                let strings = tray_strings();
                (strings.show, strings.quit)
            }
        };
        let mut props = HashMap::new();
        match id {
            MENU_ID_ROOT => {
                if wants("children-display") {
                    props.insert(
                        "children-display".to_owned(),
                        OwnedValue::from(Str::from("submenu")),
                    );
                }
                Some(props)
            }
            MENU_ID_SHOW => {
                if wants("label") {
                    props.insert(
                        "label".to_owned(),
                        OwnedValue::from(Str::from(show_label.as_str())),
                    );
                }
                if wants("enabled") {
                    props.insert("enabled".to_owned(), OwnedValue::from(true));
                }
                if wants("visible") {
                    props.insert("visible".to_owned(), OwnedValue::from(true));
                }
                Some(props)
            }
            MENU_ID_SEPARATOR => {
                if wants("type") {
                    props.insert("type".to_owned(), OwnedValue::from(Str::from("separator")));
                }
                if wants("visible") {
                    props.insert("visible".to_owned(), OwnedValue::from(true));
                }
                Some(props)
            }
            MENU_ID_QUIT => {
                if wants("label") {
                    props.insert(
                        "label".to_owned(),
                        OwnedValue::from(Str::from(quit_label.as_str())),
                    );
                }
                if wants("enabled") {
                    props.insert("enabled".to_owned(), OwnedValue::from(true));
                }
                if wants("visible") {
                    props.insert("visible".to_owned(), OwnedValue::from(true));
                }
                Some(props)
            }
            _ => None,
        }
    }

    fn menu_item_as_owned_value(&self, id: i32, property_names: &[String]) -> Option<OwnedValue> {
        let props = self.item_properties(id, property_names)?;
        let structure = Structure::from((id, props, Vec::<OwnedValue>::new()));
        OwnedValue::try_from(structure).ok()
    }

    fn handle_event(&self, id: i32, event_id: &str) {
        if event_id != "clicked" {
            return;
        }
        match id {
            MENU_ID_SHOW => {
                self.cmd_tx.send(TrayCommand::OpenMain);
            }
            MENU_ID_QUIT => {
                self.cmd_tx.send(TrayCommand::Quit);
            }
            _ => {}
        }
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl DBusMenuService {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &'static str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &'static str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        property_names: Vec<String>,
    ) -> (u32, (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>)) {
        let props = self
            .item_properties(parent_id, &property_names)
            .unwrap_or_default();
        let children = if parent_id == MENU_ID_ROOT && recursion_depth != 0 {
            [MENU_ID_SHOW, MENU_ID_SEPARATOR, MENU_ID_QUIT]
                .into_iter()
                .filter_map(|id| self.menu_item_as_owned_value(id, &property_names))
                .collect()
        } else {
            Vec::new()
        };
        (
            self.revision.load(Ordering::Acquire),
            (parent_id, props, children),
        )
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        let target_ids: Vec<i32> = if ids.is_empty() {
            vec![MENU_ID_ROOT, MENU_ID_SHOW, MENU_ID_SEPARATOR, MENU_ID_QUIT]
        } else {
            ids
        };
        target_ids
            .into_iter()
            .filter_map(|id| {
                self.item_properties(id, &property_names)
                    .map(|props| (id, props))
            })
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<OwnedValue> {
        let names = [name.to_owned()];
        self.item_properties(id, &names)
            .and_then(|mut props| props.remove(name))
            .ok_or_else(|| {
                zbus::fdo::Error::InvalidArgs(format!(
                    "unknown dbusmenu property `{name}` for id {id}"
                ))
            })
    }

    fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) {
        self.handle_event(id, event_id);
    }

    fn event_group(&self, events: Vec<(i32, String, Value<'_>, u32)>) -> Vec<i32> {
        for (id, event_id, _data, _timestamp) in events {
            self.handle_event(id, &event_id);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(signal)]
    async fn items_properties_updated(
        emitter: &SignalEmitter<'_>,
        updated_props: Vec<(i32, HashMap<String, Value<'_>>)>,
        removed_props: Vec<(i32, Vec<&str>)>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn item_activation_requested(
        emitter: &SignalEmitter<'_>,
        id: i32,
        timestamp: u32,
    ) -> zbus::Result<()>;
}

/// Start the D-Bus single-instance, Unix socket listener, and StatusNotifierItem tray services.
pub fn start_services(options: &LaunchOptions, mut instance_lock: InstanceLock) -> TrayRuntime {
    let (cmd_tx, cmd_rx) = tray_command_channel();
    let (control_tx, control_rx) = control_channel();
    let active = Arc::new(AtomicBool::new(false));
    let ever_active = Arc::new(AtomicBool::new(false));
    let sni_item_count = Arc::new(AtomicUsize::new(0));
    let last_tooltip = Arc::new(Mutex::new(String::new()));
    let last_usage = Arc::new(Mutex::new(None));
    let last_alert_level = Arc::new(Mutex::new(TrayAlertLevel::Normal));
    let finished = Arc::new((Mutex::new(false), Condvar::new()));
    let sock_shutting_down = Arc::new(AtomicBool::new(false));
    let sock_finished = Arc::new((Mutex::new(false), Condvar::new()));

    let listener = instance_lock.listener.take();
    let lock_files = Arc::new(Mutex::new(std::mem::take(&mut instance_lock.files)));

    let producer_count = 1 + usize::from(listener.is_some());
    let active_producers = Arc::new(AtomicUsize::new(producer_count));

    let sock_thread = listener.and_then(|listener| {
        let cmd_tx_sock = cmd_tx.clone();
        let shutting_down_sock = sock_shutting_down.clone();
        let finished_sock = sock_finished.clone();
        let producers_sock = active_producers.clone();
        std::thread::Builder::new()
            .name("argus-instance-sock".to_owned())
            .spawn(move || {
                run_instance_socket_loop(
                    listener,
                    cmd_tx_sock,
                    shutting_down_sock,
                    finished_sock,
                    producers_sock,
                );
            })
            .ok()
    });
    if sock_thread.is_none() {
        if producer_count == 2 {
            release_command_producer(&active_producers, &cmd_tx);
        }
        *sock_finished.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
    }

    let (init_tx, init_rx) = mpsc::sync_channel::<bool>(1);
    let opts = *options;
    let active_bg = active.clone();
    let ever_active_bg = ever_active.clone();
    let sni_count_bg = sni_item_count.clone();
    let cmd_tx_bg = cmd_tx.clone();
    let finished_bg = finished.clone();
    let producers_bg = active_producers.clone();

    let join = std::thread::Builder::new()
        .name("argus-tray-dbus".to_owned())
        .spawn(move || {
            zbus::block_on(run_dbus_loop(
                opts,
                active_bg,
                ever_active_bg,
                sni_count_bg,
                cmd_tx_bg,
                control_rx,
                init_tx,
                finished_bg,
                producers_bg,
            ));
        })
        .ok();

    let duplicate_instance = if join.is_some() {
        init_rx.recv_timeout(INIT_WAIT_TIMEOUT).unwrap_or(false)
    } else {
        control_tx.close();
        release_command_producer(&active_producers, &cmd_tx);
        *finished.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        false
    };

    TrayRuntime {
        handle: TrayHandle {
            active,
            ever_active,
            sni_item_count,
            cmd_tx,
            last_tooltip,
            last_usage,
            last_alert_level,
            tooltip_template: None,
            control_tx,
            thread_handle: Arc::new(Mutex::new(join)),
            finished,
            sock_shutting_down,
            sock_thread: Arc::new(Mutex::new(sock_thread)),
            sock_finished,
            lock_files,
        },
        receiver: cmd_rx,
        duplicate_instance,
    }
}

fn release_command_producer(active_producers: &AtomicUsize, cmd_tx: &TrayCommandSender) {
    if active_producers.fetch_sub(1, Ordering::AcqRel) == 1 {
        cmd_tx.close();
    }
}

struct SocketLoopGuard {
    finished: Arc<(Mutex<bool>, Condvar)>,
    cmd_tx: TrayCommandSender,
    active_producers: Arc<AtomicUsize>,
}

impl Drop for SocketLoopGuard {
    fn drop(&mut self) {
        release_command_producer(&self.active_producers, &self.cmd_tx);
        let (lock, cvar) = &*self.finished;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
    }
}

fn run_instance_socket_loop(
    listener: UnixListener,
    cmd_tx: TrayCommandSender,
    shutting_down: Arc<AtomicBool>,
    finished: Arc<(Mutex<bool>, Condvar)>,
    active_producers: Arc<AtomicUsize>,
) {
    let _guard = SocketLoopGuard {
        finished,
        cmd_tx: cmd_tx.clone(),
        active_producers,
    };

    loop {
        if shutting_down.load(Ordering::Acquire) {
            break;
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                if shutting_down.load(Ordering::Acquire) {
                    break;
                }
                let _ = stream.set_read_timeout(Some(SOCKET_ACCEPT_READ_TIMEOUT));
                let mut buf = [0u8; SOCKET_MAX_LINE_BYTES];
                let mut total = 0;
                while total < buf.len() {
                    match stream.read(&mut buf[total..]) {
                        Ok(0) => break,
                        Ok(n) => {
                            let prev = total;
                            total += n;
                            if buf[prev..total].contains(&b'\n') {
                                break;
                            }
                        }
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                if shutting_down.load(Ordering::Acquire) {
                    break;
                }
                let first_line = std::str::from_utf8(&buf[..total])
                    .unwrap_or("")
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim();
                match first_line {
                    "SHOW" => cmd_tx.send(TrayCommand::OpenMain),
                    "TOGGLE" => cmd_tx.send(TrayCommand::ToggleMain { was_active: None }),
                    _ => {}
                }
            }
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

enum LoopEvent {
    Control(Option<ControlMessage>),
    WatcherChanged(Option<zbus::fdo::NameOwnerChanged>),
    HostRegistered(Option<zbus::Result<zbus::Message>>),
    HostUnregistered(Option<zbus::Result<zbus::Message>>),
    ItemRegistered(Option<zbus::Result<zbus::Message>>),
    ItemUnregistered(Option<zbus::Result<zbus::Message>>),
}

async fn acquire_sni_service_name(conn: &Connection) -> String {
    let pid = std::process::id();
    for attempt in 1..=8 {
        let candidate = format!("org.kde.StatusNotifierItem-{pid}-{attempt}");
        if let Ok(reply) = conn
            .request_name_with_flags(
                candidate.as_str(),
                zbus::fdo::RequestNameFlags::DoNotQueue.into(),
            )
            .await
            && matches!(
                reply,
                zbus::fdo::RequestNameReply::PrimaryOwner
                    | zbus::fdo::RequestNameReply::AlreadyOwner
            )
        {
            return candidate;
        }
    }
    conn.unique_name()
        .map(|name| name.to_string())
        .unwrap_or_else(|| format!("org.kde.StatusNotifierItem-{pid}-1"))
}

async fn registered_sni_item_count(conn: &Connection) -> Option<usize> {
    let reply = conn
        .call_method(
            Some(SNI_WATCHER_BUS_NAME),
            SNI_WATCHER_OBJECT_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(SNI_WATCHER_BUS_NAME, "RegisteredStatusNotifierItems"),
        )
        .await
        .ok()?;
    let value = reply.body().deserialize::<OwnedValue>().ok()?;
    let items = Vec::<String>::try_from(value).ok()?;
    Some(items.len())
}

async fn is_status_notifier_host_registered(conn: &Connection) -> Option<bool> {
    let reply = conn
        .call_method(
            Some(SNI_WATCHER_BUS_NAME),
            SNI_WATCHER_OBJECT_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(SNI_WATCHER_BUS_NAME, "IsStatusNotifierHostRegistered"),
        )
        .await
        .ok()?;
    let value = reply.body().deserialize::<OwnedValue>().ok()?;
    bool::try_from(value).ok()
}

async fn register_status_notifier_item(conn: &Connection, service_name: &str) -> bool {
    if conn
        .call_method(
            Some(SNI_WATCHER_BUS_NAME),
            SNI_WATCHER_OBJECT_PATH,
            Some(SNI_WATCHER_BUS_NAME),
            "RegisterStatusNotifierItem",
            &service_name,
        )
        .await
        .is_err()
    {
        return false;
    }
    !matches!(is_status_notifier_host_registered(conn).await, Some(false))
}

async fn watcher_signal_stream(conn: &Connection, member: &str) -> Option<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SNI_WATCHER_BUS_NAME)
        .ok()?
        .path(SNI_WATCHER_OBJECT_PATH)
        .ok()?
        .member(member)
        .ok()?
        .build();
    MessageStream::for_match_rule(rule, conn, Some(8))
        .await
        .ok()
}

struct LoopCleanupGuard {
    cmd_tx: TrayCommandSender,
    active: Arc<AtomicBool>,
    finished: Arc<(Mutex<bool>, Condvar)>,
    active_producers: Arc<AtomicUsize>,
}

impl Drop for LoopCleanupGuard {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
        release_command_producer(&self.active_producers, &self.cmd_tx);
        let (lock, cvar) = &*self.finished;
        *lock.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cvar.notify_all();
    }
}

async fn run_dbus_loop(
    options: LaunchOptions,
    active: Arc<AtomicBool>,
    ever_active: Arc<AtomicBool>,
    sni_item_count: Arc<AtomicUsize>,
    cmd_tx: TrayCommandSender,
    control_rx: ControlReceiver,
    init_tx: mpsc::SyncSender<bool>,
    finished: Arc<(Mutex<bool>, Condvar)>,
    active_producers: Arc<AtomicUsize>,
) {
    let _cleanup_guard = LoopCleanupGuard {
        cmd_tx: cmd_tx.clone(),
        active: active.clone(),
        finished,
        active_producers,
    };
    let Ok(builder) = zbus::connection::Builder::session() else {
        let _ = init_tx.try_send(false);
        return;
    };
    let Ok(conn) = builder.method_timeout(SERVICE_DBUS_TIMEOUT).build().await else {
        let _ = init_tx.try_send(false);
        return;
    };

    // Export the single-instance object before claiming the bus name so callers never hit UnknownObject.
    if conn
        .object_server()
        .at(
            SINGLE_INSTANCE_OBJECT_PATH,
            SingleInstanceService {
                cmd_tx: cmd_tx.clone(),
            },
        )
        .await
        .is_err()
    {
        let _ = init_tx.try_send(false);
        let _ = conn.close().await;
        return;
    }
    let name_reply = conn
        .request_name_with_flags(
            SINGLE_INSTANCE_BUS_NAME,
            zbus::fdo::RequestNameFlags::DoNotQueue.into(),
        )
        .await;
    if let Ok(zbus::fdo::RequestNameReply::Exists | zbus::fdo::RequestNameReply::InQueue) =
        name_reply
    {
        if options.toggle {
            let _ = call_toggle_main(&conn).await;
        } else if !options.hidden {
            let _ = call_show_main(&conn).await;
        }
        cmd_tx.send(TrayCommand::Quit);
        let _ = init_tx.try_send(true);
        let _ = conn.close().await;
        return;
    }

    let shared_tooltip = Arc::new(Mutex::new(String::new()));
    let shared_alert_level = Arc::new(Mutex::new(TrayAlertLevel::Normal));
    let menu_revision = Arc::new(AtomicU32::new(1));

    let pixmaps = TrayIconPixmaps::from_normal(load_tray_pixmaps());
    if conn
        .object_server()
        .at(
            SNI_OBJECT_PATH,
            StatusNotifierItemService {
                pixmaps,
                alert_level: shared_alert_level.clone(),
                tooltip: shared_tooltip.clone(),
                cmd_tx: cmd_tx.clone(),
            },
        )
        .await
        .is_err()
        || conn
            .object_server()
            .at(
                DBUSMENU_OBJECT_PATH,
                DBusMenuService::dynamic(menu_revision.clone(), cmd_tx.clone()),
            )
            .await
            .is_err()
    {
        let _ = init_tx.try_send(false);
        let _ = conn.close().await;
        return;
    }

    let set_active = |new_active: bool| {
        if new_active {
            ever_active.store(true, Ordering::Release);
        }
        let prev = active.swap(new_active, Ordering::AcqRel);
        if prev && !new_active {
            cmd_tx.send(TrayCommand::HostOffline);
        }
    };

    let mut enabled = options.enable_tray;
    let sni_service_name = acquire_sni_service_name(&conn).await;
    let mut watcher_stream = match zbus::fdo::DBusProxy::new(&conn).await {
        Ok(dbus) => dbus
            .receive_name_owner_changed_with_args(&[(0, SNI_WATCHER_BUS_NAME)])
            .await
            .ok(),
        Err(_) => None,
    };
    let mut host_reg_stream = watcher_signal_stream(&conn, "StatusNotifierHostRegistered").await;
    let mut host_unreg_stream =
        watcher_signal_stream(&conn, "StatusNotifierHostUnregistered").await;
    let mut item_reg_stream = watcher_signal_stream(&conn, "StatusNotifierItemRegistered").await;
    let mut item_unreg_stream =
        watcher_signal_stream(&conn, "StatusNotifierItemUnregistered").await;
    if enabled {
        let registered = register_status_notifier_item(&conn, &sni_service_name).await;
        if registered {
            ever_active.store(true, Ordering::Release);
        }
        active.store(registered, Ordering::Release);
    } else if !sni_service_name.starts_with(':') {
        let _ = conn.release_name(sni_service_name.as_str()).await;
    }
    if let Some(count) = registered_sni_item_count(&conn).await {
        sni_item_count.store(count, Ordering::Release);
    }

    let _ = init_tx.try_send(false);

    loop {
        let event = std::future::poll_fn(|cx| {
            if let Poll::Ready(msg) = control_rx.poll_recv(cx) {
                return Poll::Ready(LoopEvent::Control(msg));
            }
            if let Some(stream) = watcher_stream.as_mut()
                && let Poll::Ready(signal) = Pin::new(stream).poll_next(cx)
            {
                return Poll::Ready(LoopEvent::WatcherChanged(signal));
            }
            if let Some(stream) = host_reg_stream.as_mut()
                && let Poll::Ready(signal) = Pin::new(stream).poll_next(cx)
            {
                return Poll::Ready(LoopEvent::HostRegistered(signal));
            }
            if let Some(stream) = host_unreg_stream.as_mut()
                && let Poll::Ready(signal) = Pin::new(stream).poll_next(cx)
            {
                return Poll::Ready(LoopEvent::HostUnregistered(signal));
            }
            if let Some(stream) = item_reg_stream.as_mut()
                && let Poll::Ready(signal) = Pin::new(stream).poll_next(cx)
            {
                return Poll::Ready(LoopEvent::ItemRegistered(signal));
            }
            if let Some(stream) = item_unreg_stream.as_mut()
                && let Poll::Ready(signal) = Pin::new(stream).poll_next(cx)
            {
                return Poll::Ready(LoopEvent::ItemUnregistered(signal));
            }
            Poll::Pending
        })
        .await;

        match event {
            LoopEvent::Control(Some(ControlMessage::TooltipUpdate(tip))) => {
                *shared_tooltip.lock().unwrap_or_else(|e| e.into_inner()) = tip;
                if enabled && let Ok(emitter) = SignalEmitter::new(&conn, SNI_OBJECT_PATH) {
                    let _ = StatusNotifierItemService::new_tool_tip(&emitter).await;
                }
            }
            LoopEvent::Control(Some(ControlMessage::AlertLevelUpdate(level))) => {
                *shared_alert_level.lock().unwrap_or_else(|e| e.into_inner()) = level;
                if enabled && let Ok(emitter) = SignalEmitter::new(&conn, SNI_OBJECT_PATH) {
                    let _ = StatusNotifierItemService::new_icon(&emitter).await;
                }
            }
            LoopEvent::Control(Some(ControlMessage::RefreshLocale)) => {
                let rev = menu_revision.fetch_add(1, Ordering::AcqRel) + 1;
                if enabled {
                    if let Ok(emitter) = SignalEmitter::new(&conn, DBUSMENU_OBJECT_PATH) {
                        let strings = tray_strings();
                        let mut show_props = HashMap::new();
                        show_props.insert("label".to_owned(), Value::from(strings.show.as_str()));
                        let mut quit_props = HashMap::new();
                        quit_props.insert("label".to_owned(), Value::from(strings.quit.as_str()));
                        let _ = DBusMenuService::items_properties_updated(
                            &emitter,
                            vec![(MENU_ID_SHOW, show_props), (MENU_ID_QUIT, quit_props)],
                            Vec::new(),
                        )
                        .await;
                        let _ = DBusMenuService::layout_updated(&emitter, rev, MENU_ID_ROOT).await;
                    }
                    if let Ok(emitter) = SignalEmitter::new(&conn, SNI_OBJECT_PATH) {
                        let _ = StatusNotifierItemService::new_tool_tip(&emitter).await;
                    }
                }
            }
            LoopEvent::Control(Some(ControlMessage::SetEnabled(value))) => {
                if enabled != value {
                    enabled = value;
                    if enabled {
                        if !sni_service_name.starts_with(':') {
                            let _ = conn
                                .request_name_with_flags(
                                    sni_service_name.as_str(),
                                    zbus::fdo::RequestNameFlags::DoNotQueue.into(),
                                )
                                .await;
                        }
                        let registered =
                            register_status_notifier_item(&conn, &sni_service_name).await;
                        set_active(registered);
                        if registered
                            && let Ok(emitter) = SignalEmitter::new(&conn, SNI_OBJECT_PATH)
                        {
                            let _ = StatusNotifierItemService::new_icon(&emitter).await;
                            let _ = StatusNotifierItemService::new_tool_tip(&emitter).await;
                        }
                    } else {
                        active.store(false, Ordering::Release);
                        if !sni_service_name.starts_with(':') {
                            let _ = conn.release_name(sni_service_name.as_str()).await;
                        }
                    }
                }
            }
            LoopEvent::Control(Some(ControlMessage::Shutdown)) | LoopEvent::Control(None) => {
                break;
            }
            LoopEvent::WatcherChanged(Some(signal)) => {
                if let Ok(args) = signal.args() {
                    if args.new_owner().is_some() {
                        if enabled {
                            let registered =
                                register_status_notifier_item(&conn, &sni_service_name).await;
                            set_active(registered);
                        }
                        if let Some(count) = registered_sni_item_count(&conn).await {
                            sni_item_count.store(count, Ordering::Release);
                        }
                    } else {
                        if enabled {
                            set_active(false);
                        }
                        sni_item_count.store(0, Ordering::Release);
                    }
                }
            }
            LoopEvent::WatcherChanged(None) => {
                watcher_stream = None;
                set_active(false);
            }
            LoopEvent::HostRegistered(Some(_)) => {
                if !enabled {
                    continue;
                }
                let registered = register_status_notifier_item(&conn, &sni_service_name).await;
                set_active(registered);
            }
            LoopEvent::HostRegistered(None) => {
                host_reg_stream = None;
            }
            LoopEvent::HostUnregistered(Some(_)) => {
                if enabled && matches!(is_status_notifier_host_registered(&conn).await, Some(false))
                {
                    set_active(false);
                }
            }
            LoopEvent::HostUnregistered(None) => {
                host_unreg_stream = None;
            }
            LoopEvent::ItemRegistered(Some(_)) | LoopEvent::ItemUnregistered(Some(_)) => {
                if let Some(count) = registered_sni_item_count(&conn).await {
                    sni_item_count.store(count, Ordering::Release);
                }
            }
            LoopEvent::ItemRegistered(None) => {
                item_reg_stream = None;
            }
            LoopEvent::ItemUnregistered(None) => {
                item_unreg_stream = None;
            }
        }
    }

    set_active(false);
    let _ = conn.close().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Structure;

    #[test]
    fn launch_options_parses_flags() {
        let defaults = LaunchOptions::parse_args::<[&str; 0], &str>([]);
        assert_eq!(
            defaults,
            LaunchOptions {
                hidden: false,
                enable_tray: true,
                toggle: false,
            }
        );

        let hidden_only = LaunchOptions::parse_args(["argus", "--hidden", "--unknown-flag"]);
        assert!(hidden_only.hidden);
        assert!(hidden_only.enable_tray);
        assert!(!hidden_only.toggle);

        let toggle_only = LaunchOptions::parse_args(["argus", "--toggle"]);
        assert!(!toggle_only.hidden);
        assert!(toggle_only.enable_tray);
        assert!(toggle_only.toggle);

        let minimized_no_tray = LaunchOptions::parse_args([
            "--minimized",
            "--no-tray",
            "--no-single-instance",
            "--ignored=1",
        ]);
        assert!(minimized_no_tray.hidden);
        assert!(!minimized_no_tray.enable_tray);
        assert!(!minimized_no_tray.toggle);
    }

    #[test]
    fn embedded_png_icons_and_argb32_conversion() {
        let wanted = [16, 24, 32, 48, 64];
        let pixmaps = load_tray_pixmaps();
        assert_eq!(pixmaps.len(), wanted.len());

        let mut decoded_sizes = Vec::new();
        for (w, h, bytes) in &pixmaps {
            assert_eq!(w, h);
            assert_eq!(bytes.len(), (*w as usize) * (*h as usize) * 4);
            decoded_sizes.push(*w as u32);
        }
        assert_eq!(decoded_sizes, wanted);

        // Verify hand-crafted 2x1 RGBA PNG converts to network-endian ARGB32 [a, r, g, b].
        let mut png_buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_buf, 2, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("write PNG header");
            // Pixel 0: RGBA(0x11, 0x22, 0x33, 0x44) -> ARGB(0x44, 0x11, 0x22, 0x33)
            // Pixel 1: RGBA(0xaa, 0xbb, 0xcc, 0xff) -> ARGB(0xff, 0xaa, 0xbb, 0xcc)
            writer
                .write_image_data(&[0x11, 0x22, 0x33, 0x44, 0xaa, 0xbb, 0xcc, 0xff])
                .expect("write PNG pixel data");
        }
        let (w, h, argb) = decode_png_to_argb32(&png_buf).expect("decode synthetic RGBA PNG");
        assert_eq!((w, h), (2, 1));
        assert_eq!(argb, vec![0x44, 0x11, 0x22, 0x33, 0xff, 0xaa, 0xbb, 0xcc]);
    }

    #[test]
    fn tooltip_formatting_and_clamping() {
        let locale_tmpl = &tray_strings().tooltip;
        assert!(locale_tmpl.contains("{cpu}"));
        assert!(locale_tmpl.contains("{memory}"));

        let tmpl = "CPU {cpu}% | MEM {memory}%";
        assert_eq!(format_usage_tooltip(tmpl, None, Some(50.0)), "");
        assert_eq!(format_usage_tooltip(tmpl, Some(50.0), None), "");
        assert_eq!(format_usage_tooltip(tmpl, None, None), "");
        assert_eq!(format_usage_tooltip(tmpl, Some(f64::NAN), Some(20.0)), "");
        assert_eq!(
            format_usage_tooltip(tmpl, Some(f64::INFINITY), Some(20.0)),
            ""
        );
        assert_eq!(
            format_usage_tooltip(tmpl, Some(20.0), Some(f64::NEG_INFINITY)),
            ""
        );

        assert_eq!(
            format_usage_tooltip(tmpl, Some(12.4), Some(47.6)),
            "CPU 12% | MEM 48%"
        );
        assert_eq!(
            format_usage_tooltip(tmpl, Some(-5.2), Some(108.9)),
            "CPU 0% | MEM 100%"
        );
    }

    #[test]
    fn window_icon_loads_rgba_image() {
        let icon = load_window_icon().expect("embedded window icon should decode");
        assert_eq!(icon.width(), 64);
        assert_eq!(icon.height(), 64);
        assert!(icon.as_raw().iter().any(|&b| b != 0));
    }

    #[test]
    fn dbusmenu_layout_and_click_mapping() {
        let strings = tray_strings();
        let (cmd_tx, cmd_rx) = tray_command_channel();
        let menu = DBusMenuService::new(strings.show.clone(), strings.quit.clone(), cmd_tx);

        let (revision, (root_id, root_props, children)) = menu.get_layout(0, -1, Vec::new());
        assert_eq!(revision, 1);
        assert_eq!(root_id, MENU_ID_ROOT);
        assert_eq!(
            String::try_from(
                root_props
                    .get("children-display")
                    .unwrap()
                    .try_clone()
                    .unwrap()
            )
            .unwrap(),
            "submenu"
        );
        assert_eq!(children.len(), 3);

        let child0 = Structure::try_from(children[0].try_clone().unwrap()).unwrap();
        let (id0, props0, grand0): (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>) =
            TryFrom::try_from(child0).unwrap();
        assert_eq!(id0, MENU_ID_SHOW);
        assert!(grand0.is_empty());
        assert_eq!(
            String::try_from(props0.get("label").unwrap().try_clone().unwrap()).unwrap(),
            strings.show
        );
        assert!(bool::try_from(props0.get("enabled").unwrap().try_clone().unwrap()).unwrap());
        assert!(bool::try_from(props0.get("visible").unwrap().try_clone().unwrap()).unwrap());

        let child1 = Structure::try_from(children[1].try_clone().unwrap()).unwrap();
        let (id1, props1, _): (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>) =
            TryFrom::try_from(child1).unwrap();
        assert_eq!(id1, MENU_ID_SEPARATOR);
        assert_eq!(
            String::try_from(props1.get("type").unwrap().try_clone().unwrap()).unwrap(),
            "separator"
        );

        let child2 = Structure::try_from(children[2].try_clone().unwrap()).unwrap();
        let (id2, props2, _): (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>) =
            TryFrom::try_from(child2).unwrap();
        assert_eq!(id2, MENU_ID_QUIT);
        assert_eq!(
            String::try_from(props2.get("label").unwrap().try_clone().unwrap()).unwrap(),
            strings.quit
        );

        assert_eq!(
            String::try_from(menu.get_property(MENU_ID_SHOW, "label").unwrap()).unwrap(),
            strings.show
        );
        assert!(menu.get_property(MENU_ID_SHOW, "nonexistent").is_err());

        // Recursion depth 0 omits children.
        let (_, (_, _, depth_zero_children)) = menu.get_layout(MENU_ID_ROOT, 0, Vec::new());
        assert!(depth_zero_children.is_empty());

        // Property filtering returns only requested properties.
        let (_, (_, filtered_root_props, filtered_children)) =
            menu.get_layout(MENU_ID_ROOT, 1, vec!["label".into()]);
        assert!(filtered_root_props.is_empty());
        let fchild0 = Structure::try_from(filtered_children[0].try_clone().unwrap()).unwrap();
        let (_, fprops0, _): (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>) =
            TryFrom::try_from(fchild0).unwrap();
        assert_eq!(fprops0.len(), 1);
        assert!(fprops0.contains_key("label"));

        // Non-root and unknown parent_id return no children.
        let (_, (show_node_id, show_node_props, show_children)) =
            menu.get_layout(MENU_ID_SHOW, -1, Vec::new());
        assert_eq!(show_node_id, MENU_ID_SHOW);
        assert!(show_node_props.contains_key("label"));
        assert!(show_children.is_empty());
        let (_, (unknown_id, unknown_props, unknown_children)) =
            menu.get_layout(999, -1, Vec::new());
        assert_eq!(unknown_id, 999);
        assert!(unknown_props.is_empty());
        assert!(unknown_children.is_empty());

        // Empty ids returns all four menu items.
        let all_group = menu.get_group_properties(Vec::new(), Vec::new());
        assert_eq!(all_group.len(), 4);

        let group =
            menu.get_group_properties(vec![MENU_ID_SHOW, MENU_ID_QUIT], vec!["label".into()]);
        assert_eq!(group.len(), 2);
        assert_eq!(group[0].0, MENU_ID_SHOW);
        assert_eq!(group[1].0, MENU_ID_QUIT);

        menu.event(MENU_ID_SHOW, "hovered", Value::from(0i32), 0);
        assert_eq!(cmd_rx.try_recv(), None);

        menu.event(MENU_ID_SHOW, "clicked", Value::from(0i32), 1);
        assert_eq!(cmd_rx.try_recv(), Some(TrayCommand::OpenMain));

        menu.event(MENU_ID_SEPARATOR, "clicked", Value::from(0i32), 2);
        assert_eq!(cmd_rx.try_recv(), None);

        menu.event(MENU_ID_QUIT, "clicked", Value::from(0i32), 3);
        assert_eq!(cmd_rx.try_recv(), Some(TrayCommand::Quit));

        let failed = menu.event_group(vec![
            (MENU_ID_SHOW, "hovered".into(), Value::from(0i32), 4),
            (MENU_ID_SHOW, "clicked".into(), Value::from(0i32), 5),
            (MENU_ID_QUIT, "clicked".into(), Value::from(0i32), 6),
        ]);
        assert!(failed.is_empty());
        assert_eq!(cmd_rx.try_recv(), Some(TrayCommand::OpenMain));
        assert_eq!(cmd_rx.try_recv(), Some(TrayCommand::Quit));
        assert_eq!(cmd_rx.try_recv(), None);
    }

    #[test]
    fn tray_command_receiver_wakes_and_closes() {
        let (cmd_tx, cmd_rx) = tray_command_channel();
        let sender = cmd_tx.clone();
        let producer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(15));
            sender.send(TrayCommand::OpenMain);
            sender.send(TrayCommand::Quit);
            sender.close();
        });

        let received = zbus::block_on(async move {
            let mut out = Vec::new();
            while let Some(cmd) = cmd_rx.recv().await {
                out.push(cmd);
            }
            out
        });
        producer.join().unwrap();
        assert_eq!(received, vec![TrayCommand::OpenMain, TrayCommand::Quit]);
    }

    #[test]
    fn dbus_interfaces_introspection_contains_required_members() {
        let (cmd_tx, _) = tray_command_channel();
        let sni = StatusNotifierItemService {
            pixmaps: TrayIconPixmaps::from_normal(Vec::new()),
            alert_level: Arc::new(Mutex::new(TrayAlertLevel::Normal)),
            tooltip: Arc::new(Mutex::new(String::new())),
            cmd_tx: cmd_tx.clone(),
        };
        let mut sni_xml = String::new();
        zbus::object_server::Interface::introspect_to_writer(&sni, &mut sni_xml, 0);
        for needle in [
            "org.kde.StatusNotifierItem",
            "IconPixmap",
            "IconThemePath",
            "ToolTip",
            "Menu",
            "Activate",
            "SecondaryActivate",
            "ProvideXdgActivationToken",
            "NewIcon",
            "NewToolTip",
            "NewStatus",
        ] {
            assert!(sni_xml.contains(needle), "missing {needle} in SNI XML");
        }

        let menu = DBusMenuService::new("Open".into(), "Exit".into(), cmd_tx);
        let mut menu_xml = String::new();
        zbus::object_server::Interface::introspect_to_writer(&menu, &mut menu_xml, 0);
        for needle in [
            "com.canonical.dbusmenu",
            "Version",
            "TextDirection",
            "Status",
            "GetLayout",
            "GetGroupProperties",
            "GetProperty",
            "Event",
            "EventGroup",
            "AboutToShow",
            "ItemsPropertiesUpdated",
            "LayoutUpdated",
        ] {
            assert!(
                menu_xml.contains(needle),
                "missing {needle} in DBusMenu XML"
            );
        }
    }

    #[test]
    fn control_queue_coalesces_tooltip_and_preserves_shutdown() {
        let (tx, rx) = control_channel();
        tx.send(ControlMessage::TooltipUpdate("first".into()));
        tx.send(ControlMessage::TooltipUpdate("second".into()));
        tx.send(ControlMessage::Shutdown);
        tx.send(ControlMessage::TooltipUpdate("after-shutdown".into()));

        assert_eq!(
            rx.try_recv(),
            Some(ControlMessage::TooltipUpdate("second".into()))
        );
        assert_eq!(rx.try_recv(), Some(ControlMessage::Shutdown));
        assert_eq!(
            rx.try_recv(),
            Some(ControlMessage::TooltipUpdate("after-shutdown".into()))
        );
        assert_eq!(rx.try_recv(), None);

        // Once closed, Shutdown already queued stays deliverable and new sends are ignored.
        tx.send(ControlMessage::Shutdown);
        tx.close();
        tx.send(ControlMessage::TooltipUpdate("ignored".into()));
        assert_eq!(rx.try_recv(), Some(ControlMessage::Shutdown));
        assert_eq!(rx.try_recv(), None);
    }

    #[test]
    fn tray_handle_deduplicates_rounded_tooltip() {
        let (control_tx, control_rx) = control_channel();
        let handle = TrayHandle {
            cmd_tx: tray_command_channel().0,
            active: Arc::new(AtomicBool::new(false)),
            ever_active: Arc::new(AtomicBool::new(false)),
            sni_item_count: Arc::new(AtomicUsize::new(0)),
            last_tooltip: Arc::new(Mutex::new(String::new())),
            last_usage: Arc::new(Mutex::new(None)),
            last_alert_level: Arc::new(Mutex::new(TrayAlertLevel::Normal)),
            tooltip_template: Some("CPU {cpu}% | MEM {memory}%".into()),
            control_tx,
            thread_handle: Arc::new(Mutex::new(None)),
            finished: Arc::new((Mutex::new(true), Condvar::new())),
            sock_shutting_down: Arc::new(AtomicBool::new(true)),
            sock_thread: Arc::new(Mutex::new(None)),
            sock_finished: Arc::new((Mutex::new(true), Condvar::new())),
            lock_files: Arc::new(Mutex::new(LockFiles::default())),
        };

        // Both round to 12% and 48%, so only one TooltipUpdate should be queued.
        handle.update_tooltip(Some(12.1), Some(48.2));
        handle.update_tooltip(Some(12.4), Some(47.9));
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::TooltipUpdate("CPU 12% | MEM 48%".into()))
        );
        assert_eq!(control_rx.try_recv(), None);
    }

    #[test]
    fn tint_tray_pixmap_normal_is_byte_identical() {
        let synthetic: IconPixmap = (2, 1, vec![0xff, 76, 194, 255, 0x80, 31, 34, 40]);
        assert_eq!(
            tint_tray_pixmap(&synthetic, TrayAlertLevel::Normal),
            synthetic
        );

        for pixmap in load_tray_pixmaps() {
            assert_eq!(tint_tray_pixmap(&pixmap, TrayAlertLevel::Normal), pixmap);
        }
    }

    #[test]
    fn tint_tray_pixmap_recolors_accent_and_bars_preserving_bg_and_alpha() {
        // Pixels in ARGB32 order: [a, r, g, b].
        let pixmap: IconPixmap = (
            6,
            1,
            vec![
                0x00, 76, 194, 255, // transparent cyan (untouched)
                0xff, 31, 34, 40, // dark tile background #1f2228 (untouched)
                0xff, 54, 57, 63, // dim grid dot (untouched)
                0xff, 76, 194, 255, // bright cyan accent #4cc2ff
                0x80, 53, 114, 148, // anti-aliased cyan edge over #1f2228
                0xc0, 223, 225, 229, // bright white bar #dfe1e5
            ],
        );

        let high = tint_tray_pixmap(&pixmap, TrayAlertLevel::High);
        assert_eq!((high.0, high.1), (6, 1));
        assert_eq!(&high.2[0..4], &[0x00, 76, 194, 255]);
        assert_eq!(&high.2[4..8], &[0xff, 31, 34, 40]);
        assert_eq!(&high.2[8..12], &[0xff, 54, 57, 63]);
        // Exact amber target (245, 158, 11) with R > G > B.
        assert_eq!(&high.2[12..16], &[0xff, 245, 158, 11]);
        assert!(high.2[13] > high.2[14] && high.2[14] > high.2[15]);
        // Anti-aliased cyan edge retains alpha 0x80 and shifts toward amber without halo.
        assert_eq!(high.2[16], 0x80);
        assert!(high.2[17] > high.2[18] && high.2[18] > high.2[19]);
        // Bright white bar is warmly tinted and preserves alpha 0xc0.
        assert_eq!(high.2[20], 0xc0);
        assert!(high.2[21] > 223 && high.2[23] < 229);

        let critical = tint_tray_pixmap(&pixmap, TrayAlertLevel::Critical);
        assert_eq!((critical.0, critical.1), (6, 1));
        assert_eq!(&critical.2[0..4], &[0x00, 76, 194, 255]);
        assert_eq!(&critical.2[4..8], &[0xff, 31, 34, 40]);
        assert_eq!(&critical.2[8..12], &[0xff, 54, 57, 63]);
        // Exact red target (239, 68, 68) with R >> G, B.
        assert_eq!(&critical.2[12..16], &[0xff, 239, 68, 68]);
        assert!(critical.2[13] > critical.2[14].saturating_mul(3));
        assert_eq!(critical.2[16], 0x80);
        assert!(critical.2[17] > critical.2[18]);
        // Bright white bar shifts toward warm red and preserves alpha 0xc0.
        assert_eq!(critical.2[20], 0xc0);
        assert!(critical.2[21] > 223 && critical.2[22] < 225 && critical.2[23] < 229);

        // Verify all embedded PNG resolutions preserve dimensions and alpha channels.
        for normal in load_tray_pixmaps() {
            let high_emb = tint_tray_pixmap(&normal, TrayAlertLevel::High);
            let crit_emb = tint_tray_pixmap(&normal, TrayAlertLevel::Critical);
            assert_eq!((high_emb.0, high_emb.1), (normal.0, normal.1));
            assert_eq!((crit_emb.0, crit_emb.1), (normal.0, normal.1));
            assert_ne!(high_emb.2, normal.2);
            assert_ne!(crit_emb.2, normal.2);
            assert_ne!(high_emb.2, crit_emb.2);
            for ((n_px, h_px), c_px) in normal
                .2
                .chunks_exact(4)
                .zip(high_emb.2.chunks_exact(4))
                .zip(crit_emb.2.chunks_exact(4))
            {
                assert_eq!(h_px[0], n_px[0]);
                assert_eq!(c_px[0], n_px[0]);
            }
        }
    }

    #[test]
    fn tray_dynamic_locale_and_refresh_locale() {
        let _lock = crate::i18n::TEST_LANG_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev_lang = crate::i18n::current_language();
        struct RestoreLang(crate::i18n::ResolvedLanguage);
        impl Drop for RestoreLang {
            fn drop(&mut self) {
                let lang = match self.0 {
                    crate::i18n::ResolvedLanguage::ZhCn => crate::settings::Language::ZhCn,
                    crate::i18n::ResolvedLanguage::ZhTw => crate::settings::Language::ZhTw,
                    crate::i18n::ResolvedLanguage::En => crate::settings::Language::En,
                    crate::i18n::ResolvedLanguage::Es => crate::settings::Language::Es,
                    crate::i18n::ResolvedLanguage::De => crate::settings::Language::De,
                    crate::i18n::ResolvedLanguage::Ja => crate::settings::Language::Ja,
                    crate::i18n::ResolvedLanguage::Ko => crate::settings::Language::Ko,
                    crate::i18n::ResolvedLanguage::Fr => crate::settings::Language::Fr,
                    crate::i18n::ResolvedLanguage::Ru => crate::settings::Language::Ru,
                    crate::i18n::ResolvedLanguage::Tr => crate::settings::Language::Tr,
                    crate::i18n::ResolvedLanguage::PtBr => crate::settings::Language::PtBr,
                    crate::i18n::ResolvedLanguage::He => crate::settings::Language::He,
                    crate::i18n::ResolvedLanguage::Uk => crate::settings::Language::Uk,
                };
                crate::i18n::set_language(lang);
            }
        }
        let _restore = RestoreLang(prev_lang);

        let (cmd_tx, _) = tray_command_channel();
        let revision = Arc::new(AtomicU32::new(1));
        let menu = DBusMenuService::dynamic(revision, cmd_tx.clone());

        let (control_tx, control_rx) = control_channel();
        let handle = TrayHandle {
            cmd_tx,
            active: Arc::new(AtomicBool::new(false)),
            ever_active: Arc::new(AtomicBool::new(false)),
            sni_item_count: Arc::new(AtomicUsize::new(0)),
            last_tooltip: Arc::new(Mutex::new(String::new())),
            last_usage: Arc::new(Mutex::new(None)),
            last_alert_level: Arc::new(Mutex::new(TrayAlertLevel::Normal)),
            tooltip_template: None,
            control_tx,
            thread_handle: Arc::new(Mutex::new(None)),
            finished: Arc::new((Mutex::new(true), Condvar::new())),
            sock_shutting_down: Arc::new(AtomicBool::new(true)),
            sock_thread: Arc::new(Mutex::new(None)),
            sock_finished: Arc::new((Mutex::new(true), Condvar::new())),
            lock_files: Arc::new(Mutex::new(LockFiles::default())),
        };

        crate::i18n::set_language(crate::settings::Language::ZhCn);
        handle.update_tooltip(Some(10.0), Some(20.0));
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::TooltipUpdate("CPU 10%  内存 20%".into()))
        );
        assert_eq!(
            String::try_from(menu.get_property(MENU_ID_SHOW, "label").unwrap()).unwrap(),
            "显示 Argus"
        );
        assert_eq!(
            String::try_from(menu.get_property(MENU_ID_QUIT, "label").unwrap()).unwrap(),
            "退出"
        );

        crate::i18n::set_language(crate::settings::Language::En);
        handle.refresh_locale();
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::TooltipUpdate("CPU 10%  Memory 20%".into()))
        );
        assert_eq!(control_rx.try_recv(), Some(ControlMessage::RefreshLocale));
        assert_eq!(
            String::try_from(menu.get_property(MENU_ID_SHOW, "label").unwrap()).unwrap(),
            "Show Argus"
        );
        assert_eq!(
            String::try_from(menu.get_property(MENU_ID_QUIT, "label").unwrap()).unwrap(),
            "Quit"
        );
    }

    #[test]
    fn tray_handle_deduplicates_alert_level() {
        let (control_tx, control_rx) = control_channel();
        let handle = TrayHandle {
            cmd_tx: tray_command_channel().0,
            active: Arc::new(AtomicBool::new(false)),
            ever_active: Arc::new(AtomicBool::new(false)),
            sni_item_count: Arc::new(AtomicUsize::new(0)),
            last_tooltip: Arc::new(Mutex::new(String::new())),
            last_usage: Arc::new(Mutex::new(None)),
            last_alert_level: Arc::new(Mutex::new(TrayAlertLevel::Normal)),
            tooltip_template: Some("CPU {cpu}% | MEM {memory}%".into()),
            control_tx,
            thread_handle: Arc::new(Mutex::new(None)),
            finished: Arc::new((Mutex::new(true), Condvar::new())),
            sock_shutting_down: Arc::new(AtomicBool::new(true)),
            sock_thread: Arc::new(Mutex::new(None)),
            sock_finished: Arc::new((Mutex::new(true), Condvar::new())),
            lock_files: Arc::new(Mutex::new(LockFiles::default())),
        };

        handle.update_alert_level(TrayAlertLevel::Normal);
        assert_eq!(control_rx.try_recv(), None);

        handle.update_alert_level(TrayAlertLevel::High);
        handle.update_alert_level(TrayAlertLevel::High);
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::AlertLevelUpdate(TrayAlertLevel::High))
        );
        assert_eq!(control_rx.try_recv(), None);

        handle.update_alert_level(TrayAlertLevel::Critical);
        handle.update_alert_level(TrayAlertLevel::Critical);
        handle.update_alert_level(TrayAlertLevel::Normal);
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::AlertLevelUpdate(TrayAlertLevel::Critical))
        );
        assert_eq!(
            control_rx.try_recv(),
            Some(ControlMessage::AlertLevelUpdate(TrayAlertLevel::Normal))
        );
        assert_eq!(control_rx.try_recv(), None);
    }

    #[test]
    fn sni_service_selects_pixmaps_by_alert_level() {
        let (cmd_tx, _) = tray_command_channel();
        let alert_level = Arc::new(Mutex::new(TrayAlertLevel::Normal));
        let normal = vec![(1, 1, vec![0xff, 76, 194, 255])];
        let sni = StatusNotifierItemService {
            pixmaps: TrayIconPixmaps::from_normal(normal.clone()),
            alert_level: alert_level.clone(),
            tooltip: Arc::new(Mutex::new(String::new())),
            cmd_tx,
        };

        assert_eq!(sni.icon_pixmap(), normal);

        *alert_level.lock().unwrap() = TrayAlertLevel::High;
        assert_eq!(sni.icon_pixmap(), vec![(1, 1, vec![0xff, 245, 158, 11])]);

        *alert_level.lock().unwrap() = TrayAlertLevel::Critical;
        assert_eq!(sni.icon_pixmap(), vec![(1, 1, vec![0xff, 239, 68, 68])]);
    }

    fn encode_test_png(
        width: u32,
        height: u32,
        color: png::ColorType,
        palette: Option<&[u8]>,
        data: &[u8],
    ) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(pal) = palette {
            encoder.set_palette(pal);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        drop(writer);
        buf
    }

    #[test]
    fn png_decode_edge_cases() {
        // RGB -> ARGB32 (opaque 0xff alpha).
        let rgb_png = encode_test_png(1, 1, png::ColorType::Rgb, None, &[0x10, 0x20, 0x30]);
        assert_eq!(
            decode_png_to_argb32(&rgb_png),
            Some((1, 1, vec![0xff, 0x10, 0x20, 0x30]))
        );

        // Grayscale -> ARGB32.
        let gray_png = encode_test_png(1, 1, png::ColorType::Grayscale, None, &[0x7a]);
        assert_eq!(
            decode_png_to_argb32(&gray_png),
            Some((1, 1, vec![0xff, 0x7a, 0x7a, 0x7a]))
        );

        // GrayscaleAlpha -> ARGB32.
        let ga_png = encode_test_png(1, 1, png::ColorType::GrayscaleAlpha, None, &[0x55, 0x80]);
        assert_eq!(
            decode_png_to_argb32(&ga_png),
            Some((1, 1, vec![0x80, 0x55, 0x55, 0x55]))
        );

        // Indexed -> expanded to RGB -> ARGB32.
        let idx_png = encode_test_png(
            1,
            1,
            png::ColorType::Indexed,
            Some(&[0xab, 0xcd, 0xef]),
            &[0],
        );
        assert_eq!(
            decode_png_to_argb32(&idx_png),
            Some((1, 1, vec![0xff, 0xab, 0xcd, 0xef]))
        );

        // Invalid PNG bytes and oversized dimensions (>512).
        assert_eq!(decode_png_to_argb32(b"not-a-png"), None);
        let big_row = vec![0u8; 513];
        let mut big_png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut big_png, 513, 1);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&big_row).unwrap();
        }
        assert_eq!(decode_png_to_argb32(&big_png), None);
    }

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(tag: &str) -> Self {
            let pid = std::process::id();
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("argus-tray-test-{tag}-{pid}-{nanos}"));
            fs::create_dir_all(&dir).unwrap();
            fs::set_permissions(&dir, Permissions::from_mode(0o700)).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn single_instance_lock_blocks_second_and_wakes_primary() {
        let dir = TempDirGuard::new("primary-wake");
        let lock1 = match acquire_single_instance_in(&dir.0, false, false) {
            SingleInstanceResult::Primary(lock) => lock,
            SingleInstanceResult::Secondary => panic!("first acquisition must be Primary"),
        };

        let opts = LaunchOptions {
            hidden: false,
            enable_tray: false,
            toggle: false,
        };
        let runtime = start_services(&opts, lock1);
        assert!(dir.0.join(SOCK_FILE_NAME).exists());

        // Second visible launch must return Secondary and wake the primary via Unix socket.
        assert!(matches!(
            acquire_single_instance_in(&dir.0, false, false),
            SingleInstanceResult::Secondary
        ));
        let received = zbus::block_on(async { runtime.receiver.recv().await });
        assert_eq!(received, Some(TrayCommand::OpenMain));

        // Second toggle launch must return Secondary and dispatch ToggleMain via Unix socket.
        assert!(matches!(
            acquire_single_instance_in(&dir.0, false, true),
            SingleInstanceResult::Secondary
        ));
        let toggled = zbus::block_on(async { runtime.receiver.recv().await });
        assert_eq!(toggled, Some(TrayCommand::ToggleMain { was_active: None }));

        // Second hidden launch must return Secondary without sending OpenMain.
        assert!(matches!(
            acquire_single_instance_in(&dir.0, true, false),
            SingleInstanceResult::Secondary
        ));
        assert_eq!(runtime.receiver.try_recv(), None);

        // Shutting down removes the socket before releasing the lock, allowing clean re-acquisition.
        runtime.handle.shutdown();
        assert!(!dir.0.join(SOCK_FILE_NAME).exists());

        let lock2 = match acquire_single_instance_in(&dir.0, false, false) {
            SingleInstanceResult::Primary(lock) => lock,
            SingleInstanceResult::Secondary => {
                panic!("acquisition after shutdown must succeed as Primary")
            }
        };
        drop(lock2);
        assert!(!dir.0.join(SOCK_FILE_NAME).exists());
    }

    #[test]
    fn tray_handle_toggle_main_forwards_was_active() {
        let (cmd_tx, cmd_rx) = tray_command_channel();
        let (control_tx, _) = control_channel();
        let handle = TrayHandle {
            cmd_tx,
            active: Arc::new(AtomicBool::new(false)),
            ever_active: Arc::new(AtomicBool::new(false)),
            sni_item_count: Arc::new(AtomicUsize::new(0)),
            last_tooltip: Arc::new(Mutex::new(String::new())),
            last_usage: Arc::new(Mutex::new(None)),
            last_alert_level: Arc::new(Mutex::new(TrayAlertLevel::Normal)),
            tooltip_template: None,
            control_tx,
            thread_handle: Arc::new(Mutex::new(None)),
            finished: Arc::new((Mutex::new(true), Condvar::new())),
            sock_shutting_down: Arc::new(AtomicBool::new(true)),
            sock_thread: Arc::new(Mutex::new(None)),
            sock_finished: Arc::new((Mutex::new(true), Condvar::new())),
            lock_files: Arc::new(Mutex::new(LockFiles::default())),
        };

        handle.toggle_main(Some(true));
        handle.toggle_main(Some(false));
        handle.toggle_main(None);
        assert_eq!(
            cmd_rx.try_recv(),
            Some(TrayCommand::ToggleMain {
                was_active: Some(true)
            })
        );
        assert_eq!(
            cmd_rx.try_recv(),
            Some(TrayCommand::ToggleMain {
                was_active: Some(false)
            })
        );
        assert_eq!(
            cmd_rx.try_recv(),
            Some(TrayCommand::ToggleMain { was_active: None })
        );
        assert_eq!(cmd_rx.try_recv(), None);
    }

    #[test]
    fn single_instance_recovers_stale_socket_after_crash() {
        let dir = TempDirGuard::new("stale-sock");
        let stale_sock = dir.0.join(SOCK_FILE_NAME);
        fs::write(&stale_sock, b"stale").unwrap();
        assert!(stale_sock.exists());

        let lock = match acquire_single_instance_in(&dir.0, false, false) {
            SingleInstanceResult::Primary(lock) => lock,
            SingleInstanceResult::Secondary => {
                panic!("stale socket without active lock must allow Primary recovery")
            }
        };
        assert!(lock.listener.is_some());
        assert!(stale_sock.exists());

        drop(lock);
        assert!(!stale_sock.exists());
    }
}
