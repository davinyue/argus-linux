use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env,
    ffi::OsStr,
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use serde_json::{Map, Value};

pub use crate::services::ActionError;
use crate::services::{ServiceScope, is_root, open_file_location};

const SNAPSHOT_REFRESH: Duration = Duration::from_secs(15);
const SHOW_CHUNK_SIZE: usize = 200;
const TIMER_SHOW_PROPERTIES: &str = "Id,LoadState,ActiveState,UnitFileState,FragmentPath,Triggers";
const SERVICE_SHOW_PROPERTIES: &str = "Id,ExecStart";
const NOTE_MAX_CHARS: usize = 80;
const CRON_DISABLED_PREFIX: &str = "# argus-disabled:";
const SCRIPT_DISABLED_DIR: &str = ".argus-disabled";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartupLocation {
    UserAutostart,
    SystemAutostart,
    FlatpakAutostart,
    UserScript,
    UserTimer,
    SystemTimer,
    UserCron,
    SystemCron,
}

impl StartupLocation {
    pub const fn l10n_key(self) -> &'static str {
        match self {
            Self::UserAutostart => "userAutostart",
            Self::SystemAutostart => "systemAutostart",
            Self::FlatpakAutostart => "flatpakAutostart",
            Self::UserScript => "userScript",
            Self::UserTimer | Self::UserCron => "userTask",
            Self::SystemTimer | Self::SystemCron => "systemTask",
        }
    }

    pub fn localized_label(self, l10n: &Value) -> String {
        l10n["location"][self.l10n_key()]
            .as_str()
            .unwrap_or("—")
            .to_owned()
    }

    #[cfg(test)]
    pub fn label(self) -> &'static str {
        match self {
            Self::UserAutostart => "自启动目录（当前用户）",
            Self::SystemAutostart => "自启动目录（所有用户）",
            Self::FlatpakAutostart => "应用包（当前用户）",
            Self::UserScript => "启动脚本（当前用户）",
            Self::UserTimer | Self::UserCron => "计划任务（当前用户）",
            Self::SystemTimer | Self::SystemCron => "计划任务（所有用户）",
        }
    }

    pub fn filter_group(self) -> LocationFilter {
        match self {
            Self::UserAutostart | Self::SystemAutostart => LocationFilter::Autostart,
            Self::FlatpakAutostart => LocationFilter::Package,
            Self::UserScript => LocationFilter::Script,
            Self::UserTimer | Self::SystemTimer | Self::UserCron | Self::SystemCron => {
                LocationFilter::Task
            }
        }
    }

    #[cfg(test)]
    pub fn is_system(self) -> bool {
        matches!(
            self,
            Self::SystemAutostart | Self::SystemTimer | Self::SystemCron
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LocationFilter {
    All,
    Autostart,
    Package,
    Script,
    Task,
}

impl LocationFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Autostart,
        Self::Package,
        Self::Script,
        Self::Task,
    ];

    pub const fn l10n_key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Autostart => "autostart",
            Self::Package => "package",
            Self::Script => "script",
            Self::Task => "task",
        }
    }

    pub fn localized_label(self, l10n: &Value) -> String {
        l10n["locationFilter"][self.l10n_key()]
            .as_str()
            .unwrap_or("—")
            .to_owned()
    }

    #[cfg(test)]
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Autostart => "自启动目录",
            Self::Package => "应用包",
            Self::Script => "启动脚本",
            Self::Task => "计划任务",
        }
    }

    pub fn matches(self, loc: StartupLocation) -> bool {
        match self {
            Self::All => true,
            _ => loc.filter_group() == self,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupBlocked {
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeleteTarget {
    UserDesktop {
        path: PathBuf,
        entry: String,
    },
    UserScript {
        path: PathBuf,
        entry: String,
        is_symlink: bool,
    },
    CustomTimer {
        scope: ServiceScope,
        unit: String,
        fragment_path: PathBuf,
        is_system: bool,
    },
    UserCron {
        raw_line: String,
        entry: String,
        occurrence: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToggleTarget {
    UserDesktop {
        path: PathBuf,
    },
    SystemDesktop {
        filename: String,
        system_path: PathBuf,
        user_override: Option<PathBuf>,
        system_disabled: bool,
    },
    UserScript {
        path: PathBuf,
        disabled: bool,
    },
    Timer {
        scope: ServiceScope,
        unit: String,
        unit_file_state: String,
        is_static: bool,
    },
    UserCron {
        raw_line: String,
        disabled: bool,
        occurrence: usize,
    },
    SystemCron {
        file: PathBuf,
        raw_line: String,
        disabled: bool,
        occurrence: usize,
    },
}

#[derive(Clone, Debug)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub entry: String,
    pub publisher: Option<String>,
    pub enabled: bool,
    pub blocked: Option<StartupBlocked>,
    pub location: StartupLocation,
    pub command: String,
    pub exec_path: Option<String>,
    pub exists: bool,
    pub file_location: Option<String>,
    pub icon_key: Option<String>,
    pub deletable: bool,
    pub delete_target: Option<DeleteTarget>,
    pub toggle_target: ToggleTarget,
}

#[derive(Clone, Debug, Default)]
pub struct StartupSnapshot {
    pub items: Vec<StartupItem>,
    pub enabled: usize,
    pub total: usize,
    pub loaded: bool,
    pub error: Option<String>,
}

struct CollectedItem {
    item: StartupItem,
    source_path: Option<String>,
}

pub struct StartupCollector {
    publisher_cache: HashMap<String, Option<String>>,
    last_snapshot: Option<(Instant, StartupSnapshot)>,
    user_timer_retry_after: Option<Instant>,
    last_user_timers: Vec<StartupItem>,
}

impl Default for StartupCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl StartupCollector {
    pub fn new() -> Self {
        Self {
            publisher_cache: HashMap::new(),
            last_snapshot: None,
            user_timer_retry_after: None,
            last_user_timers: Vec::new(),
        }
    }

    pub fn collect(&mut self, force_refresh: bool) -> StartupSnapshot {
        if !force_refresh
            && let Some((collected_at, snapshot)) = &self.last_snapshot
            && collected_at.elapsed() < SNAPSHOT_REFRESH
        {
            return snapshot.clone();
        }

        let path_env = env::var_os("PATH");
        let current_desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let user_autostart = user_autostart_dir();
        let system_autostarts = system_autostart_dirs(user_autostart.as_deref());
        let user_scripts = user_autostart_scripts_dir();

        let mut collected = Vec::new();
        collected.extend(collect_autostart_entries(
            user_autostart.as_deref(),
            &system_autostarts,
            &current_desktop,
            path_env.as_deref(),
        ));
        if let Some(scripts_dir) = user_scripts.as_deref() {
            collected.extend(collect_user_scripts(scripts_dir));
        }
        if let Ok(sys_timers) = collect_systemd_timers(ServiceScope::System, path_env.as_deref()) {
            collected.extend(sys_timers);
        }

        let mut refreshed_user_timers = false;
        if self
            .user_timer_retry_after
            .is_some_and(|until| Instant::now() < until)
        {
            collected.extend(
                self.last_user_timers
                    .iter()
                    .cloned()
                    .map(|item| CollectedItem {
                        item,
                        source_path: None,
                    }),
            );
        } else {
            match collect_systemd_timers(ServiceScope::User, path_env.as_deref()) {
                Ok(user_timers) => {
                    self.user_timer_retry_after = None;
                    refreshed_user_timers = true;
                    collected.extend(user_timers);
                }
                Err(TimerCollectError::BusUnavailable) => {
                    self.user_timer_retry_after = Some(Instant::now() + SNAPSHOT_REFRESH);
                    collected.extend(self.last_user_timers.iter().cloned().map(|item| {
                        CollectedItem {
                            item,
                            source_path: None,
                        }
                    }));
                }
            }
        }
        collected.extend(collect_user_cron(path_env.as_deref()));
        collected.extend(collect_system_cron(path_env.as_deref()));

        // Resolve uncached package ownership in a single batch per collector pass.
        let mut uncached_paths = Vec::new();
        let mut seen_uncached = HashSet::new();
        for entry in &collected {
            if let Some(src) = entry.source_path.as_deref()
                && !self.publisher_cache.contains_key(src)
                && Path::new(src).is_absolute()
                && Path::new(src).exists()
                && seen_uncached.insert(src.to_owned())
            {
                uncached_paths.push(src.to_owned());
            }
            if entry.item.exists
                && let Some(exec) = entry.item.exec_path.as_deref()
                && !self.publisher_cache.contains_key(exec)
                && Path::new(exec).is_absolute()
                && Path::new(exec).exists()
                && seen_uncached.insert(exec.to_owned())
            {
                uncached_paths.push(exec.to_owned());
            }
        }
        if !uncached_paths.is_empty() {
            batch_resolve_publishers(&uncached_paths, &mut self.publisher_cache);
        }

        let mut items = Vec::with_capacity(collected.len());
        let mut enabled_count = 0usize;
        for mut entry in collected {
            let publisher = entry
                .source_path
                .as_deref()
                .and_then(|p| self.publisher_cache.get(p).and_then(Clone::clone))
                .or_else(|| {
                    entry
                        .item
                        .exec_path
                        .as_deref()
                        .filter(|_| entry.item.exists)
                        .and_then(|p| self.publisher_cache.get(p).and_then(Clone::clone))
                })
                .or_else(|| {
                    fallback_reverse_dns_publisher(
                        &entry.item.entry,
                        entry.item.icon_key.as_deref(),
                        &entry.item.id,
                    )
                });
            entry.item.publisher = publisher.or(entry.item.publisher);
            if entry.item.enabled {
                enabled_count += 1;
            }
            items.push(entry.item);
        }

        if refreshed_user_timers {
            self.last_user_timers = items
                .iter()
                .filter(|item| item.location == StartupLocation::UserTimer)
                .cloned()
                .collect();
        }

        let total = items.len();
        let snapshot = StartupSnapshot {
            items,
            enabled: enabled_count,
            total,
            loaded: true,
            error: None,
        };
        self.last_snapshot = Some((Instant::now(), snapshot.clone()));
        snapshot
    }

    /// Clears cached publisher lookups, snapshot cache, and user timer state to release heap memory.
    pub fn clear_caches(&mut self) {
        self.publisher_cache.clear();
        self.publisher_cache.shrink_to_fit();
        self.last_snapshot = None;
        self.user_timer_retry_after = None;
        self.last_user_timers.clear();
        self.last_user_timers.shrink_to_fit();
    }
}

pub fn open_startup_location(path: &str) -> Result<(), ActionError> {
    open_file_location(path).map_err(ActionError::Failed)
}

pub fn set_startup_enabled(item: &StartupItem, enabled: bool) -> Result<(), ActionError> {
    if item.blocked.is_some() {
        return Err(ActionError::Failed("该启动项当前不可修改状态".to_owned()));
    }

    match &item.toggle_target {
        ToggleTarget::UserDesktop { path } => toggle_user_desktop(path, enabled),
        ToggleTarget::SystemDesktop {
            filename,
            system_path,
            user_override,
            system_disabled,
        } => {
            let default_dir = user_autostart_dir()
                .ok_or_else(|| ActionError::Failed("无法确定用户自启动目录".to_owned()))?;
            toggle_system_desktop(
                filename,
                system_path,
                user_override.as_deref(),
                *system_disabled,
                &default_dir,
                enabled,
            )
        }
        ToggleTarget::UserScript { path, disabled } => toggle_user_script(path, *disabled, enabled),
        ToggleTarget::Timer {
            scope,
            unit,
            unit_file_state,
            is_static,
        } => toggle_timer(*scope, unit, unit_file_state, *is_static, enabled),
        ToggleTarget::UserCron {
            raw_line,
            disabled,
            occurrence,
        } => toggle_user_cron(raw_line, *disabled, enabled, *occurrence),
        ToggleTarget::SystemCron {
            file,
            raw_line,
            disabled,
            occurrence,
        } => toggle_system_cron(file, raw_line, *disabled, enabled, *occurrence),
    }
}

pub fn delete_startup(item: &StartupItem) -> Result<(), ActionError> {
    let Some(target) = &item.delete_target else {
        return Err(ActionError::AccessDenied("该启动项仅支持禁用".to_owned()));
    };
    if !item.deletable {
        return Err(ActionError::AccessDenied("该启动项仅支持禁用".to_owned()));
    }

    match target {
        DeleteTarget::UserDesktop { path, .. } => delete_user_desktop(path),
        DeleteTarget::UserScript { path, .. } => delete_user_script(path),
        DeleteTarget::CustomTimer {
            scope,
            unit,
            fragment_path,
            is_system,
        } => delete_custom_timer(*scope, unit, fragment_path, *is_system),
        DeleteTarget::UserCron {
            raw_line,
            occurrence,
            ..
        } => delete_user_cron(raw_line, *occurrence),
    }
}

// ---------------------------------------------------------------------------
// XDG directory helpers
// ---------------------------------------------------------------------------

fn xdg_config_home() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".config"))
}

fn user_autostart_dir() -> Option<PathBuf> {
    xdg_config_home().map(|dir| dir.join("autostart"))
}

fn user_autostart_scripts_dir() -> Option<PathBuf> {
    xdg_config_home().map(|dir| dir.join("autostart-scripts"))
}

fn user_systemd_dir() -> Option<PathBuf> {
    xdg_config_home().map(|dir| dir.join("systemd").join("user"))
}

fn system_autostart_dirs(user_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut raw_dirs: Vec<PathBuf> = env::var_os("XDG_CONFIG_DIRS")
        .filter(|v| !v.is_empty())
        .map(|val| {
            env::split_paths(&val)
                .filter(|p| !p.as_os_str().is_empty())
                .map(|p| p.join("autostart"))
                .collect()
        })
        .unwrap_or_default();
    if raw_dirs.is_empty() {
        raw_dirs.push(PathBuf::from("/etc/xdg/autostart"));
    }

    let user_canon = user_dir.and_then(|d| fs::canonicalize(d).ok());
    let mut seen_canon = HashSet::new();
    let mut out = Vec::new();
    for dir in raw_dirs {
        if user_dir.is_some_and(|u| u == dir) {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&dir) else {
            continue;
        };
        if user_canon.as_ref().is_some_and(|uc| uc == &canon) {
            continue;
        }
        if !canon.is_dir() || !seen_canon.insert(canon) {
            continue;
        }
        out.push(dir);
    }
    out
}

// ---------------------------------------------------------------------------
// Command tokenization & executable verification
// ---------------------------------------------------------------------------

fn tokenize_command(cmd: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in cmd.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            in_token = true;
            continue;
        }
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
                in_token = true;
            }
            Some('"') => {
                if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quote = None;
                } else {
                    current.push(ch);
                }
                in_token = true;
            }
            None => {
                if ch == '\\' {
                    escaped = true;
                    in_token = true;
                } else if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                    in_token = true;
                } else if ch.is_whitespace() {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else {
                    current.push(ch);
                    in_token = true;
                }
            }
            Some(_) => unreachable!(),
        }
    }
    if escaped {
        current.push('\\');
    }
    if in_token {
        tokens.push(current);
    }
    tokens
}

fn strip_xdg_field_codes(token: &str) -> String {
    let mut out = String::with_capacity(token.len());
    let mut chars = token.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '%'
            && let Some(&next) = chars.peek()
        {
            if next == '%' {
                out.push('%');
                chars.next();
                continue;
            }
            if matches!(next, 'u' | 'U' | 'f' | 'F' | 'i' | 'c' | 'k') {
                chars.next();
                continue;
            }
        }
        out.push(ch);
    }
    out
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && !name.starts_with('/')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn expand_tilde(token: &str) -> String {
    if let Some(rest) = token.strip_prefix("~/")
        && let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty())
    {
        return PathBuf::from(home)
            .join(rest)
            .to_string_lossy()
            .into_owned();
    }
    token.to_owned()
}

fn extract_command_binary(cmd: &str, strip_xdg_codes: bool) -> Option<String> {
    let tokens = tokenize_command(cmd);
    let mut idx = 0usize;

    // Skip leading shell/cron environment variable assignments (e.g. DISPLAY=:0 app).
    while idx < tokens.len() && is_env_assignment(&tokens[idx]) {
        idx += 1;
    }

    while idx < tokens.len() {
        let tok = &tokens[idx];
        let base = Path::new(tok)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(tok.as_str());
        if base == "env" {
            idx += 1;
            while idx < tokens.len() {
                let arg = &tokens[idx];
                if arg == "--" {
                    idx += 1;
                    break;
                }
                if is_env_assignment(arg) {
                    idx += 1;
                    continue;
                }
                if matches!(arg.as_str(), "-S" | "--split-string") {
                    if let Some(split_arg) = tokens.get(idx + 1)
                        && let Some(bin) = extract_command_binary(split_arg, strip_xdg_codes)
                    {
                        return Some(bin);
                    }
                    idx = (idx + 2).min(tokens.len());
                    continue;
                }
                if let Some(split_arg) = arg
                    .strip_prefix("--split-string=")
                    .or_else(|| arg.strip_prefix("-S").filter(|s| !s.is_empty()))
                {
                    if let Some(bin) = extract_command_binary(split_arg, strip_xdg_codes) {
                        return Some(bin);
                    }
                    idx += 1;
                    continue;
                }
                if matches!(arg.as_str(), "-u" | "--unset" | "-C" | "--chdir") {
                    idx = (idx + 2).min(tokens.len());
                    continue;
                }
                if arg.starts_with("-u")
                    || arg.starts_with("--unset=")
                    || arg.starts_with("-C")
                    || arg.starts_with("--chdir=")
                    || matches!(
                        arg.as_str(),
                        "-i" | "--ignore-environment" | "-0" | "--null" | "-v" | "--debug"
                    )
                {
                    idx += 1;
                    continue;
                }
                break;
            }
            continue;
        }
        break;
    }

    for raw in tokens.into_iter().skip(idx) {
        let cleaned = if strip_xdg_codes {
            strip_xdg_field_codes(&raw)
        } else {
            raw
        };
        let trimmed = cleaned.trim();
        if !trimmed.is_empty() {
            return Some(expand_tilde(trimmed));
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
}

fn resolve_binary_in_path(bin: &str, path_env: Option<&OsStr>) -> Option<String> {
    let expanded = expand_tilde(bin);
    if expanded.is_empty() {
        return None;
    }
    let p = Path::new(&expanded);
    if expanded.contains('/') {
        return (p.is_absolute() && is_executable_file(p)).then_some(expanded);
    }
    let path_var = path_env?;
    for dir in env::split_paths(path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(&expanded);
        if is_executable_file(&candidate) {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

fn resolve_executable(
    try_exec: Option<&str>,
    command: &str,
    strip_xdg_codes: bool,
    path_env: Option<&OsStr>,
) -> (Option<String>, bool, Option<String>) {
    if let Some(te) = try_exec.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(resolved) = resolve_binary_in_path(te, path_env) {
            return (Some(resolved.clone()), true, Some(resolved));
        }
        let bin = extract_command_binary(te, strip_xdg_codes).unwrap_or_else(|| te.to_owned());
        if bin != te
            && let Some(resolved) = resolve_binary_in_path(&bin, path_env)
        {
            return (Some(resolved.clone()), true, Some(resolved));
        }
        let fallback = if te.starts_with('"') || te.starts_with('\'') {
            bin
        } else {
            expand_tilde(te)
        };
        return (Some(fallback), false, None);
    }

    if let Some(bin) = extract_command_binary(command, strip_xdg_codes) {
        if let Some(resolved) = resolve_binary_in_path(&bin, path_env) {
            return (Some(resolved.clone()), true, Some(resolved));
        }
        return (Some(bin), false, None);
    }

    (None, false, None)
}

fn icon_key_from_binary(exec_path: Option<&str>) -> Option<String> {
    let p = exec_path?;
    let name = Path::new(p).file_name()?.to_str()?.to_lowercase();
    if name.is_empty() || matches!(name.as_str(), "sh" | "bash" | "env") {
        return None;
    }
    Some(name)
}

// ---------------------------------------------------------------------------
// XDG Autostart (.desktop)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct DesktopEntry {
    entry_type: Option<String>,
    name_zh_cn: Option<String>,
    name_zh: Option<String>,
    name: Option<String>,
    exec: Option<String>,
    try_exec: Option<String>,
    icon: Option<String>,
    hidden: Option<bool>,
    gnome_autostart_enabled: Option<bool>,
    only_show_in: Option<Vec<String>>,
    not_show_in: Option<Vec<String>>,
    x_flatpak: Option<String>,
}

impl DesktopEntry {
    fn merge_override(&self, user: &Self) -> Self {
        if user.exec.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            return user.clone();
        }
        Self {
            entry_type: user.entry_type.clone().or_else(|| self.entry_type.clone()),
            name_zh_cn: user.name_zh_cn.clone().or_else(|| self.name_zh_cn.clone()),
            name_zh: user.name_zh.clone().or_else(|| self.name_zh.clone()),
            name: user.name.clone().or_else(|| self.name.clone()),
            exec: self.exec.clone(),
            try_exec: user.try_exec.clone().or_else(|| self.try_exec.clone()),
            icon: user.icon.clone().or_else(|| self.icon.clone()),
            hidden: user.hidden,
            gnome_autostart_enabled: user.gnome_autostart_enabled,
            only_show_in: user
                .only_show_in
                .clone()
                .or_else(|| self.only_show_in.clone()),
            not_show_in: user
                .not_show_in
                .clone()
                .or_else(|| self.not_show_in.clone()),
            x_flatpak: user.x_flatpak.clone().or_else(|| self.x_flatpak.clone()),
        }
    }

    fn display_name(&self, filename: &str) -> String {
        self.name_zh_cn
            .as_deref()
            .or(self.name_zh.as_deref())
            .or(self.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| filename.strip_suffix(".desktop").unwrap_or(filename))
            .to_owned()
    }

    fn is_enabled(&self) -> bool {
        !self.hidden.unwrap_or(false) && self.gnome_autostart_enabled != Some(false)
    }
}

fn parse_desktop_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_desktop_list(raw: &str) -> Vec<String> {
    raw.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse_desktop_entry(content: &str) -> DesktopEntry {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut entry = DesktopEntry::default();
    let mut in_desktop_entry = false;

    for raw in content.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry.entry_type = Some(val.to_owned()),
            "Name[zh_CN]" => entry.name_zh_cn = Some(val.to_owned()),
            "Name[zh]" => entry.name_zh = Some(val.to_owned()),
            "Name" => entry.name = Some(val.to_owned()),
            "Exec" => entry.exec = Some(val.to_owned()),
            "TryExec" => entry.try_exec = Some(val.to_owned()),
            "Icon" => entry.icon = Some(val.to_owned()),
            "Hidden" => entry.hidden = parse_desktop_bool(val),
            "X-GNOME-Autostart-enabled" => {
                entry.gnome_autostart_enabled = parse_desktop_bool(val);
            }
            "OnlyShowIn" => entry.only_show_in = Some(parse_desktop_list(val)),
            "NotShowIn" => entry.not_show_in = Some(parse_desktop_list(val)),
            "X-Flatpak" => entry.x_flatpak = Some(val.to_owned()),
            _ => {}
        }
    }

    entry
}

fn matches_current_desktop(
    only_show_in: Option<&[String]>,
    not_show_in: Option<&[String]>,
    current_desktop: &str,
) -> bool {
    let current: Vec<&str> = current_desktop
        .split(':')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if current.is_empty() {
        return true;
    }

    for cur in current {
        if let Some(only) = only_show_in
            && only.iter().any(|o| o.eq_ignore_ascii_case(cur))
        {
            return true;
        }
        if let Some(not) = not_show_in
            && not.iter().any(|n| n.eq_ignore_ascii_case(cur))
        {
            return false;
        }
    }

    !only_show_in.is_some_and(|only| !only.is_empty())
}

fn is_mask_symlink(path: &Path) -> bool {
    fs::read_link(path).is_ok_and(|t| t == Path::new("/dev/null"))
}

fn read_desktop_files_in_dir(dir: &Path) -> Vec<(String, PathBuf, DesktopEntry)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(filename) = path.file_name().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        if filename.starts_with('.') {
            continue;
        }
        if path.extension().is_none_or(|ext| ext != "desktop") {
            continue;
        }
        if is_mask_symlink(&path) {
            out.push((
                filename,
                path,
                DesktopEntry {
                    hidden: Some(true),
                    ..Default::default()
                },
            ));
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let parsed = parse_desktop_entry(&content);
        out.push((filename, path, parsed));
    }
    out
}

fn collect_autostart_entries(
    user_dir: Option<&Path>,
    system_dirs: &[PathBuf],
    current_desktop: &str,
    path_env: Option<&OsStr>,
) -> Vec<CollectedItem> {
    let mut system_map: BTreeMap<String, (PathBuf, DesktopEntry)> = BTreeMap::new();
    for dir in system_dirs {
        for (filename, path, entry) in read_desktop_files_in_dir(dir) {
            system_map.entry(filename).or_insert((path, entry));
        }
    }

    let mut user_map: BTreeMap<String, (PathBuf, DesktopEntry)> = BTreeMap::new();
    if let Some(dir) = user_dir {
        for (filename, path, entry) in read_desktop_files_in_dir(dir) {
            user_map.entry(filename).or_insert((path, entry));
        }
    }

    let mut all_names: BTreeMap<String, ()> = BTreeMap::new();
    for name in system_map.keys() {
        all_names.insert(name.clone(), ());
    }
    for name in user_map.keys() {
        all_names.insert(name.clone(), ());
    }

    let mut out = Vec::new();
    for filename in all_names.keys() {
        let sys = system_map.get(filename);
        let usr = user_map.get(filename);

        let effective = match (sys, usr) {
            (Some((_, s)), Some((_, u))) => s.merge_override(u),
            (Some((_, s)), None) => s.clone(),
            (None, Some((_, u))) => u.clone(),
            (None, None) => continue,
        };

        if let Some(ref ty) = effective.entry_type
            && !ty.trim().is_empty()
            && ty.trim() != "Application"
        {
            continue;
        }

        if !matches_current_desktop(
            effective.only_show_in.as_deref(),
            effective.not_show_in.as_deref(),
            current_desktop,
        ) {
            continue;
        }

        // Skip orphaned user shadows of uninstalled packages (Hidden=true with empty Exec=).
        if sys.is_none()
            && effective.hidden == Some(true)
            && effective
                .exec
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
        {
            continue;
        }

        let command = effective.exec.clone().unwrap_or_default();
        let (exec_path, exists, file_location) = if command.trim().is_empty()
            && effective
                .try_exec
                .as_deref()
                .map(str::trim)
                .is_none_or(str::is_empty)
        {
            let source = usr
                .map(|(p, _)| p)
                .or_else(|| sys.map(|(p, _)| p))
                .filter(|p| p.is_file())
                .map(|p| p.to_string_lossy().into_owned());
            let has_source = source.is_some();
            (None, has_source, source)
        } else {
            resolve_executable(effective.try_exec.as_deref(), &command, true, path_env)
        };

        let icon_key = resolve_desktop_icon_key(effective.icon.as_deref(), exec_path.as_deref());
        let name = effective.display_name(filename);
        let enabled = effective.is_enabled();

        let (id, location, deletable, delete_target, toggle_target, source_path) = match (sys, usr)
        {
            (Some((sys_path, sys_entry)), _) => {
                let sys_disabled = sys_entry.hidden == Some(true)
                    || sys_entry.gnome_autostart_enabled == Some(false);
                let user_override = usr.map(|(p, _)| p.clone());
                let src = sys_path.to_string_lossy().into_owned();
                (
                    format!("autostart:system:{filename}"),
                    StartupLocation::SystemAutostart,
                    false,
                    None,
                    ToggleTarget::SystemDesktop {
                        filename: filename.clone(),
                        system_path: sys_path.clone(),
                        user_override,
                        system_disabled: sys_disabled,
                    },
                    Some(src),
                )
            }
            (None, Some((user_path, _))) => {
                let is_flatpak = effective
                    .x_flatpak
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
                let (loc, deletable, delete_target) = if is_flatpak {
                    (StartupLocation::FlatpakAutostart, false, None)
                } else {
                    (
                        StartupLocation::UserAutostart,
                        true,
                        Some(DeleteTarget::UserDesktop {
                            path: user_path.clone(),
                            entry: filename.clone(),
                        }),
                    )
                };
                (
                    format!("autostart:user:{filename}"),
                    loc,
                    deletable,
                    delete_target,
                    ToggleTarget::UserDesktop {
                        path: user_path.clone(),
                    },
                    Some(user_path.to_string_lossy().into_owned()),
                )
            }
            (None, None) => unreachable!(),
        };

        out.push(CollectedItem {
            item: StartupItem {
                id,
                name,
                entry: filename.clone(),
                publisher: None,
                enabled,
                blocked: None,
                location,
                command,
                exec_path,
                exists,
                file_location,
                icon_key,
                deletable,
                delete_target,
                toggle_target,
            },
            source_path,
        });
    }
    out
}

fn strip_icon_extension(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png") || lower.ends_with(".svg") || lower.ends_with(".xpm") {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn resolve_desktop_icon_key(icon: Option<&str>, exec_path: Option<&str>) -> Option<String> {
    if let Some(icon) = icon.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(icon);
        if p.is_absolute() {
            let valid_ext = p.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
                ext.eq_ignore_ascii_case("png") || ext.eq_ignore_ascii_case("svg")
            });
            if valid_ext && p.is_file() {
                return Some(icon.to_owned());
            }
            return icon_key_from_binary(exec_path);
        }
        let stripped = strip_icon_extension(icon).trim();
        if !stripped.is_empty() {
            return Some(stripped.to_lowercase());
        }
    }
    icon_key_from_binary(exec_path)
}

fn update_desktop_entry_content(
    content: &str,
    hidden_val: bool,
    gnome_enabled: Option<bool>,
) -> String {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect();

    let header_idx = lines.iter().position(|l| l.trim() == "[Desktop Entry]");
    let Some(start) = header_idx else {
        if !lines.is_empty() && !lines.last().is_some_and(String::is_empty) {
            lines.push(String::new());
        }
        lines.push("[Desktop Entry]".to_owned());
        lines.push(format!("Hidden={hidden_val}"));
        if let Some(g) = gnome_enabled {
            lines.push(format!("X-GNOME-Autostart-enabled={g}"));
        }
        let mut joined = lines.join("\n");
        joined.push('\n');
        return joined;
    };

    let section_end = lines[start + 1..]
        .iter()
        .position(|l| {
            let t = l.trim();
            t.starts_with('[') && t.ends_with(']')
        })
        .map_or(lines.len(), |rel| start + 1 + rel);

    let mut out = Vec::with_capacity(lines.len() + 2);
    out.extend_from_slice(&lines[..=start]);

    let mut seen_hidden = false;
    let mut seen_gnome = false;
    let mut trailing_blanks = Vec::new();

    for line in &lines[start + 1..section_end] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            trailing_blanks.push(line.clone());
            continue;
        }
        if !trailing_blanks.is_empty() {
            out.append(&mut trailing_blanks);
        }
        if let Some((k, _)) = trimmed.split_once('=')
            && !trimmed.starts_with('#')
        {
            match k.trim() {
                "Hidden" => {
                    if !seen_hidden {
                        out.push(format!("Hidden={hidden_val}"));
                        seen_hidden = true;
                    }
                    continue;
                }
                "X-GNOME-Autostart-enabled" => {
                    if !seen_gnome {
                        if let Some(g) = gnome_enabled {
                            out.push(format!("X-GNOME-Autostart-enabled={g}"));
                        } else {
                            out.push("X-GNOME-Autostart-enabled=true".to_owned());
                        }
                        seen_gnome = true;
                    }
                    continue;
                }
                _ => {}
            }
        }
        out.push(line.clone());
    }

    if !seen_hidden {
        out.push(format!("Hidden={hidden_val}"));
    }
    if !seen_gnome && let Some(g) = gnome_enabled {
        out.push(format!("X-GNOME-Autostart-enabled={g}"));
    }

    out.append(&mut trailing_blanks);
    out.extend_from_slice(&lines[section_end..]);

    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

fn write_file_atomic(path: &Path, content: &str, preserve_perms: bool) -> Result<(), ActionError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| map_io_error("创建目录失败", e))?;
    }

    let (target_mode, existing_owner) = match fs::symlink_metadata(path) {
        Ok(meta) if preserve_perms && !meta.file_type().is_symlink() && meta.is_file() => {
            let mode = meta.permissions().mode() & !0o002;
            let owner = if is_root() {
                use std::os::unix::fs::MetadataExt;
                Some((meta.uid(), meta.gid()))
            } else {
                None
            };
            (mode, owner)
        }
        _ => (0o644, None),
    };

    let mut created = None;
    for _ in 0..16 {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!(".argus.tmp.{}.{seq}", std::process::id());
        let candidate = path.with_file_name(tmp_name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                created = Some((candidate, file));
                break;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(map_io_error("创建临时文件失败", err)),
        }
    }

    let (tmp_path, mut file) =
        created.ok_or_else(|| ActionError::Failed("无法创建临时文件".to_owned()))?;

    let write_res = (|| -> std::io::Result<()> {
        file.write_all(content.as_bytes())?;
        file.flush()?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(target_mode))?;
        if let Some((uid, gid)) = existing_owner {
            let _ = std::os::unix::fs::chown(&tmp_path, Some(uid), Some(gid));
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error("写入文件失败", err));
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(map_io_error("替换文件失败", err));
    }

    Ok(())
}

fn has_unsafe_path_components(path: &Path) -> bool {
    path.to_string_lossy().contains('\0')
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}

fn paths_match_dir(parent: &Path, expected: &Path) -> bool {
    if parent == expected {
        return true;
    }
    match (fs::canonicalize(parent), fs::canonicalize(expected)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn validate_user_desktop_path(path: &Path) -> Result<(), ActionError> {
    if has_unsafe_path_components(path) {
        return Err(ActionError::InvalidUnit);
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(ActionError::InvalidUnit)?;
    if !is_safe_filename(name) || !name.ends_with(".desktop") {
        return Err(ActionError::InvalidUnit);
    }
    let parent = path.parent().ok_or(ActionError::InvalidUnit)?;
    let allowed = user_autostart_dir()
        .ok_or_else(|| ActionError::Failed("无法确定用户自启动目录".to_owned()))?;
    if !paths_match_dir(parent, &allowed) {
        return Err(ActionError::AccessDenied(
            "目标文件不在用户自启动目录中".to_owned(),
        ));
    }
    Ok(())
}

fn toggle_user_desktop_inner(path: &Path, enabled: bool) -> Result<(), ActionError> {
    let content = fs::read_to_string(path).map_err(|e| map_io_error("读取自启动文件失败", e))?;
    let updated = if enabled {
        update_desktop_entry_content(&content, false, None)
    } else {
        update_desktop_entry_content(&content, true, Some(false))
    };
    write_file_atomic(path, &updated, true)
}

fn toggle_user_desktop(path: &Path, enabled: bool) -> Result<(), ActionError> {
    validate_user_desktop_path(path)?;
    toggle_user_desktop_inner(path, enabled)
}

fn toggle_system_desktop(
    filename: &str,
    system_path: &Path,
    _user_override: Option<&Path>,
    system_disabled: bool,
    user_dir: &Path,
    enabled: bool,
) -> Result<(), ActionError> {
    if !is_safe_filename(filename) || !filename.ends_with(".desktop") {
        return Err(ActionError::InvalidUnit);
    }

    let override_path = user_dir.join(filename);
    let override_exists = fs::symlink_metadata(&override_path).is_ok();

    if !enabled {
        if override_exists {
            if is_mask_symlink(&override_path) {
                return Ok(());
            }
            let content = fs::read_to_string(&override_path)
                .map_err(|e| map_io_error("读取用户覆盖文件失败", e))?;
            let updated = update_desktop_entry_content(&content, true, Some(false));
            return write_file_atomic(&override_path, &updated, true);
        }
        let minimal = "[Desktop Entry]\nHidden=true\nX-GNOME-Autostart-enabled=false\n";
        return write_file_atomic(&override_path, minimal, false);
    }

    if override_exists {
        let is_mask = is_mask_symlink(&override_path);
        if !is_mask {
            let override_content = fs::read_to_string(&override_path)
                .map_err(|e| map_io_error("读取用户覆盖文件失败", e))?;
            let parsed = parse_desktop_entry(&override_content);
            if parsed.exec.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                let updated = update_desktop_entry_content(&override_content, false, Some(true));
                return write_file_atomic(&override_path, &updated, true);
            }
        }
        if !system_disabled {
            return fs::remove_file(&override_path)
                .map_err(|e| map_io_error("删除禁用覆盖文件失败", e));
        }
        let sys_content = fs::read_to_string(system_path)
            .map_err(|e| map_io_error("读取系统自启动文件失败", e))?;
        let updated = update_desktop_entry_content(&sys_content, false, Some(true));
        return write_file_atomic(&override_path, &updated, false);
    }

    if system_disabled {
        let sys_content = fs::read_to_string(system_path)
            .map_err(|e| map_io_error("读取系统自启动文件失败", e))?;
        let updated = update_desktop_entry_content(&sys_content, false, Some(true));
        return write_file_atomic(&override_path, &updated, false);
    }

    Ok(())
}

fn delete_user_desktop(path: &Path) -> Result<(), ActionError> {
    validate_user_desktop_path(path)?;
    fs::remove_file(path).map_err(|e| map_io_error("删除自启动文件失败", e))
}

// ---------------------------------------------------------------------------
// User autostart scripts
// ---------------------------------------------------------------------------

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\0')
        && !name.contains("..")
}

fn collect_user_scripts_from_dir(
    scan_dir: &Path,
    disabled: bool,
    active_names: &mut HashSet<String>,
    out: &mut Vec<CollectedItem>,
) {
    if !scan_dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(scan_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            continue;
        }
        let path = entry.path();
        if file_type.is_symlink() && fs::metadata(&path).is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let Some(raw_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if raw_name.starts_with('.') {
            continue;
        }

        let name = raw_name.to_owned();
        if !disabled {
            active_names.insert(name.clone());
        }

        let is_symlink = file_type.is_symlink();
        let exists = path.exists();
        let resolved_target = if exists {
            fs::canonicalize(&path)
                .ok()
                .map(|p| p.to_string_lossy().into_owned())
                .or_else(|| Some(path.to_string_lossy().into_owned()))
        } else if is_symlink {
            fs::read_link(&path).ok().map(|target| {
                if target.is_absolute() {
                    target.to_string_lossy().into_owned()
                } else {
                    scan_dir.join(target).to_string_lossy().into_owned()
                }
            })
        } else {
            None
        };

        let path_str = path.to_string_lossy().into_owned();
        let file_location = exists.then(|| path_str.clone());
        let icon_key = if is_symlink {
            icon_key_from_binary(resolved_target.as_deref())
                .or_else(|| icon_key_from_binary(Some(&name)))
        } else {
            icon_key_from_binary(Some(&name))
        };

        let id = if disabled && active_names.contains(&name) {
            format!("script:user:{name}#disabled")
        } else {
            format!("script:user:{name}")
        };

        out.push(CollectedItem {
            item: StartupItem {
                id,
                name: name.clone(),
                entry: name.clone(),
                publisher: None,
                enabled: !disabled,
                blocked: None,
                location: StartupLocation::UserScript,
                command: path_str,
                exec_path: resolved_target.clone(),
                exists,
                file_location,
                icon_key,
                deletable: true,
                delete_target: Some(DeleteTarget::UserScript {
                    path: path.clone(),
                    entry: name,
                    is_symlink,
                }),
                toggle_target: ToggleTarget::UserScript { path, disabled },
            },
            source_path: resolved_target,
        });
    }
}

fn collect_user_scripts(dir: &Path) -> Vec<CollectedItem> {
    let mut out = Vec::new();
    let mut active_names = HashSet::new();
    collect_user_scripts_from_dir(dir, false, &mut active_names, &mut out);
    collect_user_scripts_from_dir(
        &dir.join(SCRIPT_DISABLED_DIR),
        true,
        &mut active_names,
        &mut out,
    );
    out
}

fn validate_user_script_path_in(
    path: &Path,
    base_dir: &Path,
    disabled: bool,
) -> Result<String, ActionError> {
    if has_unsafe_path_components(path) {
        return Err(ActionError::InvalidUnit);
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or(ActionError::InvalidUnit)?;
    if !is_safe_filename(name) {
        return Err(ActionError::InvalidUnit);
    }
    let parent = path.parent().ok_or(ActionError::InvalidUnit)?;
    let expected_dir = if disabled {
        base_dir.join(SCRIPT_DISABLED_DIR)
    } else {
        base_dir.to_path_buf()
    };
    if !paths_match_dir(parent, &expected_dir) {
        return Err(ActionError::AccessDenied(
            "目标脚本不在用户启动脚本目录中".to_owned(),
        ));
    }
    Ok(name.to_owned())
}

fn validate_user_script_path(
    path: &Path,
    disabled: bool,
) -> Result<(PathBuf, String), ActionError> {
    let base_dir = user_autostart_scripts_dir()
        .ok_or_else(|| ActionError::Failed("无法确定用户启动脚本目录".to_owned()))?;
    let name = validate_user_script_path_in(path, &base_dir, disabled)?;
    Ok((base_dir, name))
}

fn toggle_user_script_in(
    path: &Path,
    base_dir: &Path,
    disabled: bool,
    enabled: bool,
) -> Result<(), ActionError> {
    let name = validate_user_script_path_in(path, base_dir, disabled)?;
    if (enabled && !disabled) || (!enabled && disabled) {
        return Ok(());
    }
    if path.symlink_metadata().is_err() {
        return Err(ActionError::NotFound);
    }

    let target_dir = if enabled {
        base_dir.to_path_buf()
    } else {
        let disabled_dir = base_dir.join(SCRIPT_DISABLED_DIR);
        fs::create_dir_all(&disabled_dir).map_err(|e| map_io_error("创建禁用脚本目录失败", e))?;
        disabled_dir
    };

    let target_path = target_dir.join(name);
    if target_path.symlink_metadata().is_ok() {
        return Err(ActionError::Failed("目标脚本文件名已存在".to_owned()));
    }
    fs::rename(path, &target_path).map_err(|e| map_io_error("移动启动脚本失败", e))
}

fn toggle_user_script(path: &Path, disabled: bool, enabled: bool) -> Result<(), ActionError> {
    let (base_dir, _) = validate_user_script_path(path, disabled)?;
    toggle_user_script_in(path, &base_dir, disabled, enabled)
}

fn delete_user_script_in(path: &Path, base_dir: &Path) -> Result<(), ActionError> {
    let _ = validate_user_script_path_in(path, base_dir, false)
        .or_else(|_| validate_user_script_path_in(path, base_dir, true))?;
    if path.symlink_metadata().is_err() {
        return Err(ActionError::NotFound);
    }
    fs::remove_file(path).map_err(|e| map_io_error("删除启动脚本失败", e))
}

fn delete_user_script(path: &Path) -> Result<(), ActionError> {
    let (base_dir, _) = validate_user_script_path(path, false)
        .or_else(|_| validate_user_script_path(path, true))?;
    delete_user_script_in(path, &base_dir)
}

// ---------------------------------------------------------------------------
// Systemd Timers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct TimerUnitFile {
    unit: String,
    state: String,
}

#[derive(Clone, Debug, Default)]
struct TimerShow {
    id: String,
    load_state: String,
    active_state: String,
    unit_file_state: String,
    fragment_path: Option<String>,
    triggers: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct TriggeredServiceShow {
    id: String,
    command: Option<String>,
    exec_path: Option<String>,
}

enum TimerCollectError {
    BusUnavailable,
}

fn is_systemd_bus_unavailable(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("failed to connect to bus")
        || lower.contains("failed to connect to user scope bus")
        || lower.contains("system has not been booted with systemd")
        || lower.contains("transport endpoint is not connected")
        || lower.contains("connection refused")
        || lower.contains("dbus_session_bus_address")
        || lower.contains("xdg_runtime_dir")
}

pub(crate) fn is_valid_timer_unit(unit: &str) -> bool {
    if unit.is_empty() || unit.len() > 255 {
        return false;
    }
    if !unit.ends_with(".timer") || unit.ends_with("@.timer") {
        return false;
    }
    if unit.starts_with('-') || unit.starts_with('.') {
        return false;
    }
    if unit.contains('/') || unit.contains("..") {
        return false;
    }
    unit.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '@' | '-' | '\\'))
}

fn is_custom_timer_path(scope: ServiceScope, path: &Path, unit: &str) -> bool {
    if !is_valid_timer_unit(unit) {
        return false;
    }
    if has_unsafe_path_components(path) {
        return false;
    }
    if path.file_name().and_then(|s| s.to_str()) != Some(unit) {
        return false;
    }
    if path == Path::new("/dev/null") || is_mask_symlink(path) {
        return false;
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    match scope {
        ServiceScope::System => parent == Path::new("/etc/systemd/system"),
        ServiceScope::User => {
            let Some(allowed) = user_systemd_dir() else {
                return false;
            };
            if parent == allowed {
                return true;
            }
            match (fs::canonicalize(parent), fs::canonicalize(&allowed)) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            }
        }
    }
}

fn run_systemctl_query(scope: ServiceScope, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("systemctl");
    if scope == ServiceScope::User {
        cmd.arg("--user");
    }
    let output = cmd
        .args(args)
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("无法执行 systemctl：{e}"))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn run_systemctl_show(
    scope: ServiceScope,
    props: &str,
    units: &[String],
) -> Result<String, String> {
    if units.is_empty() {
        return Ok(String::new());
    }
    let mut cmd = Command::new("systemctl");
    if scope == ServiceScope::User {
        cmd.arg("--user");
    }
    let output = cmd
        .arg("show")
        .arg(format!("--property={props}"))
        .arg("--no-pager")
        .arg("--")
        .args(units)
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("无法执行 systemctl show：{e}"))?;

    if !output.status.success() && output.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_timer_unit_files_json(input: &str) -> Result<Vec<TimerUnitFile>, String> {
    let val: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let arr = val
        .as_array()
        .ok_or_else(|| "list-unit-files JSON root is not an array".to_owned())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let unit = obj
            .get("unit_file")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let state = obj.get("state").and_then(Value::as_str).unwrap_or_default();
        if !is_valid_timer_unit(unit) || state == "alias" {
            continue;
        }
        out.push(TimerUnitFile {
            unit: unit.to_owned(),
            state: state.to_owned(),
        });
    }
    Ok(out)
}

fn parse_timer_unit_files_plain(input: &str) -> Vec<TimerUnitFile> {
    let mut out = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(unit) = parts.next() else {
            continue;
        };
        let Some(state) = parts.next() else {
            continue;
        };
        if !is_valid_timer_unit(unit) || state == "alias" {
            continue;
        }
        out.push(TimerUnitFile {
            unit: unit.to_owned(),
            state: state.to_owned(),
        });
    }
    out
}

fn parse_timer_units_json(input: &str) -> Result<Vec<String>, String> {
    let val: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let arr = val
        .as_array()
        .ok_or_else(|| "list-units JSON root is not an array".to_owned())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let unit = obj.get("unit").and_then(Value::as_str).unwrap_or_default();
        if is_valid_timer_unit(unit) {
            out.push(unit.to_owned());
        }
    }
    Ok(out)
}

fn parse_timer_units_plain(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(unit) = trimmed.split_whitespace().next() else {
            continue;
        };
        if is_valid_timer_unit(unit) {
            out.push(unit.to_owned());
        }
    }
    out
}

fn parse_timer_show_blocks(input: &str) -> Vec<TimerShow> {
    let mut out = Vec::new();
    let mut cur = TimerShow::default();
    let mut has_fields = false;

    for line in input.lines() {
        if line.trim().is_empty() {
            if has_fields {
                out.push(cur);
                cur = TimerShow::default();
                has_fields = false;
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        has_fields = true;
        match k {
            "Id" => cur.id = v.to_owned(),
            "LoadState" => cur.load_state = v.to_owned(),
            "ActiveState" => cur.active_state = v.to_owned(),
            "UnitFileState" => cur.unit_file_state = v.to_owned(),
            "FragmentPath" => {
                if !v.is_empty() {
                    cur.fragment_path = Some(v.to_owned());
                }
            }
            "Triggers" => {
                cur.triggers.extend(
                    v.split_whitespace()
                        .filter(|s| s.ends_with(".service"))
                        .map(str::to_owned),
                );
            }
            _ => {}
        }
    }
    if has_fields {
        out.push(cur);
    }
    out
}

fn parse_systemd_exec_start_detail(raw: &str) -> (Option<String>, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    if let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let mut path: Option<String> = None;
        let mut argv: Option<String> = None;
        for part in inner.split(" ; ") {
            let part = part.trim();
            if let Some(val) = part.strip_prefix("path=") {
                let val = val.trim();
                if !val.is_empty() {
                    path = Some(val.to_owned());
                }
            } else if let Some(val) = part.strip_prefix("argv[]=") {
                let val = val.trim();
                if !val.is_empty() {
                    argv = Some(val.to_owned());
                }
            }
        }
        let command = argv.or_else(|| path.clone());
        return (command, path);
    }

    let exec_path = crate::services::parse_exec_start_value(trimmed);
    (Some(trimmed.to_owned()), exec_path)
}

fn parse_service_show_blocks(input: &str) -> HashMap<String, TriggeredServiceShow> {
    let mut out = HashMap::new();
    let mut cur = TriggeredServiceShow::default();
    let mut has_fields = false;

    let flush = |cur: &mut TriggeredServiceShow,
                 out: &mut HashMap<String, TriggeredServiceShow>| {
        if !cur.id.is_empty() {
            out.insert(cur.id.clone(), std::mem::take(cur));
        } else {
            *cur = TriggeredServiceShow::default();
        }
    };

    for line in input.lines() {
        if line.trim().is_empty() {
            if has_fields {
                flush(&mut cur, &mut out);
                has_fields = false;
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        has_fields = true;
        match k {
            "Id" => cur.id = v.to_owned(),
            "ExecStart" => {
                if cur.command.is_none() && cur.exec_path.is_none() {
                    let (cmd, path) = parse_systemd_exec_start_detail(v);
                    cur.command = cmd;
                    cur.exec_path = path;
                }
            }
            _ => {}
        }
    }
    if has_fields {
        flush(&mut cur, &mut out);
    }
    out
}

fn timer_enabled_and_static(unit_file_state: &str, active_state: &str) -> (bool, bool) {
    match unit_file_state {
        "enabled" | "enabled-runtime" => (true, false),
        "static" => (
            active_state == "active" || active_state == "activating",
            true,
        ),
        "disabled" | "masked" | "masked-runtime" => (false, false),
        _ => (active_state == "active", false),
    }
}

fn timer_is_blocked(unit_file_state: &str, load_state: &str) -> Option<StartupBlocked> {
    if matches!(unit_file_state, "generated" | "transient" | "bad")
        || matches!(load_state, "error" | "bad-setting")
    {
        Some(StartupBlocked::Unavailable)
    } else {
        None
    }
}

fn query_timer_unit_files(scope: ServiceScope) -> Result<Vec<TimerUnitFile>, TimerCollectError> {
    match run_systemctl_query(
        scope,
        &[
            "list-unit-files",
            "--type=timer",
            "--output=json",
            "--no-pager",
        ],
    ) {
        Ok(json) => {
            if let Ok(entries) = parse_timer_unit_files_json(&json) {
                return Ok(entries);
            }
        }
        Err(err) if is_systemd_bus_unavailable(&err) => {
            return Err(TimerCollectError::BusUnavailable);
        }
        Err(_) => {}
    }

    match run_systemctl_query(
        scope,
        &[
            "list-unit-files",
            "--type=timer",
            "--no-pager",
            "--no-legend",
            "--plain",
        ],
    ) {
        Ok(plain) => Ok(parse_timer_unit_files_plain(&plain)),
        Err(err) if is_systemd_bus_unavailable(&err) => Err(TimerCollectError::BusUnavailable),
        Err(_) => Ok(Vec::new()),
    }
}

fn query_timer_units(scope: ServiceScope) -> Result<Vec<String>, TimerCollectError> {
    match run_systemctl_query(
        scope,
        &[
            "list-units",
            "--type=timer",
            "--all",
            "--output=json",
            "--no-pager",
        ],
    ) {
        Ok(json) => {
            if let Ok(units) = parse_timer_units_json(&json) {
                return Ok(units);
            }
        }
        Err(err) if is_systemd_bus_unavailable(&err) => {
            return Err(TimerCollectError::BusUnavailable);
        }
        Err(_) => {}
    }

    match run_systemctl_query(
        scope,
        &[
            "list-units",
            "--type=timer",
            "--all",
            "--no-pager",
            "--no-legend",
            "--plain",
        ],
    ) {
        Ok(plain) => Ok(parse_timer_units_plain(&plain)),
        Err(err) if is_systemd_bus_unavailable(&err) => Err(TimerCollectError::BusUnavailable),
        Err(_) => Ok(Vec::new()),
    }
}

fn collect_systemd_timers(
    scope: ServiceScope,
    path_env: Option<&OsStr>,
) -> Result<Vec<CollectedItem>, TimerCollectError> {
    let unit_files = query_timer_unit_files(scope)?;
    let active_units = query_timer_units(scope)?;

    if unit_files.is_empty() && active_units.is_empty() {
        return Ok(Vec::new());
    }

    let mut state_by_unit: HashMap<String, String> = HashMap::new();
    let mut unit_names = Vec::new();
    let mut seen_units = HashSet::new();
    for uf in unit_files {
        state_by_unit.insert(uf.unit.clone(), uf.state);
        if seen_units.insert(uf.unit.clone()) {
            unit_names.push(uf.unit);
        }
    }
    for unit in active_units {
        if seen_units.insert(unit.clone()) {
            unit_names.push(unit);
        }
    }

    let mut timers = Vec::new();
    for chunk in unit_names.chunks(SHOW_CHUNK_SIZE) {
        if let Ok(raw) = run_systemctl_show(scope, TIMER_SHOW_PROPERTIES, chunk) {
            timers.extend(parse_timer_show_blocks(&raw));
        }
    }

    let mut trigger_services = Vec::new();
    let mut seen_services = HashSet::new();
    for timer in &timers {
        if timer.load_state == "not-found" {
            continue;
        }
        let target_svc = timer.triggers.first().cloned().unwrap_or_else(|| {
            format!(
                "{}.service",
                timer.id.strip_suffix(".timer").unwrap_or(&timer.id)
            )
        });
        if seen_services.insert(target_svc.clone()) {
            trigger_services.push(target_svc);
        }
    }

    let mut service_map = HashMap::new();
    for chunk in trigger_services.chunks(SHOW_CHUNK_SIZE) {
        if let Ok(raw) = run_systemctl_show(scope, SERVICE_SHOW_PROPERTIES, chunk) {
            service_map.extend(parse_service_show_blocks(&raw));
        }
    }

    let is_system = scope == ServiceScope::System;
    let location = if is_system {
        StartupLocation::SystemTimer
    } else {
        StartupLocation::UserTimer
    };
    let id_prefix = if is_system {
        "timer:system"
    } else {
        "timer:user"
    };

    let mut out = Vec::with_capacity(timers.len());
    for timer in timers {
        if timer.id.is_empty() || timer.load_state == "not-found" {
            continue;
        }
        let unit_file_state = if timer.unit_file_state.is_empty() {
            state_by_unit.get(&timer.id).cloned().unwrap_or_default()
        } else {
            timer.unit_file_state.clone()
        };

        let trigger_svc = timer.triggers.first().cloned().unwrap_or_else(|| {
            format!(
                "{}.service",
                timer.id.strip_suffix(".timer").unwrap_or(&timer.id)
            )
        });
        let svc = service_map.get(&trigger_svc);
        let command = svc.and_then(|s| s.command.clone()).unwrap_or_default();
        let raw_exec = svc.and_then(|s| s.exec_path.clone());

        let usable_fragment = timer
            .fragment_path
            .as_deref()
            .filter(|p| {
                let path = Path::new(p);
                path != Path::new("/dev/null") && !is_mask_symlink(path) && path.is_file()
            })
            .map(str::to_owned);

        let (exec_path, exists, file_location) = if let Some(raw_bin) = raw_exec {
            if let Some(resolved) = resolve_binary_in_path(&raw_bin, path_env) {
                (Some(resolved.clone()), true, Some(resolved))
            } else {
                (Some(raw_bin), false, None)
            }
        } else if !command.trim().is_empty() {
            resolve_executable(None, &command, false, path_env)
        } else {
            (None, usable_fragment.is_some(), usable_fragment.clone())
        };

        let (enabled, is_static) = timer_enabled_and_static(&unit_file_state, &timer.active_state);
        let blocked = timer_is_blocked(&unit_file_state, &timer.load_state);

        let custom_path = timer
            .fragment_path
            .as_deref()
            .map(PathBuf::from)
            .filter(|p| is_custom_timer_path(scope, p, &timer.id));

        let (deletable, delete_target) = match custom_path {
            Some(fp) => (
                true,
                Some(DeleteTarget::CustomTimer {
                    scope,
                    unit: timer.id.clone(),
                    fragment_path: fp,
                    is_system,
                }),
            ),
            None => (false, None),
        };

        let icon_key = icon_key_from_binary(exec_path.as_deref());
        let name = timer
            .id
            .strip_suffix(".timer")
            .unwrap_or(&timer.id)
            .to_owned();

        out.push(CollectedItem {
            item: StartupItem {
                id: format!("{id_prefix}:{}", timer.id),
                name,
                entry: timer.id.clone(),
                publisher: None,
                enabled,
                blocked,
                location,
                command,
                exec_path,
                exists,
                file_location,
                icon_key,
                deletable,
                delete_target,
                toggle_target: ToggleTarget::Timer {
                    scope,
                    unit: timer.id,
                    unit_file_state,
                    is_static,
                },
            },
            source_path: usable_fragment,
        });
    }
    Ok(out)
}

fn toggle_timer(
    scope: ServiceScope,
    unit: &str,
    unit_file_state: &str,
    is_static: bool,
    enabled: bool,
) -> Result<(), ActionError> {
    if !is_valid_timer_unit(unit) {
        return Err(ActionError::InvalidUnit);
    }
    if scope == ServiceScope::System
        && !is_root()
        && let Some(res) =
            crate::privileged::try_timer_toggle(unit, unit_file_state, is_static, enabled)
    {
        return res;
    }

    let privileged = scope == ServiceScope::System;
    let user_flag = if scope == ServiceScope::User {
        "--user "
    } else {
        ""
    };

    if enabled {
        if unit_file_state == "masked-runtime" || unit_file_state == "masked" {
            let runtime_flag = if unit_file_state == "masked-runtime" {
                "--runtime "
            } else {
                ""
            };
            let script = format!(
                "systemctl {user_flag}unmask {runtime_flag}-- \"$1\" && \
                 if [ \"$(systemctl {user_flag}show -p UnitFileState --value -- \"$1\" 2>/dev/null)\" = \"static\" ]; then \
                     systemctl {user_flag}start -- \"$1\"; \
                 else \
                     systemctl {user_flag}enable --now -- \"$1\"; \
                 fi"
            );
            return run_command(privileged, "/bin/sh", &["-c", &script, "_", unit]);
        }

        let verb_args: Vec<&str> = if is_static {
            vec!["start", "--", unit]
        } else {
            vec!["enable", "--now", "--", unit]
        };
        return run_systemctl_action(scope, &verb_args);
    }

    if is_static {
        run_systemctl_action(scope, &["mask", "--now", "--", unit])
    } else if unit_file_state == "enabled-runtime" {
        run_systemctl_action(scope, &["disable", "--runtime", "--now", "--", unit])
    } else {
        run_systemctl_action(scope, &["disable", "--now", "--", unit])
    }
}

fn run_systemctl_action(scope: ServiceScope, args: &[&str]) -> Result<(), ActionError> {
    match scope {
        ServiceScope::System => run_command(true, "systemctl", args),
        ServiceScope::User => {
            let mut full = Vec::with_capacity(args.len() + 1);
            full.push("--user");
            full.extend_from_slice(args);
            run_command(false, "systemctl", &full)
        }
    }
}

fn delete_custom_timer(
    scope: ServiceScope,
    unit: &str,
    fragment_path: &Path,
    is_system: bool,
) -> Result<(), ActionError> {
    if !is_custom_timer_path(scope, fragment_path, unit) {
        return Err(ActionError::AccessDenied(
            "仅支持删除用户自建定时器".to_owned(),
        ));
    }
    if fragment_path.symlink_metadata().is_err() {
        return Err(ActionError::NotFound);
    }
    let path_str = fragment_path.to_str().ok_or(ActionError::InvalidUnit)?;

    if is_system || scope == ServiceScope::System {
        if !is_root()
            && let Some(res) = crate::privileged::try_timer_delete(unit, path_str)
        {
            return res;
        }
        let script = "\
            systemctl stop -- \"$1\" 2>/dev/null || true; \
            systemctl disable -- \"$1\" 2>/dev/null || true; \
            rm -f -- \"$2\" && \
            systemctl daemon-reload && \
            { systemctl reset-failed -- \"$1\" 2>/dev/null || true; }";
        return run_command(true, "/bin/sh", &["-c", script, "_", unit, path_str]);
    }

    let script = "\
        systemctl --user stop -- \"$1\" 2>/dev/null || true; \
        systemctl --user disable -- \"$1\" 2>/dev/null || true; \
        rm -f -- \"$2\" && \
        systemctl --user daemon-reload && \
        { systemctl --user reset-failed -- \"$1\" 2>/dev/null || true; }";
    run_command(false, "/bin/sh", &["-c", script, "_", unit, path_str])
}

// ---------------------------------------------------------------------------
// Cron (@reboot)
// ---------------------------------------------------------------------------

fn parse_cron_path_assignment(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, val) = trimmed.split_once('=')?;
    if key.trim() != "PATH" {
        return None;
    }
    let val = val.trim();
    let unquoted = val
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(val);
    Some(unquoted.to_owned())
}

fn default_system_cron_path(path_env: Option<&OsStr>) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = path_env
        .map(|p| {
            env::split_paths(p)
                .filter(|d| !d.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    for sbin in ["/usr/local/sbin", "/usr/sbin", "/sbin"] {
        let p = PathBuf::from(sbin);
        if !dirs.iter().any(|d| d == &p) {
            dirs.push(p);
        }
    }
    env::join_paths(dirs).unwrap_or_else(|_| {
        std::ffi::OsString::from("/usr/local/sbin:/usr/sbin:/sbin:/usr/local/bin:/usr/bin:/bin")
    })
}

fn parse_user_cron_line(raw_line: &str) -> Option<(String, bool, String)> {
    let trimmed = raw_line.trim();
    let (disabled, after_prefix) = if let Some(rest) = trimmed.strip_prefix(CRON_DISABLED_PREFIX) {
        (true, rest.trim_start())
    } else {
        (false, trimmed)
    };
    let prefix = after_prefix.get(..7)?;
    if !prefix.eq_ignore_ascii_case("@reboot") {
        return None;
    }
    let rest = &after_prefix[7..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let cmd = rest.trim();
    if cmd.is_empty() {
        return None;
    }
    let normalized = format!("@reboot {cmd}");
    Some((normalized, disabled, cmd.to_owned()))
}

fn parse_system_cron_line(raw_line: &str) -> Option<(String, bool, String, String)> {
    let trimmed = raw_line.trim();
    let (disabled, after_prefix) = if let Some(rest) = trimmed.strip_prefix(CRON_DISABLED_PREFIX) {
        (true, rest.trim_start())
    } else {
        (false, trimmed)
    };
    let prefix = after_prefix.get(..7)?;
    if !prefix.eq_ignore_ascii_case("@reboot") {
        return None;
    }
    let rest = &after_prefix[7..];
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let split_idx = rest.find(char::is_whitespace)?;
    let user = &rest[..split_idx];
    let cmd = rest[split_idx..].trim();
    if user.is_empty() || cmd.is_empty() {
        return None;
    }
    let normalized = format!("@reboot {user} {cmd}");
    Some((normalized, disabled, user.to_owned(), cmd.to_owned()))
}

fn read_user_crontab_text() -> Result<String, ActionError> {
    let output = Command::new("crontab")
        .arg("-l")
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ActionError::Failed(format!("无法读取用户 crontab：{e}")))?;

    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let lower = stderr.to_lowercase();
    if lower.contains("no crontab for")
        || (output.status.code() == Some(1) && stderr.trim().is_empty())
    {
        return Ok(String::new());
    }

    Err(ActionError::Failed(stderr.trim().to_owned()))
}

fn collect_user_cron(path_env: Option<&OsStr>) -> Vec<CollectedItem> {
    let Ok(text) = read_user_crontab_text() else {
        return Vec::new();
    };
    parse_user_cron_entries(&text, path_env)
}

fn parse_user_cron_entries(text: &str, path_env: Option<&OsStr>) -> Vec<CollectedItem> {
    let mut out = Vec::new();
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let mut seen_raw_lines: HashMap<String, usize> = HashMap::new();
    let mut current_path: Option<std::ffi::OsString> = path_env.map(OsStr::to_os_string);

    for raw in text.lines() {
        let raw_line = raw.trim_end_matches('\r').to_owned();
        if let Some(new_path) = parse_cron_path_assignment(&raw_line) {
            current_path = (!new_path.is_empty()).then(|| std::ffi::OsString::from(new_path));
            continue;
        }
        let Some((normalized, disabled, cmd)) = parse_user_cron_line(&raw_line) else {
            continue;
        };

        let occ_entry = seen_raw_lines.entry(raw_line.clone()).or_insert(0);
        let occurrence = *occ_entry;
        *occ_entry += 1;

        let (exec_path, exists, file_location) =
            resolve_executable(None, &cmd, false, current_path.as_deref());
        let icon_key = icon_key_from_binary(exec_path.as_deref());
        let name = exec_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            .or_else(|| cmd.split_whitespace().next())
            .unwrap_or("cron")
            .to_owned();

        let base_id = format!("cron:user:{normalized}");
        let count = seen_ids.entry(base_id.clone()).or_insert(0);
        *count += 1;
        let id = if *count == 1 {
            base_id
        } else {
            format!("{base_id}#{count}")
        };

        out.push(CollectedItem {
            item: StartupItem {
                id,
                name,
                entry: normalized.clone(),
                publisher: None,
                enabled: !disabled,
                blocked: None,
                location: StartupLocation::UserCron,
                command: cmd,
                exec_path,
                exists,
                file_location,
                icon_key,
                deletable: true,
                delete_target: Some(DeleteTarget::UserCron {
                    raw_line: raw_line.clone(),
                    entry: normalized,
                    occurrence,
                }),
                toggle_target: ToggleTarget::UserCron {
                    raw_line,
                    disabled,
                    occurrence,
                },
            },
            source_path: None,
        });
    }
    out
}

fn is_cron_backup_filename(name: &str) -> bool {
    name.ends_with('~')
        || name.ends_with(".dpkg-old")
        || name.ends_with(".dpkg-dist")
        || name.ends_with(".dpkg-new")
        || name.ends_with(".dpkg-tmp")
        || name.ends_with(".rpmnew")
        || name.ends_with(".rpmsave")
}

fn system_cron_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let crontab = PathBuf::from("/etc/crontab");
    if crontab.is_file() {
        files.push(crontab);
    }
    if let Ok(entries) = fs::read_dir("/etc/cron.d") {
        let mut dir_files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if name.starts_with('.') || name == ".placeholder" || is_cron_backup_filename(name) {
                continue;
            }
            if path.is_file() {
                dir_files.push(path);
            }
        }
        dir_files.sort();
        files.extend(dir_files);
    }
    files
}

fn collect_system_cron(path_env: Option<&OsStr>) -> Vec<CollectedItem> {
    let mut out = Vec::new();
    for file in system_cron_files() {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        out.extend(parse_system_cron_entries(&file, &text, path_env));
    }
    out
}

fn parse_system_cron_entries(
    file: &Path,
    text: &str,
    path_env: Option<&OsStr>,
) -> Vec<CollectedItem> {
    let mut out = Vec::new();
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let mut seen_raw_lines: HashMap<String, usize> = HashMap::new();
    let mut current_path = default_system_cron_path(path_env);
    let file_str = file.to_string_lossy().into_owned();

    for raw in text.lines() {
        let raw_line = raw.trim_end_matches('\r').to_owned();
        if let Some(new_path) = parse_cron_path_assignment(&raw_line) {
            current_path = if new_path.is_empty() {
                default_system_cron_path(path_env)
            } else {
                std::ffi::OsString::from(new_path)
            };
            continue;
        }
        let Some((normalized, disabled, _user, cmd)) = parse_system_cron_line(&raw_line) else {
            continue;
        };

        let occ_entry = seen_raw_lines.entry(raw_line.clone()).or_insert(0);
        let occurrence = *occ_entry;
        *occ_entry += 1;

        let (exec_path, exists, file_location) =
            resolve_executable(None, &cmd, false, Some(current_path.as_os_str()));
        let icon_key = icon_key_from_binary(exec_path.as_deref());
        let name = exec_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            .or_else(|| cmd.split_whitespace().next())
            .unwrap_or("cron")
            .to_owned();

        let base_id = format!("cron:system:{file_str}:{normalized}");
        let count = seen_ids.entry(base_id.clone()).or_insert(0);
        *count += 1;
        let id = if *count == 1 {
            base_id
        } else {
            format!("{base_id}#{count}")
        };

        out.push(CollectedItem {
            item: StartupItem {
                id,
                name,
                entry: normalized,
                publisher: None,
                enabled: !disabled,
                blocked: None,
                location: StartupLocation::SystemCron,
                command: cmd,
                exec_path,
                exists,
                file_location,
                icon_key,
                deletable: false,
                delete_target: None,
                toggle_target: ToggleTarget::SystemCron {
                    file: file.to_path_buf(),
                    raw_line,
                    disabled,
                    occurrence,
                },
            },
            source_path: Some(file_str.clone()),
        });
    }
    out
}

fn toggle_cron_line_text(raw_line: &str, enable: bool) -> String {
    if enable {
        if let Some(rest) = raw_line.trim_start().strip_prefix(CRON_DISABLED_PREFIX) {
            rest.trim_start().to_owned()
        } else {
            raw_line.to_owned()
        }
    } else if !raw_line.trim_start().starts_with(CRON_DISABLED_PREFIX) {
        format!("{CRON_DISABLED_PREFIX} {}", raw_line.trim_start())
    } else {
        raw_line.to_owned()
    }
}

fn toggle_cron_line(
    content: &str,
    raw_line: &str,
    enable: bool,
    occurrence: usize,
) -> Result<String, ActionError> {
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect();
    let idx = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.as_str() == raw_line)
        .nth(occurrence)
        .map(|(i, _)| i)
        .ok_or(ActionError::NotFound)?;

    lines[idx] = toggle_cron_line_text(&lines[idx], enable);

    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

fn remove_cron_line(
    content: &str,
    raw_line: &str,
    occurrence: usize,
) -> Result<String, ActionError> {
    let mut lines: Vec<String> = content
        .lines()
        .map(|l| l.trim_end_matches('\r').to_owned())
        .collect();
    let idx = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.as_str() == raw_line)
        .nth(occurrence)
        .map(|(i, _)| i)
        .ok_or(ActionError::NotFound)?;
    lines.remove(idx);

    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

fn write_user_crontab(content: &str) -> Result<(), ActionError> {
    run_command_with_stdin(false, "crontab", &["-"], content)
}

fn toggle_user_cron(
    raw_line: &str,
    disabled: bool,
    enabled: bool,
    occurrence: usize,
) -> Result<(), ActionError> {
    if (enabled && !disabled) || (!enabled && disabled) {
        return Ok(());
    }
    let content = read_user_crontab_text()?;
    let updated = toggle_cron_line(&content, raw_line, enabled, occurrence)?;
    write_user_crontab(&updated)
}

fn delete_user_cron(raw_line: &str, occurrence: usize) -> Result<(), ActionError> {
    let content = read_user_crontab_text()?;
    let updated = remove_cron_line(&content, raw_line, occurrence)?;
    write_user_crontab(&updated)
}

fn is_valid_system_cron_file(file: &Path) -> bool {
    if has_unsafe_path_components(file) {
        return false;
    }
    if file == Path::new("/etc/crontab") {
        return true;
    }
    if file.parent() != Some(Path::new("/etc/cron.d")) {
        return false;
    }
    file.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|name| is_safe_filename(name) && !is_cron_backup_filename(name))
}

const SYSTEM_CRON_TOGGLE_SCRIPT: &str = "\
    dir=$(dirname -- \"$1\"); \
    base=$(basename -- \"$1\"); \
    tmp=$(mktemp \"$dir/.${base}.tmp.XXXXXX\") || exit 1; \
    trap 'rm -f -- \"$tmp\"' EXIT; \
    export ARGUS_OLD=\"$2\" ARGUS_NEW=\"$3\" ARGUS_OCC=\"$4\"; \
    awk 'BEGIN { old = ENVIRON[\"ARGUS_OLD\"]; repl = ENVIRON[\"ARGUS_NEW\"]; occ = ENVIRON[\"ARGUS_OCC\"] + 0; count = 0; replaced = 0 } \
         { line = $0; sub(/\\r$/, \"\", line); if (!replaced && line == old) { count++; if (count == occ) { print repl; replaced = 1; next } } print $0 } \
         END { if (!replaced) exit 42 }' \"$1\" > \"$tmp\"; \
    rc=$?; \
    if [ \"$rc\" -eq 42 ]; then echo \"cron entry not found\" >&2; exit 42; fi; \
    if [ \"$rc\" -ne 0 ]; then exit \"$rc\"; fi; \
    [ -s \"$tmp\" ] || exit 1; \
    chmod --reference=\"$1\" \"$tmp\" && (chown --reference=\"$1\" \"$tmp\" 2>/dev/null || true) && mv -f -- \"$tmp\" \"$1\"";

fn toggle_system_cron(
    file: &Path,
    raw_line: &str,
    disabled: bool,
    enabled: bool,
    occurrence: usize,
) -> Result<(), ActionError> {
    if !is_valid_system_cron_file(file) {
        return Err(ActionError::AccessDenied(
            "不支持修改该系统计划任务文件".to_owned(),
        ));
    }
    if (enabled && !disabled) || (!enabled && disabled) {
        return Ok(());
    }
    if is_root() {
        let content =
            fs::read_to_string(file).map_err(|e| map_io_error("读取系统计划任务失败", e))?;
        let updated = toggle_cron_line(&content, raw_line, enabled, occurrence)?;
        return write_file_atomic(file, &updated, true);
    }

    if let Some(res) =
        crate::privileged::try_system_cron_toggle(file, raw_line, enabled, occurrence)
    {
        return res;
    }

    let file_str = file.to_str().ok_or(ActionError::InvalidUnit)?;
    let new_line = toggle_cron_line_text(raw_line, enabled);
    let occ_arg = (occurrence + 1).to_string();
    run_command(
        true,
        "/bin/sh",
        &[
            "-c",
            SYSTEM_CRON_TOGGLE_SCRIPT,
            "_",
            file_str,
            raw_line,
            &new_line,
            &occ_arg,
        ],
    )
}

// ---------------------------------------------------------------------------
// Command execution helpers
// ---------------------------------------------------------------------------

fn map_io_error(prefix: &str, err: std::io::Error) -> ActionError {
    match err.kind() {
        std::io::ErrorKind::NotFound => ActionError::NotFound,
        std::io::ErrorKind::PermissionDenied => ActionError::AccessDenied(err.to_string()),
        _ => ActionError::Failed(format!("{prefix}：{err}")),
    }
}

fn run_command(privileged: bool, program: &str, args: &[&str]) -> Result<(), ActionError> {
    run_command_inner(privileged, program, args, None)
}

fn run_command_with_stdin(
    privileged: bool,
    program: &str,
    args: &[&str],
    stdin_data: &str,
) -> Result<(), ActionError> {
    run_command_inner(privileged, program, args, Some(stdin_data))
}

fn run_command_inner(
    privileged: bool,
    program: &str,
    args: &[&str],
    stdin_data: Option<&str>,
) -> Result<(), ActionError> {
    let cmd = if privileged && !is_root() {
        let mut c = Command::new("/usr/bin/pkexec");
        c.arg(program);
        c.args(args);
        c
    } else {
        let mut c = Command::new(program);
        c.args(args);
        c
    };
    run_prepared_command(cmd, privileged, stdin_data)
}

fn run_prepared_command(
    mut cmd: Command,
    privileged: bool,
    stdin_data: Option<&str>,
) -> Result<(), ActionError> {
    cmd.env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if stdin_data.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| ActionError::Failed(format!("无法执行命令：{e}")))?;

    let mut write_err = None;
    if let Some(data) = stdin_data
        && let Some(mut stdin) = child.stdin.take()
    {
        if let Err(err) = stdin.write_all(data.as_bytes())
            && err.kind() != std::io::ErrorKind::BrokenPipe
        {
            write_err = Some(err);
        }
        drop(stdin);
    }

    let output = child
        .wait_with_output()
        .map_err(|e| ActionError::Failed(format!("等待命令执行失败：{e}")))?;

    if output.status.success() {
        if let Some(err) = write_err {
            return Err(ActionError::Failed(format!("写入命令输入失败：{err}")));
        }
        return Ok(());
    }

    let code = output.status.code();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let lower = stderr.to_lowercase();

    if privileged
        && (code == Some(126)
            || lower.contains("dismissed")
            || lower.contains("authentication dialogue was closed"))
    {
        return Err(ActionError::AuthCancelled);
    }

    if privileged
        && !is_root()
        && code == Some(127)
        && (lower.contains("not authorized")
            || lower.contains("authentication")
            || lower.contains("permission")
            || stderr.is_empty())
    {
        return Err(ActionError::AccessDenied(stderr));
    }

    if lower.contains("not authorized")
        || lower.contains("access denied")
        || lower.contains("permission denied")
        || lower.contains("interactive authentication required")
    {
        return Err(ActionError::AccessDenied(stderr));
    }

    if lower.contains("not found")
        || lower.contains("could not be found")
        || lower.contains("no such file")
    {
        return Err(ActionError::NotFound);
    }

    if stderr.is_empty() {
        Err(ActionError::Failed(format!(
            "命令执行失败：{}",
            output.status
        )))
    } else {
        Err(ActionError::Failed(stderr))
    }
}

// ---------------------------------------------------------------------------
// Publisher resolution
// ---------------------------------------------------------------------------

fn clean_maintainer(raw: &str) -> Option<String> {
    let without_email = if let Some(start) = raw.find('<') {
        if let Some(rel_end) = raw[start..].find('>') {
            format!("{}{}", &raw[..start], &raw[start + rel_end + 1..])
        } else {
            raw[..start].to_owned()
        }
    } else {
        raw.to_owned()
    };
    let trimmed = without_email.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn usrmerge_alternate(path: &str) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/usr/bin/") {
        Some(format!("/bin/{rest}"))
    } else if let Some(rest) = path.strip_prefix("/bin/") {
        Some(format!("/usr/bin/{rest}"))
    } else if let Some(rest) = path.strip_prefix("/usr/sbin/") {
        Some(format!("/sbin/{rest}"))
    } else if let Some(rest) = path.strip_prefix("/sbin/") {
        Some(format!("/usr/sbin/{rest}"))
    } else if let Some(rest) = path.strip_prefix("/usr/lib/") {
        Some(format!("/lib/{rest}"))
    } else {
        path.strip_prefix("/lib/")
            .map(|rest| format!("/usr/lib/{rest}"))
    }
}

fn batch_resolve_publishers(paths: &[String], cache: &mut HashMap<String, Option<String>>) {
    for p in paths {
        cache.entry(p.clone()).or_insert(None);
    }

    if Path::new("/usr/bin/dpkg").is_file() && Path::new("/usr/bin/dpkg-query").is_file() {
        resolve_via_dpkg(paths, cache);
    } else if Path::new("/usr/bin/rpm").is_file() {
        resolve_via_rpm(paths, cache);
    } else if Path::new("/usr/bin/pacman").is_file() {
        resolve_via_pacman(paths, cache);
    }
}

fn has_glob_meta(path: &str) -> bool {
    path.chars().any(|c| matches!(c, '*' | '?' | '[' | ']'))
}

fn build_usrmerge_query_map(
    paths: &[String],
    skip_globs: bool,
) -> (HashMap<String, Vec<String>>, Vec<String>) {
    let mut query_to_originals: HashMap<String, Vec<String>> = HashMap::new();
    let mut query_paths = Vec::new();
    for orig in paths {
        if skip_globs && has_glob_meta(orig) {
            continue;
        }
        query_to_originals
            .entry(orig.clone())
            .or_default()
            .push(orig.clone());
        query_paths.push(orig.clone());
        if let Some(alt) = usrmerge_alternate(orig) {
            if skip_globs && has_glob_meta(&alt) {
                continue;
            }
            query_to_originals
                .entry(alt.clone())
                .or_default()
                .push(orig.clone());
            query_paths.push(alt);
        }
    }
    (query_to_originals, query_paths)
}

fn parse_dpkg_s_output(
    stdout: &str,
    query_to_originals: &HashMap<String, Vec<String>>,
    path_to_pkg: &mut HashMap<String, String>,
    unique_pkgs: &mut HashSet<String>,
) {
    for line in stdout.lines() {
        if line.starts_with("diversion ") || line.starts_with("local diversion ") {
            continue;
        }
        let Some((pkg_part, file_part)) = line.split_once(": ") else {
            continue;
        };
        let file_part = file_part.trim();
        if !file_part.starts_with('/') {
            continue;
        }
        let pkg = pkg_part.split(',').next().unwrap_or("").trim();
        if pkg.is_empty() || pkg.contains(' ') {
            continue;
        }
        if let Some(originals) = query_to_originals.get(file_part) {
            for orig in originals {
                path_to_pkg
                    .entry(orig.clone())
                    .or_insert_with(|| pkg.to_owned());
            }
            unique_pkgs.insert(pkg.to_owned());
        }
    }
}

fn parse_dpkg_query_output(stdout: &str, pkg_to_maintainer: &mut HashMap<String, Option<String>>) {
    for line in stdout.lines() {
        let Some((pkg, maint)) = line.split_once('\t') else {
            continue;
        };
        let bin_pkg = pkg.trim();
        if bin_pkg.is_empty() {
            continue;
        }
        let cleaned = clean_maintainer(maint);
        pkg_to_maintainer.insert(bin_pkg.to_owned(), cleaned.clone());
        if let Some((base, _)) = bin_pkg.split_once(':') {
            pkg_to_maintainer.entry(base.to_owned()).or_insert(cleaned);
        }
    }
}

#[cfg(test)]
fn resolve_dpkg_publishers_from_maps(
    paths: &[String],
    dpkg_s_outputs: &[&str],
    dpkg_query_outputs: &[&str],
    cache: &mut HashMap<String, Option<String>>,
) {
    let (query_to_originals, _) = build_usrmerge_query_map(paths, true);
    let mut path_to_pkg = HashMap::new();
    let mut unique_pkgs = HashSet::new();
    for out in dpkg_s_outputs {
        parse_dpkg_s_output(out, &query_to_originals, &mut path_to_pkg, &mut unique_pkgs);
    }
    let mut pkg_to_maintainer = HashMap::new();
    for out in dpkg_query_outputs {
        parse_dpkg_query_output(out, &mut pkg_to_maintainer);
    }
    for (orig, pkg) in path_to_pkg {
        let maint = pkg_to_maintainer.get(&pkg).or_else(|| {
            pkg.split_once(':')
                .and_then(|(base, _)| pkg_to_maintainer.get(base))
        });
        if let Some(Some(m)) = maint {
            cache.insert(orig, Some(m.clone()));
        }
    }
}

fn resolve_via_dpkg(paths: &[String], cache: &mut HashMap<String, Option<String>>) {
    let (query_to_originals, query_paths) = build_usrmerge_query_map(paths, true);
    if query_paths.is_empty() {
        return;
    }

    let mut path_to_pkg: HashMap<String, String> = HashMap::new();
    let mut unique_pkgs: HashSet<String> = HashSet::new();

    for chunk in query_paths.chunks(SHOW_CHUNK_SIZE) {
        let Ok(output) = Command::new("/usr/bin/dpkg")
            .arg("-S")
            .arg("--")
            .args(chunk)
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", "C")
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_dpkg_s_output(
            &stdout,
            &query_to_originals,
            &mut path_to_pkg,
            &mut unique_pkgs,
        );
    }

    if unique_pkgs.is_empty() {
        return;
    }

    let pkg_list: Vec<String> = unique_pkgs.into_iter().collect();
    let mut pkg_to_maintainer: HashMap<String, Option<String>> = HashMap::new();
    for chunk in pkg_list.chunks(SHOW_CHUNK_SIZE) {
        let Ok(output) = Command::new("/usr/bin/dpkg-query")
            .args(["-W", "-f=${binary:Package}\t${Maintainer}\n", "--"])
            .args(chunk)
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", "C")
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_dpkg_query_output(&stdout, &mut pkg_to_maintainer);
    }

    for (orig, pkg) in path_to_pkg {
        let maint = pkg_to_maintainer.get(&pkg).or_else(|| {
            pkg.split_once(':')
                .and_then(|(base, _)| pkg_to_maintainer.get(base))
        });
        if let Some(Some(m)) = maint {
            cache.insert(orig, Some(m.clone()));
        }
    }
}

fn resolve_via_rpm(paths: &[String], cache: &mut HashMap<String, Option<String>>) {
    for orig in paths {
        let Ok(output) = Command::new("/usr/bin/rpm")
            .args(["-qf", "--qf", "%{VENDOR}\n", "--", orig])
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", "C")
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed == "(none)" {
                continue;
            }
            if let Some(cleaned) = clean_maintainer(trimmed) {
                cache.insert(orig.clone(), Some(cleaned));
                break;
            }
        }
    }
}

fn parse_pacman_qo_output(
    stdout: &str,
    query_to_originals: &HashMap<String, Vec<String>>,
    path_to_pkg: &mut HashMap<String, String>,
    pkgs: &mut HashSet<String>,
) {
    for line in stdout.lines() {
        let Some((owned_path, right)) = line.rsplit_once(" is owned by ") else {
            continue;
        };
        let Some(pkg) = right.split_whitespace().next() else {
            continue;
        };
        let owned_path = owned_path.trim();
        if let Some(originals) = query_to_originals.get(owned_path) {
            for orig in originals {
                path_to_pkg
                    .entry(orig.clone())
                    .or_insert_with(|| pkg.to_owned());
            }
            pkgs.insert(pkg.to_owned());
        }
    }
}

fn resolve_via_pacman(paths: &[String], cache: &mut HashMap<String, Option<String>>) {
    let (query_to_originals, query_paths) = build_usrmerge_query_map(paths, false);
    let mut path_to_pkg: HashMap<String, String> = HashMap::new();
    let mut pkgs: HashSet<String> = HashSet::new();

    for chunk in query_paths.chunks(SHOW_CHUNK_SIZE) {
        let Ok(output) = Command::new("/usr/bin/pacman")
            .args(["-Qo", "--"])
            .args(chunk)
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", "C")
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_pacman_qo_output(&stdout, &query_to_originals, &mut path_to_pkg, &mut pkgs);
    }

    if pkgs.is_empty() {
        return;
    }

    let pkg_list: Vec<String> = pkgs.into_iter().collect();
    let mut pkg_to_packager: HashMap<String, Option<String>> = HashMap::new();
    for chunk in pkg_list.chunks(SHOW_CHUNK_SIZE) {
        let Ok(output) = Command::new("/usr/bin/pacman")
            .args(["-Qi", "--"])
            .args(chunk)
            .env_remove("LC_ALL")
            .env("LC_MESSAGES", "C")
            .stdin(Stdio::null())
            .output()
        else {
            continue;
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut cur_name = String::new();
        for line in stdout.lines() {
            if line.trim().is_empty() {
                cur_name.clear();
                continue;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            if key == "Name" {
                cur_name = val.to_owned();
            } else if key == "Packager" && !cur_name.is_empty() {
                pkg_to_packager.insert(cur_name.clone(), clean_maintainer(val));
            }
        }
    }

    for (orig, pkg) in path_to_pkg {
        if let Some(packager) = pkg_to_packager.get(&pkg)
            && packager.is_some()
        {
            cache.insert(orig, packager.clone());
        }
    }
}

fn fallback_reverse_dns_publisher(entry: &str, icon_key: Option<&str>, id: &str) -> Option<String> {
    let candidates = [entry, icon_key.unwrap_or(""), id];
    for raw in candidates {
        let lower = raw.to_ascii_lowercase();
        for candidate in lower.split(':') {
            if candidate.starts_with("org.kde.") {
                return Some("KDE".to_owned());
            }
            if candidate.starts_with("org.gnome.") {
                return Some("GNOME".to_owned());
            }
            if candidate.starts_with("org.mozilla.") {
                return Some("Mozilla".to_owned());
            }
            if candidate.starts_with("org.freedesktop.") {
                return Some("freedesktop.org".to_owned());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Marks persistence (pins & notes)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct StartupMark {
    pinned: bool,
    note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct StartupMarks {
    path: PathBuf,
    entries: BTreeMap<String, StartupMark>,
    load_failed: bool,
    rev: u64,
}

impl StartupMarks {
    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn normalize_note(raw: &str) -> Option<String> {
        let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            return None;
        }
        let truncated: String = collapsed.chars().take(NOTE_MAX_CHARS).collect();
        let trimmed = truncated.trim_end().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    }

    pub fn default_path() -> PathBuf {
        if let Some(dir) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(dir).join("argus").join("startup_marks.json");
        }
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".config")
                .join("argus")
                .join("startup_marks.json");
        }
        PathBuf::from(".config/argus/startup_marks.json")
    }

    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    #[cfg(test)]
    pub fn from_path_for_test(path: PathBuf) -> Self {
        Self::load_from(path)
    }

    pub fn load_from(path: PathBuf) -> Self {
        let mut entries = BTreeMap::new();
        let mut load_failed = false;

        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => {
                    for (key, value) in map {
                        let Some(obj) = value.as_object() else {
                            continue;
                        };
                        let pinned = obj.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                        let note = obj
                            .get("note")
                            .and_then(Value::as_str)
                            .and_then(Self::normalize_note);
                        if pinned || note.is_some() {
                            entries.insert(key, StartupMark { pinned, note });
                        }
                    }
                }
                Ok(_) | Err(_) => {
                    load_failed = true;
                }
            },
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                load_failed = true;
            }
            Err(_) => {}
        }

        Self {
            path,
            entries,
            load_failed,
            rev: 0,
        }
    }

    fn save(&self) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有启动项标记文件，已取消覆盖保存".to_owned());
        }

        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        let mut root = Map::new();
        for (key, mark) in &self.entries {
            if !mark.pinned && mark.note.is_none() {
                continue;
            }
            let mut obj = Map::new();
            obj.insert("pinned".to_owned(), Value::Bool(mark.pinned));
            if let Some(note) = &mark.note {
                obj.insert("note".to_owned(), Value::String(note.clone()));
            }
            root.insert(key.clone(), Value::Object(obj));
        }

        let mut json =
            serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;
        json.push('\n');
        write_file_atomic(&self.path, &json, false).map_err(|e| e.message())
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|mark| mark.pinned)
    }

    pub fn note(&self, id: &str) -> Option<&str> {
        self.entries.get(id).and_then(|mark| mark.note.as_deref())
    }

    pub fn toggle_pin(&mut self, id: &str) -> Result<bool, String> {
        if self.load_failed {
            return Err("无法读取原有启动项标记文件，已取消覆盖保存".to_owned());
        }
        let prev = self.entries.get(id).cloned();
        let entry = self.entries.entry(id.to_owned()).or_default();
        entry.pinned = !entry.pinned;
        let new_state = entry.pinned;
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(id);
        }
        if let Err(err) = self.save() {
            if let Some(old) = prev {
                self.entries.insert(id.to_owned(), old);
            } else {
                self.entries.remove(id);
            }
            return Err(err);
        }
        self.rev += 1;
        Ok(new_state)
    }

    pub fn set_note(&mut self, id: &str, note: &str) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有启动项标记文件，已取消覆盖保存".to_owned());
        }
        let prev = self.entries.get(id).cloned();
        let normalized = Self::normalize_note(note);
        let entry = self.entries.entry(id.to_owned()).or_default();
        entry.note = normalized;
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(id);
        }
        if let Err(err) = self.save() {
            if let Some(old) = prev {
                self.entries.insert(id.to_owned(), old);
            } else {
                self.entries.remove(id);
            }
            return Err(err);
        }
        self.rev += 1;
        Ok(())
    }

    pub fn clear_note(&mut self, id: &str) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有启动项标记文件，已取消覆盖保存".to_owned());
        }
        if let Some(entry) = self.entries.get_mut(id) {
            if entry.note.is_none() {
                return Ok(());
            }
            let prev = Some(entry.clone());
            entry.note = None;
            if !entry.pinned {
                self.entries.remove(id);
            }
            if let Err(err) = self.save() {
                if let Some(old) = prev {
                    self.entries.insert(id.to_owned(), old);
                }
                return Err(err);
            }
            self.rev += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    struct TempDirGuard {
        path: PathBuf,
    }

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "argus-startup-test-{prefix}-{}-{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_exec(path: &Path, content: &str) {
        fs::write(path, content).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn desktop_entry_parsing_and_filtering() {
        let raw = "\
# Leading comment
[Desktop Entry]
Type=Application
Name=English App
Name[zh]=中文应用
Name[zh_CN]=简体中文应用
Exec=/usr/bin/demo --tray %u
TryExec=demo
Icon=demo-icon
Hidden=false
X-GNOME-Autostart-enabled=false
OnlyShowIn=KDE;GNOME;
NotShowIn=XFCE;
X-Flatpak=org.example.Demo

[Desktop Action Quit]
Name=Quit
Exec=/usr/bin/demo --quit
Hidden=true
";
        let entry = parse_desktop_entry(raw);
        assert_eq!(entry.entry_type.as_deref(), Some("Application"));
        assert_eq!(entry.display_name("demo.desktop"), "简体中文应用");
        assert_eq!(entry.exec.as_deref(), Some("/usr/bin/demo --tray %u"));
        assert_eq!(entry.try_exec.as_deref(), Some("demo"));
        assert_eq!(entry.icon.as_deref(), Some("demo-icon"));
        assert_eq!(entry.hidden, Some(false));
        assert_eq!(entry.gnome_autostart_enabled, Some(false));
        assert!(!entry.is_enabled());
        assert_eq!(entry.x_flatpak.as_deref(), Some("org.example.Demo"));

        assert!(matches_current_desktop(
            entry.only_show_in.as_deref(),
            entry.not_show_in.as_deref(),
            "ubuntu:gnome"
        ));
        assert!(!matches_current_desktop(
            entry.only_show_in.as_deref(),
            entry.not_show_in.as_deref(),
            "XFCE"
        ));
        assert!(!matches_current_desktop(
            entry.only_show_in.as_deref(),
            entry.not_show_in.as_deref(),
            "LXQt"
        ));
        assert!(matches_current_desktop(
            entry.only_show_in.as_deref(),
            entry.not_show_in.as_deref(),
            ""
        ));

        let zh_only = parse_desktop_entry("[Desktop Entry]\nName=Fallback\nName[zh]=中文\n");
        assert_eq!(zh_only.display_name("foo.desktop"), "中文");
    }

    #[test]
    fn system_and_user_desktop_override_merging_and_orphan_skip() {
        let dir = TempDirGuard::new("xdg-merge");
        let sys_dir = dir.path.join("sys");
        let usr_dir = dir.path.join("usr");
        let bin_dir = dir.path.join("bin");
        fs::create_dir_all(&sys_dir).unwrap();
        fs::create_dir_all(&usr_dir).unwrap();
        fs::create_dir_all(&bin_dir).unwrap();

        let real_bin = bin_dir.join("tracker");
        write_exec(&real_bin, "#!/bin/sh\n");

        fs::write(
            sys_dir.join("tracker.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Tracker Miner\nExec={} --start\nIcon=tracker\n",
                real_bin.display()
            ),
        )
        .unwrap();

        // Minimal override only disabling the system entry.
        fs::write(
            usr_dir.join("tracker.desktop"),
            "[Desktop Entry]\nHidden=true\n",
        )
        .unwrap();

        // Orphaned user-only uninstalled shadow should be skipped.
        fs::write(
            usr_dir.join("uninstalled.desktop"),
            "[Desktop Entry]\nType=Application\nHidden=true\n",
        )
        .unwrap();

        // Flatpak user entry should be non-deletable and FlatpakAutostart.
        fs::write(
            usr_dir.join("org.gnome.App.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=Flatpak App\nExec={} --fp\nX-Flatpak=org.gnome.App\n",
                real_bin.display()
            ),
        )
        .unwrap();

        let path_env = OsString::from(bin_dir.as_os_str());
        let collected =
            collect_autostart_entries(Some(&usr_dir), &[sys_dir.clone()], "GNOME", Some(&path_env));

        assert_eq!(collected.len(), 2);

        let sys_item = collected
            .iter()
            .find(|c| c.item.entry == "tracker.desktop")
            .expect("merged system item")
            .item
            .clone();
        assert_eq!(sys_item.id, "autostart:system:tracker.desktop");
        assert_eq!(sys_item.name, "Tracker Miner");
        assert_eq!(sys_item.location, StartupLocation::SystemAutostart);
        assert!(!sys_item.enabled);
        assert!(sys_item.exists);
        assert_eq!(sys_item.icon_key.as_deref(), Some("tracker"));
        assert!(!sys_item.deletable);

        let fp_item = collected
            .iter()
            .find(|c| c.item.entry == "org.gnome.App.desktop")
            .expect("flatpak item")
            .item
            .clone();
        assert_eq!(fp_item.id, "autostart:user:org.gnome.App.desktop");
        assert_eq!(fp_item.location, StartupLocation::FlatpakAutostart);
        assert!(!fp_item.deletable);
    }

    #[test]
    fn desktop_toggle_roundtrip_preserves_sections_and_permissions() {
        let dir = TempDirGuard::new("desktop-toggle");
        let user_dir = dir.path.join("user-autostart");
        let sys_dir = dir.path.join("sys-autostart");
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(&sys_dir).unwrap();

        let user_file = user_dir.join("custom.desktop");
        let initial = "\
# user comment
[Desktop Entry]
Type=Application
Name=Custom
Exec=/usr/bin/custom

[Desktop Action Extra]
Name=Extra
Exec=/usr/bin/custom --extra
";
        fs::write(&user_file, initial).unwrap();
        fs::set_permissions(&user_file, fs::Permissions::from_mode(0o640)).unwrap();

        toggle_user_desktop_inner(&user_file, false).unwrap();
        let disabled_text = fs::read_to_string(&user_file).unwrap();
        assert!(disabled_text.contains("# user comment"));
        assert!(disabled_text.contains("Hidden=true"));
        assert!(disabled_text.contains("X-GNOME-Autostart-enabled=false"));
        assert!(disabled_text.contains("[Desktop Action Extra]"));
        assert_eq!(
            fs::metadata(&user_file).unwrap().permissions().mode() & 0o777,
            0o640
        );

        toggle_user_desktop_inner(&user_file, true).unwrap();
        let reenabled_text = fs::read_to_string(&user_file).unwrap();
        assert!(reenabled_text.contains("Hidden=false"));
        assert!(reenabled_text.contains("X-GNOME-Autostart-enabled=true"));
        assert!(reenabled_text.contains("[Desktop Action Extra]"));

        // System desktop disable creates minimal override and re-enable removes pure shadow.
        let sys_file = sys_dir.join("sysapp.desktop");
        fs::write(
            &sys_file,
            "[Desktop Entry]\nType=Application\nName=SysApp\nExec=/usr/bin/sysapp\n",
        )
        .unwrap();

        toggle_system_desktop("sysapp.desktop", &sys_file, None, false, &user_dir, false).unwrap();
        let override_path = user_dir.join("sysapp.desktop");
        assert!(override_path.is_file());
        let ov_text = fs::read_to_string(&override_path).unwrap();
        let ov_entry = parse_desktop_entry(&ov_text);
        assert!(ov_entry.exec.is_none());
        assert!(!ov_entry.is_enabled());

        toggle_system_desktop(
            "sysapp.desktop",
            &sys_file,
            Some(&override_path),
            false,
            &user_dir,
            true,
        )
        .unwrap();
        assert!(!override_path.exists());
    }

    #[test]
    fn command_extraction_and_existence_check() {
        let dir = TempDirGuard::new("cmd-exec");
        let bin_dir = dir.path.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let app_path = bin_dir.join("my-app");
        write_exec(&app_path, "#!/bin/sh\n");
        let spaced_dir = dir.path.join("my dir");
        fs::create_dir_all(&spaced_dir).unwrap();
        let spaced_app = spaced_dir.join("quoted app");
        write_exec(&spaced_app, "#!/bin/sh\n");

        let path_env = OsString::from(bin_dir.as_os_str());

        let (exec, exists, loc) = resolve_executable(
            None,
            "env LANG=C FOO=bar -u DISPLAY my-app --flag %u",
            true,
            Some(&path_env),
        );
        assert!(exists);
        assert_eq!(exec.as_deref(), Some(app_path.to_string_lossy().as_ref()));
        assert_eq!(loc, exec);

        let quoted_cmd = format!("\"{}\" --arg %F", spaced_app.display());
        let (exec2, exists2, loc2) = resolve_executable(None, &quoted_cmd, true, Some(&path_env));
        assert!(exists2);
        assert_eq!(
            exec2.as_deref(),
            Some(spaced_app.to_string_lossy().as_ref())
        );
        assert_eq!(loc2, exec2);

        let (exec3, exists3, loc3) =
            resolve_executable(None, "/nonexistent/binary --opt", true, Some(&path_env));
        assert!(!exists3);
        assert_eq!(exec3.as_deref(), Some("/nonexistent/binary"));
        assert_eq!(loc3, None);

        let (exec4, exists4, loc4) = resolve_executable(
            Some("missing-tryexec"),
            &format!("{} --run", app_path.display()),
            true,
            Some(&path_env),
        );
        assert!(!exists4);
        assert_eq!(exec4.as_deref(), Some("missing-tryexec"));
        assert_eq!(loc4, None);
    }

    #[test]
    fn systemd_exec_start_and_timer_validation_and_state() {
        let raw_show = "{ path=/usr/lib/apt/apt.systemd.daily ; argv[]=/usr/lib/apt/apt.systemd.daily update ; ignore_errors=no ; status=0 }";
        let (cmd, path) = parse_systemd_exec_start_detail(raw_show);
        assert_eq!(
            cmd.as_deref(),
            Some("/usr/lib/apt/apt.systemd.daily update")
        );
        assert_eq!(path.as_deref(), Some("/usr/lib/apt/apt.systemd.daily"));

        let svc_blocks = parse_service_show_blocks(&format!(
            "Id=apt-daily.service\nDescription=Daily apt\nExecStart={raw_show}\n"
        ));
        let svc = svc_blocks.get("apt-daily.service").expect("service block");
        assert_eq!(
            svc.exec_path.as_deref(),
            Some("/usr/lib/apt/apt.systemd.daily")
        );

        assert!(is_valid_timer_unit("apt-daily.timer"));
        assert!(is_valid_timer_unit("backup@daily.timer"));
        assert!(!is_valid_timer_unit("foo@.timer"));
        assert!(!is_valid_timer_unit("foo.service"));
        assert!(!is_valid_timer_unit("../evil.timer"));
        assert!(!is_valid_timer_unit("-bad.timer"));

        assert_eq!(
            timer_enabled_and_static("enabled", "inactive"),
            (true, false)
        );
        assert_eq!(
            timer_enabled_and_static("enabled-runtime", "active"),
            (true, false)
        );
        assert_eq!(timer_enabled_and_static("static", "active"), (true, true));
        assert_eq!(
            timer_enabled_and_static("static", "inactive"),
            (false, true)
        );
        assert_eq!(
            timer_enabled_and_static("masked", "inactive"),
            (false, false)
        );
        assert_eq!(
            timer_enabled_and_static("masked-runtime", "inactive"),
            (false, false)
        );
        assert_eq!(
            timer_is_blocked("generated", "loaded"),
            Some(StartupBlocked::Unavailable)
        );
        assert_eq!(timer_is_blocked("enabled", "loaded"), None);
    }

    #[test]
    fn cron_parsing_toggle_and_delete() {
        let dir = TempDirGuard::new("cron");
        let bin_dir = dir.path.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let tool = bin_dir.join("sync-tool");
        write_exec(&tool, "#!/bin/sh\n");
        let path_env = OsString::from(bin_dir.as_os_str());

        let crontab = format!(
            "# comment\n0 4 * * * /bin/true\n@reboot {} --daemon\n# argus-disabled: @reboot /usr/bin/missing --flag\n",
            tool.display()
        );
        let items = parse_user_cron_entries(&crontab, Some(&path_env));
        assert_eq!(items.len(), 2);
        assert!(items[0].item.enabled);
        assert!(items[0].item.exists);
        assert_eq!(items[0].item.name, "sync-tool");
        assert!(!items[1].item.enabled);
        assert!(!items[1].item.exists);
        assert_eq!(
            items[1].item.id,
            "cron:user:@reboot /usr/bin/missing --flag"
        );

        // Toggling keeps ID identical and edits only the matched line.
        let (disabled_raw, occ) = match &items[1].item.toggle_target {
            ToggleTarget::UserCron {
                raw_line,
                occurrence,
                ..
            } => (raw_line.clone(), *occurrence),
            _ => panic!("expected UserCron"),
        };
        let reenabled = toggle_cron_line(&crontab, &disabled_raw, true, occ).unwrap();
        let items_after = parse_user_cron_entries(&reenabled, Some(&path_env));
        assert!(items_after[1].item.enabled);
        assert_eq!(items_after[1].item.id, items[1].item.id);

        let removed = remove_cron_line(&reenabled, "@reboot /usr/bin/missing --flag", 0).unwrap();
        assert!(!removed.contains("missing"));
        assert!(removed.contains("0 4 * * * /bin/true"));

        // System cron parsing
        let sys_cron = "/etc/crontab";
        let sys_text = "@reboot root /usr/local/bin/boot-job --once\n# argus-disabled: @reboot www-data /usr/bin/worker\n";
        let sys_items = parse_system_cron_entries(Path::new(sys_cron), sys_text, Some(&path_env));
        assert_eq!(sys_items.len(), 2);
        assert_eq!(sys_items[0].item.command, "/usr/local/bin/boot-job --once");
        assert!(sys_items[0].item.enabled);
        assert!(!sys_items[0].item.deletable);
        assert!(!sys_items[1].item.enabled);
        assert_eq!(sys_items[1].item.command, "/usr/bin/worker");
    }

    #[test]
    fn user_scripts_scan_toggle_and_delete() {
        let dir = TempDirGuard::new("scripts");
        let scripts_dir = dir.path.join("autostart-scripts");
        let disabled_dir = scripts_dir.join(SCRIPT_DISABLED_DIR);
        fs::create_dir_all(&disabled_dir).unwrap();

        let active_script = scripts_dir.join("init.sh");
        fs::write(&active_script, "#!/bin/sh\necho hi\n").unwrap();
        let disabled_script = disabled_dir.join("backup.sh");
        fs::write(&disabled_script, "#!/bin/sh\n").unwrap();
        // Same filename in both active and .argus-disabled must get unique IDs.
        fs::write(disabled_dir.join("init.sh"), "#!/bin/sh\nold\n").unwrap();
        fs::write(scripts_dir.join(".hidden.sh"), "#!/bin/sh\n").unwrap();

        let items = collect_user_scripts(&scripts_dir);
        assert_eq!(items.len(), 3);

        let init = items
            .iter()
            .find(|c| c.item.name == "init.sh" && c.item.enabled)
            .unwrap()
            .item
            .clone();
        assert_eq!(init.id, "script:user:init.sh");
        assert!(init.exists);
        assert!(init.deletable);

        let init_dup_disabled = items
            .iter()
            .find(|c| c.item.name == "init.sh" && !c.item.enabled)
            .unwrap()
            .item
            .clone();
        assert_eq!(init_dup_disabled.id, "script:user:init.sh#disabled");

        // Remove duplicate so we can test moving active init.sh into .argus-disabled.
        delete_user_script_in(&disabled_dir.join("init.sh"), &scripts_dir).unwrap();

        let backup = items
            .iter()
            .find(|c| c.item.name == "backup.sh")
            .unwrap()
            .item
            .clone();
        assert!(!backup.enabled);
        assert_eq!(backup.id, "script:user:backup.sh");

        toggle_user_script_in(&active_script, &scripts_dir, false, false).unwrap();
        assert!(!active_script.exists());
        assert!(disabled_dir.join("init.sh").is_file());

        toggle_user_script_in(&disabled_script, &scripts_dir, true, true).unwrap();
        assert!(scripts_dir.join("backup.sh").is_file());
        delete_user_script_in(&active_script, &scripts_dir).unwrap_err(); // old path no longer exists
        let refreshed = collect_user_scripts(&scripts_dir);
        let init_disabled_path = match &refreshed
            .iter()
            .find(|c| c.item.name == "init.sh")
            .unwrap()
            .item
            .toggle_target
        {
            ToggleTarget::UserScript { path, .. } => path.clone(),
            _ => panic!("expected UserScript"),
        };
        delete_user_script_in(&init_disabled_path, &scripts_dir).unwrap();
        assert!(!disabled_dir.join("init.sh").exists());
    }

    #[test]
    fn maintainer_email_stripping_and_reverse_dns() {
        assert_eq!(
            clean_maintainer("APT Development Team <deity@lists.debian.org>").as_deref(),
            Some("APT Development Team")
        );
        assert_eq!(clean_maintainer("  <only@email.org>  "), None);
        assert_eq!(
            clean_maintainer("Canonical Ltd.").as_deref(),
            Some("Canonical Ltd.")
        );
        assert_eq!(
            fallback_reverse_dns_publisher("org.kde.kaccess.desktop", None, ""),
            Some("KDE".to_owned())
        );
        assert_eq!(
            fallback_reverse_dns_publisher("custom.desktop", None, "autostart:user:custom.desktop"),
            None
        );
    }

    #[test]
    fn startup_marks_persistence_and_corruption_guard() {
        let dir = TempDirGuard::new("marks");
        let path = dir.path.join("startup_marks.json");

        let mut marks = StartupMarks::from_path_for_test(path.clone());
        assert_eq!(marks.rev(), 0);
        assert!(marks.toggle_pin("autostart:user:Foo.desktop").unwrap());
        assert_eq!(marks.rev(), 1);

        let long_note = format!("  hello   world\n\t{} ", "x".repeat(90));
        marks
            .set_note("autostart:user:Foo.desktop", &long_note)
            .unwrap();
        let saved_note = marks.note("autostart:user:Foo.desktop").unwrap().to_owned();
        assert!(saved_note.starts_with("hello world "));
        assert_eq!(saved_note.chars().count(), 80);

        let reloaded = StartupMarks::from_path_for_test(path.clone());
        assert!(reloaded.is_pinned("autostart:user:Foo.desktop"));
        assert!(!reloaded.is_pinned("autostart:user:foo.desktop"));
        assert_eq!(
            reloaded.note("autostart:user:Foo.desktop"),
            Some(saved_note.as_str())
        );

        marks.clear_note("autostart:user:Foo.desktop").unwrap();
        assert_eq!(marks.note("autostart:user:Foo.desktop"), None);
        assert!(marks.is_pinned("autostart:user:Foo.desktop"));

        // Corrupted JSON must not be overwritten.
        fs::write(&path, "{ invalid json").unwrap();
        let mut broken = StartupMarks::from_path_for_test(path.clone());
        assert!(broken.toggle_pin("script:user:a.sh").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ invalid json");
    }

    #[test]
    fn location_filters_timer_parsers_and_live_smoke() {
        assert_eq!(LocationFilter::ALL.len(), 5);
        assert_eq!(LocationFilter::All.label(), "全部");
        assert!(LocationFilter::Autostart.matches(StartupLocation::UserAutostart));
        assert!(LocationFilter::Autostart.matches(StartupLocation::SystemAutostart));
        assert!(LocationFilter::Package.matches(StartupLocation::FlatpakAutostart));
        assert!(LocationFilter::Script.matches(StartupLocation::UserScript));
        assert!(LocationFilter::Task.matches(StartupLocation::UserTimer));
        assert!(LocationFilter::Task.matches(StartupLocation::SystemCron));
        assert!(!LocationFilter::Task.matches(StartupLocation::UserAutostart));
        assert!(StartupLocation::SystemTimer.is_system());
        assert!(!StartupLocation::UserCron.is_system());
        assert_eq!(
            StartupLocation::FlatpakAutostart.label(),
            "应用包（当前用户）"
        );

        let json = r#"[
            {"unit_file":"apt-daily.timer","state":"enabled"},
            {"unit_file":"foo@.timer","state":"static"},
            {"unit_file":"alias.timer","state":"alias"}
        ]"#;
        let parsed_json = parse_timer_unit_files_json(json).unwrap();
        assert_eq!(parsed_json.len(), 1);
        assert_eq!(parsed_json[0].unit, "apt-daily.timer");

        let plain = "apt-daily.timer enabled\nfoo@.timer static\nalias.timer alias\n";
        let parsed_plain = parse_timer_unit_files_plain(plain);
        assert_eq!(parsed_plain.len(), 1);
        assert_eq!(parsed_plain[0].state, "enabled");

        let show_raw = "\
Id=apt-daily.timer
LoadState=loaded
ActiveState=active
UnitFileState=enabled
FragmentPath=/usr/lib/systemd/system/apt-daily.timer
Triggers=apt-daily.service
";
        let blocks = parse_timer_show_blocks(show_raw);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].triggers, vec!["apt-daily.service"]);

        let mut collector = StartupCollector::new();
        let snap = collector.collect(true);
        assert!(snap.loaded);
        assert_eq!(snap.total, snap.items.len());
        assert_eq!(
            snap.enabled,
            snap.items.iter().filter(|i| i.enabled).count()
        );
        // Cached collect(false) returns consistent snapshot.
        let cached = collector.collect(false);
        assert_eq!(cached.total, snap.total);
    }

    #[test]
    fn xdg_full_override_mask_symlink_permissions_and_desktop_precedence() {
        let dir = TempDirGuard::new("xdg-full-mask");
        let sys_dir = dir.path.join("sys");
        let usr_dir = dir.path.join("usr");
        let bin_dir = dir.path.join("bin");
        fs::create_dir_all(&sys_dir).unwrap();
        fs::create_dir_all(&usr_dir).unwrap();
        fs::create_dir_all(&bin_dir).unwrap();

        let user_bin = bin_dir.join("user-override-bin");
        write_exec(&user_bin, "#!/bin/sh\n");
        let sys_bin = bin_dir.join("sys-disabled-bin");
        write_exec(&sys_bin, "#!/bin/sh\n");
        let masked_bin = bin_dir.join("masked-bin");
        write_exec(&masked_bin, "#!/bin/sh\n");

        // 1. Full user override (no Hidden / X-GNOME-Autostart-enabled) overrides disabled system file.
        fs::write(
            sys_dir.join("full.desktop"),
            format!(
                "[Desktop Entry]\nType=Application\nName=SysName\nName[zh_CN]=系统名称\nExec={}\nHidden=true\nX-GNOME-Autostart-enabled=false\n",
                sys_bin.display()
            ),
        )
        .unwrap();
        fs::write(
            usr_dir.join("full.desktop"),
            format!(
                "\u{feff}[Desktop Entry]\nType=Application\nName=User Override App\nExec={} --custom\n",
                user_bin.display()
            ),
        )
        .unwrap();

        // 2. System-disabled entry with minimal disable shadow in user dir.
        let sys_disabled_path = sys_dir.join("sysdisabled.desktop");
        fs::write(
            &sys_disabled_path,
            format!(
                "[Desktop Entry]\nType=Application\nName=SysDisabled\nExec={} --sys\nHidden=true\n",
                sys_bin.display()
            ),
        )
        .unwrap();
        fs::write(
            usr_dir.join("sysdisabled.desktop"),
            "[Desktop Entry]\nHidden=true\n",
        )
        .unwrap();

        // 3. /dev/null mask symlink in user dir.
        let sys_masked_path = sys_dir.join("masked.desktop");
        fs::write(
            &sys_masked_path,
            format!(
                "[Desktop Entry]\nType=Application\nName=MaskedApp\nExec={}\n",
                masked_bin.display()
            ),
        )
        .unwrap();
        let usr_masked_path = usr_dir.join("masked.desktop");
        std::os::unix::fs::symlink("/dev/null", &usr_masked_path).unwrap();

        let path_env = OsString::from(bin_dir.as_os_str());
        let collected = collect_autostart_entries(
            Some(&usr_dir),
            std::slice::from_ref(&sys_dir),
            "ubuntu:GNOME",
            Some(&path_env),
        );
        assert_eq!(collected.len(), 3);

        let full_item = &collected
            .iter()
            .find(|c| c.item.entry == "full.desktop")
            .unwrap()
            .item;
        assert!(full_item.enabled);
        assert_eq!(full_item.name, "User Override App");
        assert_eq!(
            full_item.exec_path.as_deref(),
            Some(user_bin.to_string_lossy().as_ref())
        );

        let masked_item = &collected
            .iter()
            .find(|c| c.item.entry == "masked.desktop")
            .unwrap()
            .item;
        assert!(!masked_item.enabled);
        assert_eq!(masked_item.name, "MaskedApp");

        // Re-enabling system-disabled minimal shadow retains Exec= and Name=.
        toggle_system_desktop(
            "sysdisabled.desktop",
            &sys_disabled_path,
            None,
            true,
            &usr_dir,
            true,
        )
        .unwrap();
        let reenabled_sys =
            parse_desktop_entry(&fs::read_to_string(usr_dir.join("sysdisabled.desktop")).unwrap());
        assert!(reenabled_sys.is_enabled());
        assert_eq!(reenabled_sys.name.as_deref(), Some("SysDisabled"));
        assert_eq!(
            reenabled_sys.exec.as_deref(),
            Some(format!("{} --sys", sys_bin.display()).as_str())
        );

        // Re-enabling /dev/null mask for a system-disabled desktop replaces symlink with 0o644, never 0o666.
        toggle_system_desktop(
            "masked.desktop",
            &sys_masked_path,
            None,
            true,
            &usr_dir,
            true,
        )
        .unwrap();
        let meta = fs::symlink_metadata(&usr_masked_path).unwrap();
        assert!(!meta.file_type().is_symlink());
        assert_ne!(meta.permissions().mode() & 0o777, 0o666);
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);

        // Re-enabling /dev/null mask for an enabled system desktop removes the symlink.
        let _ = fs::remove_file(&usr_masked_path);
        std::os::unix::fs::symlink("/dev/null", &usr_masked_path).unwrap();
        toggle_system_desktop(
            "masked.desktop",
            &sys_masked_path,
            None,
            false,
            &usr_dir,
            true,
        )
        .unwrap();
        assert!(fs::symlink_metadata(&usr_masked_path).is_err());

        // write_file_atomic strips world-write bit on regular files.
        let ww_file = dir.path.join("world_write.desktop");
        fs::write(&ww_file, "[Desktop Entry]\nName=WW\n").unwrap();
        fs::set_permissions(&ww_file, fs::Permissions::from_mode(0o666)).unwrap();
        write_file_atomic(&ww_file, "[Desktop Entry]\nName=WW2\n", true).unwrap();
        assert_eq!(
            fs::metadata(&ww_file).unwrap().permissions().mode() & 0o777,
            0o664
        );

        // XDG_CURRENT_DESKTOP left-to-right precedence.
        assert!(matches_current_desktop(
            Some(&["ubuntu".to_owned()]),
            Some(&["GNOME".to_owned()]),
            "ubuntu:GNOME"
        ));
        assert!(!matches_current_desktop(
            Some(&["ubuntu".to_owned()]),
            Some(&["GNOME".to_owned()]),
            "GNOME:ubuntu"
        ));

        // Icon extension stripping & BOM stripping in update_desktop_entry_content.
        assert_eq!(
            resolve_desktop_icon_key(Some("MyApp.PNG"), None).as_deref(),
            Some("myapp")
        );
        assert_eq!(
            resolve_desktop_icon_key(Some("/nonexistent/icon.xpm"), Some("/usr/bin/demo"))
                .as_deref(),
            Some("demo")
        );
        let bom_updated =
            update_desktop_entry_content("\u{feff}[Desktop Entry]\nName=Bom\n", true, Some(false));
        assert!(!bom_updated.starts_with('\u{feff}'));
        assert!(bom_updated.contains("Hidden=true"));
    }

    #[test]
    fn path_boundary_rejections() {
        let dir = TempDirGuard::new("boundaries");
        let outside_desktop = dir.path.join("outside.desktop");
        fs::write(&outside_desktop, "[Desktop Entry]\nName=Outside\n").unwrap();
        let outside_script = dir.path.join("outside.sh");
        fs::write(&outside_script, "#!/bin/sh\n").unwrap();

        assert!(toggle_user_desktop(&outside_desktop, false).is_err());
        assert!(delete_user_desktop(&outside_desktop).is_err());
        assert!(toggle_user_desktop(Path::new("/tmp/../tmp/evil.desktop"), false).is_err());
        assert!(delete_user_desktop(Path::new("/tmp/.hidden.desktop")).is_err());
        assert!(delete_user_desktop(Path::new("/tmp/not_desktop.txt")).is_err());

        assert!(toggle_user_script(&outside_script, false, false).is_err());
        assert!(delete_user_script(&outside_script).is_err());
        assert!(toggle_user_script(Path::new("/tmp/../evil.sh"), false, false).is_err());
        assert!(delete_user_script(Path::new("/tmp/.hidden.sh")).is_err());

        assert!(!is_safe_filename(""));
        assert!(!is_safe_filename(".hidden"));
        assert!(!is_safe_filename("a/b"));
        assert!(!is_safe_filename("a\0b"));
        assert!(!is_safe_filename("a..b"));
        assert!(!is_safe_filename(".."));
        assert!(is_safe_filename("good-name_1.desktop"));

        assert!(is_valid_system_cron_file(Path::new("/etc/crontab")));
        assert!(is_valid_system_cron_file(Path::new("/etc/cron.d/myjob")));
        assert!(!is_valid_system_cron_file(Path::new(
            "/etc/cron.d/../passwd"
        )));
        assert!(!is_valid_system_cron_file(Path::new("/etc/cron.d/.hidden")));
        assert!(!is_valid_system_cron_file(Path::new("/etc/cron.d/job~")));
        assert!(!is_valid_system_cron_file(Path::new(
            "/etc/cron.d/job.dpkg-old"
        )));
        assert!(!is_valid_system_cron_file(Path::new("/tmp/job")));

        assert!(!is_custom_timer_path(
            ServiceScope::System,
            Path::new("/usr/lib/systemd/system/foo.timer"),
            "foo.timer"
        ));
        assert!(!is_custom_timer_path(
            ServiceScope::System,
            Path::new("/etc/systemd/system/../system/foo.timer"),
            "foo.timer"
        ));
        assert!(!is_custom_timer_path(
            ServiceScope::System,
            Path::new("/etc/systemd/system/other.timer"),
            "foo.timer"
        ));
        let mask_timer = dir.path.join("mask.timer");
        std::os::unix::fs::symlink("/dev/null", &mask_timer).unwrap();
        assert!(!is_custom_timer_path(
            ServiceScope::User,
            &mask_timer,
            "mask.timer"
        ));
    }

    #[test]
    fn systemd_cron_parsing_occurrences_path_and_exec_edge_cases() {
        // ExecStart with ';' inside command.
        let raw_show =
            "{ path=/bin/sh ; argv[]=/bin/sh -c echo a;echo b ; ignore_errors=no ; status=0 }";
        let (cmd, path) = parse_systemd_exec_start_detail(raw_show);
        assert_eq!(cmd.as_deref(), Some("/bin/sh -c echo a;echo b"));
        assert_eq!(path.as_deref(), Some("/bin/sh"));

        // Instantiated template timers included, bare templates skipped.
        let units_json = r#"[
            {"unit":"backup@daily.timer"},
            {"unit":"backup@.timer"}
        ]"#;
        assert_eq!(
            parse_timer_units_json(units_json).unwrap(),
            vec!["backup@daily.timer"]
        );
        assert_eq!(
            parse_timer_units_plain(
                "backup@daily.timer loaded active waiting\nbackup@.timer loaded inactive dead\n"
            ),
            vec!["backup@daily.timer"]
        );

        // Duplicate @reboot lines targeting 2nd occurrence + case-insensitive @REBOOT.
        let dup_crontab = "\
@reboot /usr/bin/dup --one
@REBOOT /usr/bin/dup --one
@reboot /usr/bin/dup --one
";
        let dup_items = parse_user_cron_entries(dup_crontab, None);
        assert_eq!(dup_items.len(), 3);
        let second_occ = match &dup_items[2].item.toggle_target {
            ToggleTarget::UserCron { occurrence, .. } => *occurrence,
            _ => panic!("expected UserCron"),
        };
        assert_eq!(second_occ, 1);

        let toggled_second =
            toggle_cron_line(dup_crontab, "@reboot /usr/bin/dup --one", false, second_occ).unwrap();
        let toggled_lines: Vec<&str> = toggled_second.lines().collect();
        assert_eq!(toggled_lines[0], "@reboot /usr/bin/dup --one");
        assert_eq!(toggled_lines[1], "@REBOOT /usr/bin/dup --one");
        assert_eq!(
            toggled_lines[2],
            "# argus-disabled: @reboot /usr/bin/dup --one"
        );

        // Cron PATH= line and system cron sbin fallback.
        let dir = TempDirGuard::new("cron-path");
        let sbin_dir = dir.path.join("usr_sbin");
        fs::create_dir_all(&sbin_dir).unwrap();
        let sbin_tool = sbin_dir.join("net-init");
        write_exec(&sbin_tool, "#!/bin/sh\n");

        let user_cron_with_path = format!("PATH={}\n@REBOOT net-init --up\n", sbin_dir.display());
        let user_cron_items = parse_user_cron_entries(&user_cron_with_path, None);
        assert_eq!(user_cron_items.len(), 1);
        assert!(user_cron_items[0].item.exists);
        assert_eq!(
            user_cron_items[0].item.exec_path.as_deref(),
            Some(sbin_tool.to_string_lossy().as_ref())
        );

        let sys_default_path = default_system_cron_path(Some(OsStr::new("/usr/bin:/bin")));
        let sys_dirs: Vec<PathBuf> = env::split_paths(&sys_default_path).collect();
        assert!(sys_dirs.contains(&PathBuf::from("/usr/sbin")));
        assert!(sys_dirs.contains(&PathBuf::from("/sbin")));

        // Verify SYSTEM_CRON_TOGGLE_SCRIPT handles backslashes, &, duplicate occurrence, and 42 not found.
        let cron_file = dir.path.join("myjob");
        let orig_cron = "@reboot root /bin/echo a\\nb & c\n@reboot root /bin/echo a\\nb & c\n";
        fs::write(&cron_file, orig_cron).unwrap();
        fs::set_permissions(&cron_file, fs::Permissions::from_mode(0o640)).unwrap();

        let old_line = "@reboot root /bin/echo a\\nb & c";
        let new_line = toggle_cron_line_text(old_line, false);
        run_command(
            false,
            "/bin/sh",
            &[
                "-c",
                SYSTEM_CRON_TOGGLE_SCRIPT,
                "_",
                cron_file.to_str().unwrap(),
                old_line,
                &new_line,
                "2",
            ],
        )
        .unwrap();
        let after_script = fs::read_to_string(&cron_file).unwrap();
        let after_lines: Vec<&str> = after_script.lines().collect();
        assert_eq!(after_lines[0], old_line);
        assert_eq!(
            after_lines[1],
            "# argus-disabled: @reboot root /bin/echo a\\nb & c"
        );
        assert_eq!(
            fs::metadata(&cron_file).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let missing_res = run_command(
            false,
            "/bin/sh",
            &[
                "-c",
                SYSTEM_CRON_TOGGLE_SCRIPT,
                "_",
                cron_file.to_str().unwrap(),
                "@reboot root /bin/missing",
                "# argus-disabled: @reboot root /bin/missing",
                "1",
            ],
        );
        assert!(matches!(missing_res, Err(ActionError::NotFound)));

        // TryExec with unquoted spaces, env -S, non-executable 0644 rejection, relative path rejection.
        let space_dir = dir.path.join("with spaces");
        fs::create_dir_all(&space_dir).unwrap();
        let space_bin = space_dir.join("spaced try");
        write_exec(&space_bin, "#!/bin/sh\n");
        let (te_exec, te_exists, _) =
            resolve_executable(Some(&space_bin.to_string_lossy()), "/bin/false", true, None);
        assert!(te_exists);
        assert_eq!(
            te_exec.as_deref(),
            Some(space_bin.to_string_lossy().as_ref())
        );

        let non_exec = sbin_dir.join("not-exec");
        fs::write(&non_exec, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
        let path_env = OsString::from(sbin_dir.as_os_str());
        assert_eq!(resolve_binary_in_path("not-exec", Some(&path_env)), None);
        assert_eq!(resolve_binary_in_path("./net-init", Some(&path_env)), None);

        let (env_s_exec, env_s_exists, _) = resolve_executable(
            None,
            "env -S \"FOO=1 BAR=2 net-init --daemon\" --extra",
            false,
            Some(&path_env),
        );
        assert!(env_s_exists);
        assert_eq!(
            env_s_exec.as_deref(),
            Some(sbin_tool.to_string_lossy().as_ref())
        );

        // BrokenPipe in run_prepared_command must not mask exit code 126 AuthCancelled.
        // Run `/bin/sh` directly instead of wrapping with `/usr/bin/pkexec` so headless CI
        // runners without a polkit agent exercise the exact pipe-break + exit-126 path.
        let large_stdin = "x".repeat(256 * 1024);
        let mut auth_cmd = Command::new("/bin/sh");
        auth_cmd.args(["-c", "exit 126"]);
        let auth_res = run_prepared_command(auth_cmd, true, Some(&large_stdin));
        assert!(matches!(auth_res, Err(ActionError::AuthCancelled)));
    }

    #[test]
    fn publisher_dpkg_multiarch_diversion_usrmerge_and_pacman_parsing() {
        let paths = vec![
            "/usr/bin/multi".to_owned(),
            "/usr/bin/usrmerged".to_owned(),
            "/usr/bin/diverted".to_owned(),
            "/usr/bin/*glob*".to_owned(),
        ];
        let dpkg_s = "\
diversion by custom-pkg from: /usr/bin/diverted
local diversion from: /usr/bin/diverted
libmulti:amd64: /usr/bin/multi
base-tool: /bin/usrmerged
";
        let dpkg_query = "\
libmulti:amd64\tMulti Maintainer <m@example.com>
base-tool\tBase Team <base@example.org>
";
        let mut cache = HashMap::new();
        resolve_dpkg_publishers_from_maps(&paths, &[dpkg_s], &[dpkg_query], &mut cache);
        assert_eq!(
            cache.get("/usr/bin/multi").and_then(Option::as_deref),
            Some("Multi Maintainer")
        );
        assert_eq!(
            cache.get("/usr/bin/usrmerged").and_then(Option::as_deref),
            Some("Base Team")
        );
        assert_eq!(cache.get("/usr/bin/diverted"), None);
        assert_eq!(cache.get("/usr/bin/*glob*"), None);

        // Base package name in dpkg-query without :arch also matches pkg:amd64 from dpkg -S.
        let mut cache2 = HashMap::new();
        resolve_dpkg_publishers_from_maps(
            &["/usr/bin/multi".to_owned()],
            &["libmulti:amd64: /usr/bin/multi\n"],
            &["libmulti\tFallback Base <fb@example.com>\n"],
            &mut cache2,
        );
        assert_eq!(
            cache2.get("/usr/bin/multi").and_then(Option::as_deref),
            Some("Fallback Base")
        );

        // Pacman -Qo batch parser.
        let (q_map, _) = build_usrmerge_query_map(&["/usr/bin/ls".to_owned()], false);
        let mut pac_path_to_pkg = HashMap::new();
        let mut pac_pkgs = HashSet::new();
        parse_pacman_qo_output(
            "/usr/bin/ls is owned by coreutils 9.5-1\nerror: No package owns /usr/bin/missing\n",
            &q_map,
            &mut pac_path_to_pkg,
            &mut pac_pkgs,
        );
        assert_eq!(
            pac_path_to_pkg.get("/usr/bin/ls").map(String::as_str),
            Some("coreutils")
        );
        assert!(pac_pkgs.contains("coreutils"));
    }

    #[test]
    fn startup_marks_rollback_on_load_failed_and_save_error() {
        let dir = TempDirGuard::new("marks-rollback");
        let path = dir.path.join("startup_marks.json");

        // load_failed == true must reject and keep memory state + rev() unchanged.
        fs::write(&path, "{ bad json").unwrap();
        let mut broken = StartupMarks::from_path_for_test(path.clone());
        assert_eq!(broken.rev(), 0);
        assert!(broken.toggle_pin("autostart:user:a.desktop").is_err());
        assert!(!broken.is_pinned("autostart:user:a.desktop"));
        assert_eq!(broken.rev(), 0);

        assert!(broken.set_note("autostart:user:a.desktop", "note").is_err());
        assert_eq!(broken.note("autostart:user:a.desktop"), None);
        assert_eq!(broken.rev(), 0);

        // save() failure (parent path is a regular file) must also roll back memory state + rev().
        let blocking_file = dir.path.join("not_a_dir");
        fs::write(&blocking_file, "file").unwrap();
        let unwriteable_path = blocking_file.join("startup_marks.json");
        let mut valid_in_mem = StartupMarks::from_path_for_test(unwriteable_path);
        assert_eq!(valid_in_mem.rev(), 0);
        assert!(valid_in_mem.toggle_pin("autostart:user:b.desktop").is_err());
        assert!(!valid_in_mem.is_pinned("autostart:user:b.desktop"));
        assert_eq!(valid_in_mem.rev(), 0);

        assert!(
            valid_in_mem
                .set_note("autostart:user:b.desktop", "hello")
                .is_err()
        );
        assert_eq!(valid_in_mem.note("autostart:user:b.desktop"), None);
        assert_eq!(valid_in_mem.rev(), 0);
    }

    #[test]
    fn startup_collector_clear_caches_empties_all_cached_state() {
        let mut collector = StartupCollector::new();
        collector
            .publisher_cache
            .insert("/usr/bin/demo".to_owned(), Some("Demo Org".to_owned()));
        let item = StartupItem {
            id: "timer:user:demo.timer".to_owned(),
            name: "Demo".to_owned(),
            entry: "demo.timer".to_owned(),
            publisher: None,
            enabled: true,
            blocked: None,
            location: StartupLocation::UserTimer,
            command: "/usr/bin/demo".to_owned(),
            exec_path: Some("/usr/bin/demo".to_owned()),
            exists: true,
            file_location: None,
            icon_key: None,
            deletable: false,
            delete_target: None,
            toggle_target: ToggleTarget::Timer {
                scope: ServiceScope::User,
                unit: "demo.timer".to_owned(),
                unit_file_state: "enabled".to_owned(),
                is_static: false,
            },
        };
        collector.last_user_timers.push(item.clone());
        collector.user_timer_retry_after = Some(Instant::now());
        collector.last_snapshot = Some((
            Instant::now(),
            StartupSnapshot {
                items: vec![item],
                enabled: 1,
                total: 1,
                loaded: true,
                error: None,
            },
        ));

        collector.clear_caches();

        assert!(collector.publisher_cache.is_empty());
        assert!(collector.last_snapshot.is_none());
        assert!(collector.user_timer_retry_after.is_none());
        assert!(collector.last_user_timers.is_empty());
    }
}
