use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use serde_json::{Map, Value};

const UNIT_FILES_REFRESH: Duration = Duration::from_secs(15);
const SHOW_CHUNK_SIZE: usize = 200;
const SHOW_PROPERTIES: &str = "Id,LoadState,ActiveState,SubState,UnitFileState,MainPID,Description,FragmentPath,ExecStart,CanStart,CanStop";
const UNIT_DIRS: [&str; 5] = [
    "/etc/systemd/system",
    "/run/systemd/system",
    "/usr/local/lib/systemd/system",
    "/lib/systemd/system",
    "/usr/lib/systemd/system",
];
const USER_ROOT_UNIT_DIRS: [&str; 4] = [
    "/etc/systemd/user",
    "/usr/local/lib/systemd/user",
    "/lib/systemd/user",
    "/usr/lib/systemd/user",
];
const NOTE_MAX_CHARS: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ServiceScope {
    System,
    User,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServiceKey {
    pub scope: ServiceScope,
    pub unit: String,
}

impl ServiceKey {
    pub fn mark_key(&self) -> String {
        Self::mark_key_for(self.scope, &self.unit)
    }

    fn mark_key_for(scope: ServiceScope, unit: &str) -> String {
        match scope {
            ServiceScope::System => unit.to_lowercase(),
            ServiceScope::User => format!("user:{}", unit.to_lowercase()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceState {
    Running,
    Stopped,
    StartPending,
    StopPending,
    Failed,
}

impl ServiceState {
    pub fn is_running(self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn is_pending(self) -> bool {
        matches!(self, Self::StartPending | Self::StopPending)
    }

    pub fn sort_key(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::StartPending => "startPending",
            Self::StopPending => "stopPending",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }

    pub fn locale_key(self) -> Option<&'static str> {
        match self {
            Self::Running => Some("running"),
            Self::Stopped => Some("stopped"),
            Self::StartPending => Some("startPending"),
            Self::StopPending => Some("stopPending"),
            Self::Failed => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartType {
    Auto,
    Manual,
    Static,
    Disabled,
}

impl StartType {
    pub fn sort_key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Static => "static",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartTypeChoice {
    Auto,
    Manual,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceItem {
    pub scope: ServiceScope,
    pub unit: String,
    pub display_name: String,
    pub pid: u32,
    pub state: ServiceState,
    pub sub_state: String,
    pub start_type: Option<StartType>,
    pub unit_file_state: String,
    pub description: String,
    pub fragment_path: Option<String>,
    pub exec_path: Option<String>,
    pub file_location: Option<String>,
    pub deletable_path: Option<String>,
    pub can_stop: bool,
    pub can_start: bool,
    pub is_system_unit: bool,
}

impl ServiceItem {
    pub fn key(&self) -> ServiceKey {
        ServiceKey {
            scope: self.scope,
            unit: self.unit.clone(),
        }
    }

    pub fn is_user(&self) -> bool {
        self.scope == ServiceScope::User
    }

    pub fn mark_key(&self) -> String {
        ServiceKey::mark_key_for(self.scope, &self.unit)
    }

    pub fn file_location(&self) -> Option<&str> {
        self.file_location.as_deref()
    }

    pub fn can_perform_start(&self) -> bool {
        !self.state.is_running()
            && !self.state.is_pending()
            && self.can_start
            && self.start_type != Some(StartType::Disabled)
    }

    pub fn can_perform_stop(&self) -> bool {
        !self.state.is_pending() && self.state.is_running() && self.can_stop
    }

    pub fn can_perform_restart(&self) -> bool {
        self.can_perform_stop() && self.can_start && self.start_type != Some(StartType::Disabled)
    }

    pub fn can_set_auto(&self) -> bool {
        self.start_type != Some(StartType::Static)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ServiceSnapshot {
    pub items: Vec<ServiceItem>,
    pub running: usize,
    pub total: usize,
    pub loaded: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ListUnitEntry {
    unit: String,
    load: String,
    active: String,
    sub: String,
    description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UnitFileEntry {
    unit: String,
    state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UnitFileMeta {
    fragment_path: Option<String>,
    description: Option<String>,
    exec_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ShowEntry {
    id: String,
    load_state: String,
    active_state: String,
    sub_state: String,
    unit_file_state: String,
    main_pid: u32,
    description: String,
    fragment_path: Option<String>,
    exec_path: Option<String>,
    can_start: bool,
    can_stop: bool,
}

#[derive(Clone, Debug, Default)]
struct MergedUnit {
    load: String,
    active: String,
    sub: String,
    description: String,
    unit_file_state: String,
}

struct ScopeCollector {
    scope: ServiceScope,
    unit_files: BTreeMap<String, String>,
    disk_meta: HashMap<String, UnitFileMeta>,
    show_cache: HashMap<String, ShowEntry>,
    prev_active: HashMap<String, String>,
    last_unit_files_refresh: Option<Instant>,
}

impl ScopeCollector {
    fn new(scope: ServiceScope) -> Self {
        Self {
            scope,
            unit_files: BTreeMap::new(),
            disk_meta: HashMap::new(),
            show_cache: HashMap::new(),
            prev_active: HashMap::new(),
            last_unit_files_refresh: None,
        }
    }

    fn collect(&mut self, force_unit_files: bool) -> Result<(Vec<ServiceItem>, usize), String> {
        let units = query_list_units(self.scope)?;
        let unit_dirs = unit_dirs_for_scope(self.scope);
        let dir_strs: Vec<&str> = unit_dirs.iter().map(String::as_str).collect();

        let should_refresh_unit_files = force_unit_files
            || self
                .last_unit_files_refresh
                .is_none_or(|stamp| stamp.elapsed() >= UNIT_FILES_REFRESH);

        if should_refresh_unit_files {
            if let Ok(files) = query_list_unit_files(self.scope) {
                self.unit_files.clear();
                for entry in files {
                    if self.scope == ServiceScope::User
                        && is_excluded_user_app_unit(&entry.unit, &entry.state)
                    {
                        continue;
                    }
                    self.unit_files.insert(entry.unit, entry.state);
                }
                self.disk_meta = scan_unit_dirs(&dir_strs);
                self.last_unit_files_refresh = Some(Instant::now());
            } else if self.disk_meta.is_empty() {
                self.disk_meta = scan_unit_dirs(&dir_strs);
            }
        }

        let mut merged: BTreeMap<String, MergedUnit> = BTreeMap::new();
        for (unit, state) in &self.unit_files {
            if self.scope == ServiceScope::User && is_excluded_user_app_unit(unit, state) {
                continue;
            }
            merged.insert(
                unit.clone(),
                MergedUnit {
                    load: String::new(),
                    active: "inactive".to_owned(),
                    sub: "dead".to_owned(),
                    description: String::new(),
                    unit_file_state: state.clone(),
                },
            );
        }

        for entry in units {
            if !is_collectible_unit(&entry.unit) {
                continue;
            }
            if entry.load == "not-found" && entry.active == "inactive" {
                continue;
            }
            if self.scope == ServiceScope::User && is_excluded_user_app_unit(&entry.unit, "") {
                continue;
            }
            let slot = merged.entry(entry.unit).or_default();
            slot.load = entry.load;
            slot.active = entry.active;
            slot.sub = entry.sub;
            if !entry.description.is_empty() {
                slot.description = entry.description;
            }
        }

        if self.scope == ServiceScope::User {
            merged.retain(|unit, info| !is_excluded_user_app_unit(unit, &info.unit_file_state));
        }

        let units_to_show: Vec<String> = if should_refresh_unit_files {
            merged.keys().cloned().collect()
        } else {
            merged
                .iter()
                .filter(|(unit, info)| {
                    info.active != "inactive"
                        || self.prev_active.get(*unit) != Some(&info.active)
                        || !self.show_cache.contains_key(*unit)
                })
                .map(|(unit, _)| unit.clone())
                .collect()
        };

        for chunk in units_to_show.chunks(SHOW_CHUNK_SIZE) {
            if let Ok(entries) = query_systemctl_show(self.scope, chunk) {
                for entry in entries {
                    if !entry.id.is_empty() {
                        self.show_cache.insert(entry.id.clone(), entry);
                    }
                }
            }
        }
        self.show_cache.retain(|unit, _| merged.contains_key(unit));

        let mut items = Vec::with_capacity(merged.len());
        let mut running = 0usize;
        let mut next_prev_active = HashMap::with_capacity(merged.len());

        for (unit, info) in merged {
            next_prev_active.insert(unit.clone(), info.active.clone());
            let show = self.show_cache.get(&unit);
            if let Some(s) = show
                && s.load_state == "not-found"
                && s.active_state == "inactive"
            {
                continue;
            }

            let unit_file_state = show
                .map(|s| s.unit_file_state.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(info.unit_file_state.as_str())
                .to_owned();

            if self.scope == ServiceScope::User
                && is_excluded_user_app_unit(&unit, &unit_file_state)
            {
                continue;
            }

            let meta = lookup_disk_meta(&self.disk_meta, &unit);

            let active_state = show
                .map(|s| s.active_state.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(info.active.as_str());
            let state = map_service_state(active_state);
            if state.is_running() {
                running += 1;
            }

            let sub_state = show
                .map(|s| s.sub_state.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(info.sub.as_str())
                .to_owned();

            let start_type = map_start_type(&unit_file_state);

            let raw_desc = show
                .map(|s| s.description.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| (!info.description.is_empty()).then_some(info.description.as_str()))
                .or_else(|| meta.and_then(|m| m.description.as_deref()))
                .unwrap_or("");
            let description = if raw_desc == unit {
                String::new()
            } else {
                raw_desc.to_owned()
            };

            let show_frag = show.and_then(|s| s.fragment_path.as_deref());
            let meta_frag = meta.and_then(|m| m.fragment_path.as_deref());
            let fragment_path = match (show_frag, meta_frag) {
                (Some(sp), Some(mp))
                    if is_mask_symlink(Path::new(sp)) && !is_mask_symlink(Path::new(mp)) =>
                {
                    Some(mp.to_owned())
                }
                (Some(sp), _) => Some(sp.to_owned()),
                (None, Some(mp)) => Some(mp.to_owned()),
                (None, None) => None,
            };

            let exec_path = show
                .and_then(|s| s.exec_path.clone())
                .or_else(|| meta.and_then(|m| m.exec_path.clone()));

            let file_location =
                compute_file_location(exec_path.as_deref(), fragment_path.as_deref());
            let deletable_path =
                compute_deletable_path(self.scope, &unit, fragment_path.as_deref(), &dir_strs);

            let is_masked = matches!(unit_file_state.as_str(), "masked" | "masked-runtime");
            let can_start = show.map_or(!is_masked, |s| s.can_start);
            let can_stop = show.map_or(!is_masked, |s| s.can_stop);
            let pid = show.map_or(0, |s| s.main_pid);

            let is_system_unit = fragment_path.as_deref().is_some_and(|p| match self.scope {
                ServiceScope::System => {
                    p.starts_with("/usr/lib/systemd/system/")
                        || p.starts_with("/lib/systemd/system/")
                }
                ServiceScope::User => is_root_owned_user_unit_path(p),
            });

            let display_name = unit.strip_suffix(".service").unwrap_or(&unit).to_owned();

            items.push(ServiceItem {
                scope: self.scope,
                unit,
                display_name,
                pid,
                state,
                sub_state,
                start_type,
                unit_file_state,
                description,
                fragment_path,
                exec_path,
                file_location,
                deletable_path,
                can_stop,
                can_start,
                is_system_unit,
            });
        }

        self.prev_active = next_prev_active;
        Ok((items, running))
    }

    fn clear_caches(&mut self) {
        self.unit_files.clear();
        self.disk_meta.clear();
        self.disk_meta.shrink_to_fit();
        self.show_cache.clear();
        self.show_cache.shrink_to_fit();
        self.prev_active.clear();
        self.prev_active.shrink_to_fit();
        self.last_unit_files_refresh = None;
    }
}

pub struct ServiceCollector {
    system: ScopeCollector,
    user: ScopeCollector,
    last_user_items: Vec<ServiceItem>,
    last_user_running: usize,
    user_retry_after: Option<Instant>,
}

impl Default for ServiceCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceCollector {
    pub fn new() -> Self {
        Self {
            system: ScopeCollector::new(ServiceScope::System),
            user: ScopeCollector::new(ServiceScope::User),
            last_user_items: Vec::new(),
            last_user_running: 0,
            user_retry_after: None,
        }
    }

    pub fn collect(&mut self, force_unit_files: bool) -> ServiceSnapshot {
        let (mut items, mut running) = match self.system.collect(force_unit_files) {
            Ok(result) => result,
            Err(error) => {
                return ServiceSnapshot {
                    loaded: true,
                    error: Some(error),
                    ..Default::default()
                };
            }
        };

        let should_query_user = force_unit_files
            || self
                .user_retry_after
                .is_none_or(|retry_at| Instant::now() >= retry_at);
        if should_query_user {
            match self.user.collect(force_unit_files) {
                Ok((user_items, user_running)) => {
                    self.last_user_items = user_items.clone();
                    self.last_user_running = user_running;
                    self.user_retry_after = None;
                    items.extend(user_items);
                    running += user_running;
                }
                Err(_) => {
                    if self.last_user_items.is_empty() {
                        // Back off when no user systemd session bus is available.
                        self.user_retry_after = Some(Instant::now() + UNIT_FILES_REFRESH);
                    } else {
                        // Preserve last known user services across transient hiccups.
                        items.extend(self.last_user_items.clone());
                        running += self.last_user_running;
                    }
                }
            }
        } else if !self.last_user_items.is_empty() {
            items.extend(self.last_user_items.clone());
            running += self.last_user_running;
        }

        let total = items.len();
        ServiceSnapshot {
            items,
            running,
            total,
            loaded: true,
            error: None,
        }
    }

    /// Clears cached unit files, disk metadata, and user-scope items to release heap memory.
    pub fn clear_caches(&mut self) {
        self.system.clear_caches();
        self.user.clear_caches();
        self.last_user_items.clear();
        self.last_user_items.shrink_to_fit();
        self.last_user_running = 0;
        self.user_retry_after = None;
    }
}

pub(crate) fn is_excluded_user_app_unit(unit: &str, unit_file_state: &str) -> bool {
    unit.starts_with("app-")
        && (unit.contains('@') || matches!(unit_file_state, "transient" | "generated" | "static"))
}

fn user_config_systemd_dir() -> Option<String> {
    if let Some(dir) = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir)
            .join("systemd")
            .join("user")
            .to_str()
            .map(str::to_owned);
    }
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home)
            .join(".config")
            .join("systemd")
            .join("user")
            .to_str()
            .map(str::to_owned);
    }
    None
}

fn user_unit_dirs() -> Vec<String> {
    let mut dirs = Vec::new();
    let mut push_unique = |candidate: String| {
        if candidate.is_empty() {
            return;
        }
        if !dirs.contains(&candidate) {
            dirs.push(candidate.clone());
        }
        // Also accept canonicalized directory paths (e.g. /home -> /var/home).
        if let Ok(canon) = fs::canonicalize(&candidate)
            && let Some(canon_str) = canon.to_str()
            && !dirs.iter().any(|d| d == canon_str)
        {
            dirs.push(canon_str.to_owned());
        }
    };

    if let Some(cfg) = user_config_systemd_dir() {
        push_unique(cfg);
    }
    if let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())
        && let Some(s) = PathBuf::from(runtime)
            .join("systemd")
            .join("user")
            .to_str()
            .map(str::to_owned)
    {
        push_unique(s);
    }
    if let Some(data) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        if let Some(s) = PathBuf::from(data)
            .join("systemd")
            .join("user")
            .to_str()
            .map(str::to_owned)
        {
            push_unique(s);
        }
    } else if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty())
        && let Some(s) = PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("systemd")
            .join("user")
            .to_str()
            .map(str::to_owned)
    {
        push_unique(s);
    }

    for sys_user_dir in USER_ROOT_UNIT_DIRS {
        push_unique(sys_user_dir.to_owned());
    }
    dirs
}

fn unit_dirs_for_scope(scope: ServiceScope) -> Vec<String> {
    match scope {
        ServiceScope::System => UNIT_DIRS.iter().map(|s| (*s).to_owned()).collect(),
        ServiceScope::User => user_unit_dirs(),
    }
}

fn is_root_owned_user_unit_path(path: &str) -> bool {
    Path::new(path)
        .parent()
        .and_then(|p| p.to_str())
        .is_some_and(|parent| USER_ROOT_UNIT_DIRS.contains(&parent))
}

fn is_collectible_unit(unit: &str) -> bool {
    unit.ends_with(".service") && !unit.ends_with("@.service")
}

fn lookup_disk_meta<'a>(
    disk_meta: &'a HashMap<String, UnitFileMeta>,
    unit: &str,
) -> Option<&'a UnitFileMeta> {
    if let Some(meta) = disk_meta.get(unit) {
        return Some(meta);
    }
    let (prefix, _) = unit.split_once('@')?;
    let template = format!("{prefix}@.service");
    disk_meta.get(&template)
}

pub fn map_service_state(active_state: &str) -> ServiceState {
    match active_state {
        "active" => ServiceState::Running,
        "activating" | "reloading" => ServiceState::StartPending,
        "deactivating" => ServiceState::StopPending,
        "failed" => ServiceState::Failed,
        _ => ServiceState::Stopped,
    }
}

pub fn map_start_type(unit_file_state: &str) -> Option<StartType> {
    match unit_file_state {
        "enabled" | "enabled-runtime" => Some(StartType::Auto),
        "disabled" | "indirect" | "generated" | "transient" => Some(StartType::Manual),
        "static" => Some(StartType::Static),
        "masked" | "masked-runtime" => Some(StartType::Disabled),
        _ => None,
    }
}

fn run_systemctl(scope: ServiceScope, args: &[&str]) -> Result<String, String> {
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
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if stderr.is_empty() {
            Err(format!("systemctl 退出异常：{}", output.status))
        } else {
            Err(stderr)
        }
    }
}

fn query_list_units(scope: ServiceScope) -> Result<Vec<ListUnitEntry>, String> {
    if let Ok(json) = run_systemctl(
        scope,
        &[
            "list-units",
            "--type=service",
            "--all",
            "--output=json",
            "--no-pager",
        ],
    ) && let Ok(entries) = parse_list_units_json(&json)
    {
        return Ok(entries);
    }

    let plain = run_systemctl(
        scope,
        &[
            "list-units",
            "--type=service",
            "--all",
            "--no-pager",
            "--no-legend",
            "--plain",
        ],
    )?;
    Ok(parse_list_units_plain(&plain))
}

fn query_list_unit_files(scope: ServiceScope) -> Result<Vec<UnitFileEntry>, String> {
    if let Ok(json) = run_systemctl(
        scope,
        &[
            "list-unit-files",
            "--type=service",
            "--output=json",
            "--no-pager",
        ],
    ) && let Ok(entries) = parse_list_unit_files_json(&json)
    {
        return Ok(entries);
    }

    let plain = run_systemctl(
        scope,
        &[
            "list-unit-files",
            "--type=service",
            "--no-pager",
            "--no-legend",
            "--plain",
        ],
    )?;
    Ok(parse_list_unit_files_plain(&plain))
}

fn query_systemctl_show(scope: ServiceScope, units: &[String]) -> Result<Vec<ShowEntry>, String> {
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let mut cmd = Command::new("systemctl");
    if scope == ServiceScope::User {
        cmd.arg("--user");
    }
    let output = cmd
        .arg("show")
        .arg(format!("--property={SHOW_PROPERTIES}"))
        .arg("--no-pager")
        .arg("--")
        .args(units)
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("无法执行 systemctl show：{e}"))?;

    if !output.status.success() && output.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("systemctl show 退出异常：{}", output.status)
        } else {
            stderr
        });
    }

    Ok(parse_systemctl_show(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn parse_list_units_json(input: &str) -> Result<Vec<ListUnitEntry>, String> {
    let val: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let arr = val
        .as_array()
        .ok_or_else(|| "list-units JSON root is not an array".to_owned())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let unit = json_str(obj, "unit");
        if !is_collectible_unit(unit) {
            continue;
        }
        out.push(ListUnitEntry {
            unit: unit.to_owned(),
            load: json_str(obj, "load").to_owned(),
            active: json_str(obj, "active").to_owned(),
            sub: json_str(obj, "sub").to_owned(),
            description: json_str(obj, "description").to_owned(),
        });
    }
    Ok(out)
}

fn parse_list_units_plain(input: &str) -> Vec<ListUnitEntry> {
    let mut out = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((unit, rest)) = next_token(trimmed) else {
            continue;
        };
        if !is_collectible_unit(unit) {
            continue;
        }
        let Some((load, rest)) = next_token(rest) else {
            continue;
        };
        let Some((active, rest)) = next_token(rest) else {
            continue;
        };
        let Some((sub, rest)) = next_token(rest) else {
            continue;
        };
        out.push(ListUnitEntry {
            unit: unit.to_owned(),
            load: load.to_owned(),
            active: active.to_owned(),
            sub: sub.to_owned(),
            description: rest.trim().to_owned(),
        });
    }
    out
}

fn parse_list_unit_files_json(input: &str) -> Result<Vec<UnitFileEntry>, String> {
    let val: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let arr = val
        .as_array()
        .ok_or_else(|| "list-unit-files JSON root is not an array".to_owned())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let unit = json_str(obj, "unit_file");
        let state = json_str(obj, "state");
        if !is_collectible_unit(unit) || state == "alias" {
            continue;
        }
        out.push(UnitFileEntry {
            unit: unit.to_owned(),
            state: state.to_owned(),
        });
    }
    Ok(out)
}

fn parse_list_unit_files_plain(input: &str) -> Vec<UnitFileEntry> {
    let mut out = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((unit, rest)) = next_token(trimmed) else {
            continue;
        };
        let Some((state, _)) = next_token(rest) else {
            continue;
        };
        if !is_collectible_unit(unit) || state == "alias" {
            continue;
        }
        out.push(UnitFileEntry {
            unit: unit.to_owned(),
            state: state.to_owned(),
        });
    }
    out
}

fn parse_systemctl_show(input: &str) -> Vec<ShowEntry> {
    let mut out = Vec::new();
    let mut current = ShowEntry::default();
    let mut has_fields = false;

    for line in input.lines() {
        if line.trim().is_empty() {
            if has_fields {
                out.push(current);
                current = ShowEntry::default();
                has_fields = false;
            }
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        has_fields = true;
        match key {
            "Id" => current.id = val.to_owned(),
            "LoadState" => current.load_state = val.to_owned(),
            "ActiveState" => current.active_state = val.to_owned(),
            "SubState" => current.sub_state = val.to_owned(),
            "UnitFileState" => current.unit_file_state = val.to_owned(),
            "MainPID" => current.main_pid = val.trim().parse::<u32>().unwrap_or(0),
            "Description" => current.description = val.to_owned(),
            "FragmentPath" => {
                if !val.is_empty() {
                    current.fragment_path = Some(val.to_owned());
                }
            }
            "ExecStart" => {
                if current.exec_path.is_none() {
                    current.exec_path = parse_show_exec_start(val);
                }
            }
            "CanStart" => current.can_start = val == "yes",
            "CanStop" => current.can_stop = val == "yes",
            _ => {}
        }
    }

    if has_fields {
        out.push(current);
    }
    out
}

fn parse_show_exec_start(val: &str) -> Option<String> {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(inner) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        for part in inner.split(';') {
            let part = part.trim();
            if let Some(path) = part.strip_prefix("path=") {
                let path = path.trim();
                if !path.is_empty() {
                    return Some(path.to_owned());
                }
            }
        }
    }
    parse_exec_start_value(trimmed)
}

fn is_mask_symlink(path: &Path) -> bool {
    path == Path::new("/dev/null")
        || fs::read_link(path)
            .ok()
            .is_some_and(|target| target == Path::new("/dev/null"))
}

fn is_usable_file_location(path: &str) -> bool {
    let p = Path::new(path);
    if p == Path::new("/dev/null") || is_mask_symlink(p) {
        return false;
    }
    p.exists() && fs::canonicalize(p).ok().as_deref() != Some(Path::new("/dev/null"))
}

fn compute_file_location(exec_path: Option<&str>, fragment_path: Option<&str>) -> Option<String> {
    exec_path
        .filter(|p| is_usable_file_location(p))
        .or_else(|| fragment_path.filter(|p| is_usable_file_location(p)))
        .map(str::to_owned)
}

fn find_real_unit_in_dirs(dirs: &[&str], unit: &str) -> Option<String> {
    if !is_valid_unit_name(unit) {
        return None;
    }
    for dir in dirs {
        let candidate = Path::new(dir).join(unit);
        if candidate.symlink_metadata().is_ok() && !is_mask_symlink(&candidate) {
            return candidate.to_str().map(str::to_owned);
        }
    }
    None
}

fn compute_deletable_path(
    scope: ServiceScope,
    unit: &str,
    fragment_path: Option<&str>,
    dirs: &[&str],
) -> Option<String> {
    if let Some(path) = fragment_path
        && is_deletable_unit_path_in_dirs(path, unit, dirs)
        && Path::new(path).symlink_metadata().is_ok()
    {
        if !is_mask_symlink(Path::new(path)) {
            return Some(path.to_owned());
        }
        return find_real_unit_in_dirs(dirs, unit).or_else(|| Some(path.to_owned()));
    }
    let primary_candidate = match scope {
        ServiceScope::System => Some(format!("/etc/systemd/system/{unit}")),
        ServiceScope::User => user_config_systemd_dir().map(|dir| format!("{dir}/{unit}")),
    };
    if let Some(candidate) = primary_candidate
        && is_deletable_unit_path_in_dirs(&candidate, unit, dirs)
        && Path::new(&candidate).symlink_metadata().is_ok()
    {
        if !is_mask_symlink(Path::new(&candidate)) {
            return Some(candidate);
        }
        return find_real_unit_in_dirs(dirs, unit).or(Some(candidate));
    }
    find_real_unit_in_dirs(dirs, unit)
}

fn scan_unit_dirs(dirs: &[&str]) -> HashMap<String, UnitFileMeta> {
    let mut map: HashMap<String, UnitFileMeta> = HashMap::new();
    let mut fallback_masked: HashMap<String, UnitFileMeta> = HashMap::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if !name.ends_with(".service") || map.contains_key(name) {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                continue;
            }

            let path = entry.path();
            if file_type.is_symlink() {
                let is_dir = fs::metadata(&path).is_ok_and(|m| m.is_dir());
                if is_dir {
                    continue;
                }
            }

            let fragment_path = path.to_str().map(str::to_owned);
            if is_mask_symlink(&path) {
                fallback_masked
                    .entry(name.to_owned())
                    .or_insert_with(|| UnitFileMeta {
                        fragment_path,
                        description: None,
                        exec_path: None,
                    });
                continue;
            }

            let (description, exec_path) = fs::read_to_string(&path)
                .map(|text| parse_unit_file_text(&text))
                .unwrap_or((None, None));

            map.insert(
                name.to_owned(),
                UnitFileMeta {
                    fragment_path,
                    description,
                    exec_path,
                },
            );
        }
    }
    for (name, meta) in fallback_masked {
        map.entry(name).or_insert(meta);
    }
    map
}

fn parse_unit_file_text(content: &str) -> (Option<String>, Option<String>) {
    let mut section = String::new();
    let mut description: Option<String> = None;
    let mut exec_path: Option<String> = None;

    for logical_line in logical_unit_lines(content) {
        let line = logical_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_owned();
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        if section == "Unit" && key == "Description" {
            if !val.is_empty() {
                description = Some(val.to_owned());
            }
        } else if section == "Service" && key == "ExecStart" && exec_path.is_none() {
            exec_path = parse_exec_start_value(val);
        }
    }

    (description, exec_path)
}

fn logical_unit_lines(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut continuing = false;

    for raw in content.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim_start();
        if continuing && (trimmed.starts_with('#') || trimmed.starts_with(';')) {
            continue;
        }
        if let Some(without_slash) = line.strip_suffix('\\') {
            if !buffer.is_empty() && !buffer.ends_with(char::is_whitespace) {
                buffer.push(' ');
            }
            buffer.push_str(without_slash);
            continuing = true;
        } else {
            if continuing {
                if !buffer.is_empty() && !buffer.ends_with(char::is_whitespace) {
                    buffer.push(' ');
                }
                buffer.push_str(line.trim_start());
                out.push(std::mem::take(&mut buffer));
                continuing = false;
            } else {
                out.push(line.to_owned());
            }
        }
    }
    if continuing && !buffer.is_empty() {
        out.push(buffer);
    }
    out
}

pub(crate) fn parse_exec_start_value(raw: &str) -> Option<String> {
    let mut s = raw.trim_start();
    if s.is_empty() {
        return None;
    }

    // Strip systemd ExecStart= command modifiers (-, @, +, !, :).
    while let Some(rest) = s.strip_prefix(|c| matches!(c, '-' | '@' | '+' | '!' | ':')) {
        s = rest;
    }
    s = s.trim_start();
    if s.is_empty() {
        return None;
    }

    let first = s.chars().next()?;
    if first == '"' || first == '\'' {
        let quote = first;
        let mut path = String::new();
        let mut escaped = false;
        for ch in s[quote.len_utf8()..].chars() {
            if escaped {
                path.push(ch);
                escaped = false;
            } else if ch == '\\' && quote == '"' {
                escaped = true;
            } else if ch == quote {
                break;
            } else {
                path.push(ch);
            }
        }
        return (!path.is_empty()).then_some(path);
    }

    let mut path = String::new();
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            path.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch.is_whitespace() {
            break;
        } else {
            path.push(ch);
        }
    }
    (!path.is_empty()).then_some(path)
}

fn next_token(input: &str) -> Option<(&str, &str)> {
    let trimmed = input.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.find(char::is_whitespace) {
        Some(idx) => Some((&trimmed[..idx], &trimmed[idx..])),
        None => Some((trimmed, "")),
    }
}

fn json_str<'a>(obj: &'a Map<String, Value>, key: &str) -> &'a str {
    obj.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn is_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .any(|line| line.starts_with("Uid:") && line.split_whitespace().nth(2) == Some("0"))
}

pub fn is_valid_unit_name(unit: &str) -> bool {
    if unit.is_empty() || unit.len() > 255 {
        return false;
    }
    if !unit.ends_with(".service") || unit.ends_with("@.service") {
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

fn is_deletable_unit_path_in_dirs(path: &str, unit: &str, dirs: &[&str]) -> bool {
    if !is_valid_unit_name(unit) {
        return false;
    }
    if path.contains("..") || path.contains('\0') {
        return false;
    }
    let p = Path::new(path);
    let Some(file_name) = p.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if file_name != unit {
        return false;
    }
    let Some(parent) = p.parent().and_then(|d| d.to_str()) else {
        return false;
    };
    dirs.contains(&parent)
}

pub fn is_deletable_unit_path_for_scope(scope: ServiceScope, path: &str, unit: &str) -> bool {
    match scope {
        ServiceScope::System => is_deletable_unit_path(path, unit),
        ServiceScope::User => {
            let dirs = unit_dirs_for_scope(ServiceScope::User);
            let dir_strs: Vec<&str> = dirs.iter().map(String::as_str).collect();
            is_deletable_unit_path_in_dirs(path, unit, &dir_strs)
        }
    }
}

pub fn is_deletable_unit_path(path: &str, unit: &str) -> bool {
    is_deletable_unit_path_in_dirs(path, unit, &UNIT_DIRS)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionError {
    AuthCancelled,
    AccessDenied(String),
    NotFound,
    InvalidUnit,
    Failed(String),
}

impl ActionError {
    pub fn message(&self) -> String {
        match self {
            Self::AuthCancelled => "已取消授权".to_owned(),
            Self::AccessDenied(detail) => {
                if detail.is_empty() {
                    "权限不足".to_owned()
                } else {
                    format!("权限不足：{detail}")
                }
            }
            Self::NotFound => "未找到对应的服务或单元文件".to_owned(),
            Self::InvalidUnit => "无效的服务单元名称".to_owned(),
            Self::Failed(detail) => {
                if detail.is_empty() {
                    "操作失败".to_owned()
                } else {
                    detail.clone()
                }
            }
        }
    }

    pub fn localized_message(
        &self,
        common: &serde_json::Value,
        services: &serde_json::Value,
    ) -> String {
        let str_or_dash = |v: &serde_json::Value| v.as_str().unwrap_or("—").to_owned();
        match self {
            Self::AuthCancelled => str_or_dash(&common["errors"]["authCancelled"]),
            Self::AccessDenied(detail) => {
                if detail.is_empty() {
                    str_or_dash(&common["errors"]["permissionDenied"])
                } else {
                    str_or_dash(&common["errors"]["permissionDeniedDetail"])
                        .replace("{detail}", detail)
                }
            }
            Self::NotFound => str_or_dash(&services["actionError"]["notFound"]),
            Self::InvalidUnit => str_or_dash(&services["actionError"]["invalidUnit"]),
            Self::Failed(detail) => {
                if detail.is_empty() {
                    str_or_dash(&common["errors"]["actionFailed"])
                } else {
                    detail.clone()
                }
            }
        }
    }
}

fn run_command(privileged: bool, program: &str, args: &[&str]) -> Result<(), ActionError> {
    let mut cmd = if privileged && !is_root() {
        let mut c = Command::new("/usr/bin/pkexec");
        c.arg(program);
        c.args(args);
        c
    } else {
        let mut c = Command::new(program);
        c.args(args);
        c
    };

    let output = cmd
        .env_remove("LC_ALL")
        .env("LC_MESSAGES", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| ActionError::Failed(format!("无法执行命令：{e}")))?;

    if output.status.success() {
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

pub fn control_service(
    scope: ServiceScope,
    unit: &str,
    action: ServiceAction,
) -> Result<(), ActionError> {
    if !is_valid_unit_name(unit) {
        return Err(ActionError::InvalidUnit);
    }
    if scope == ServiceScope::System && !is_root() {
        let mapped = match action {
            ServiceAction::Start => crate::privileged_proto::ServiceControlAction::Start,
            ServiceAction::Stop => crate::privileged_proto::ServiceControlAction::Stop,
            ServiceAction::Restart => crate::privileged_proto::ServiceControlAction::Restart,
        };
        if let Some(res) = crate::privileged::try_service_control(unit, mapped) {
            return res;
        }
    }
    let verb = match action {
        ServiceAction::Start => "start",
        ServiceAction::Stop => "stop",
        ServiceAction::Restart => "restart",
    };
    match scope {
        ServiceScope::System => run_command(true, "systemctl", &[verb, "--", unit]),
        ServiceScope::User => run_command(false, "systemctl", &["--user", verb, "--", unit]),
    }
}

pub fn set_start_type(
    scope: ServiceScope,
    unit: &str,
    unit_file_state: &str,
    current: Option<StartType>,
    target: StartTypeChoice,
) -> Result<(), ActionError> {
    if !is_valid_unit_name(unit) {
        return Err(ActionError::InvalidUnit);
    }
    if scope == ServiceScope::System && !is_root() {
        let mapped = match target {
            StartTypeChoice::Auto => crate::privileged_proto::ServiceStartTypeTarget::Auto,
            StartTypeChoice::Manual => crate::privileged_proto::ServiceStartTypeTarget::Manual,
            StartTypeChoice::Disabled => crate::privileged_proto::ServiceStartTypeTarget::Disabled,
        };
        if let Some(res) = crate::privileged::try_service_set_start_type(
            unit,
            unit_file_state,
            current == Some(StartType::Disabled),
            mapped,
        ) {
            return res;
        }
    }

    let privileged = scope == ServiceScope::System;
    let user_flag = if scope == ServiceScope::User {
        "--user "
    } else {
        ""
    };
    let run_sc = |args: &[&str]| -> Result<(), ActionError> {
        if scope == ServiceScope::User {
            let mut full = Vec::with_capacity(args.len() + 1);
            full.push("--user");
            full.extend_from_slice(args);
            run_command(false, "systemctl", &full)
        } else {
            run_command(true, "systemctl", args)
        }
    };

    match target {
        StartTypeChoice::Auto => {
            if unit_file_state == "masked-runtime" {
                let script = format!(
                    "systemctl {user_flag}unmask --runtime -- \"$1\" && systemctl {user_flag}enable -- \"$1\""
                );
                run_command(privileged, "/bin/sh", &["-c", &script, "_", unit])
            } else if current == Some(StartType::Disabled) || unit_file_state == "masked" {
                let script = format!(
                    "systemctl {user_flag}unmask -- \"$1\" && systemctl {user_flag}enable -- \"$1\""
                );
                run_command(privileged, "/bin/sh", &["-c", &script, "_", unit])
            } else {
                run_sc(&["enable", "--", unit])
            }
        }
        StartTypeChoice::Manual => {
            if unit_file_state == "masked-runtime" {
                let script = format!(
                    "systemctl {user_flag}unmask --runtime -- \"$1\" && systemctl {user_flag}disable -- \"$1\""
                );
                run_command(privileged, "/bin/sh", &["-c", &script, "_", unit])
            } else if current == Some(StartType::Disabled) || unit_file_state == "masked" {
                let script = format!(
                    "systemctl {user_flag}unmask -- \"$1\" && systemctl {user_flag}disable -- \"$1\""
                );
                run_command(privileged, "/bin/sh", &["-c", &script, "_", unit])
            } else if unit_file_state == "enabled-runtime" {
                run_sc(&["disable", "--runtime", "--", unit])
            } else {
                run_sc(&["disable", "--", unit])
            }
        }
        StartTypeChoice::Disabled => run_sc(&["mask", "--", unit]),
    }
}

pub fn delete_service(
    scope: ServiceScope,
    unit: &str,
    fragment_path: Option<&str>,
) -> Result<(), ActionError> {
    if !is_valid_unit_name(unit) {
        return Err(ActionError::InvalidUnit);
    }

    let dirs = unit_dirs_for_scope(scope);
    let dir_strs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let fallback_unit = match scope {
        ServiceScope::System => Some(format!("/etc/systemd/system/{unit}")),
        ServiceScope::User => user_config_systemd_dir().map(|dir| format!("{dir}/{unit}")),
    };

    let unit_path = match fragment_path {
        Some(path) if is_deletable_unit_path_for_scope(scope, path, unit) => {
            if is_mask_symlink(Path::new(path)) && find_real_unit_in_dirs(&dir_strs, unit).is_some()
            {
                return Err(ActionError::NotFound);
            }
            path.to_owned()
        }
        _ => match fallback_unit.as_deref() {
            Some(candidate)
                if is_deletable_unit_path_in_dirs(candidate, unit, &dir_strs)
                    && Path::new(candidate).symlink_metadata().is_ok() =>
            {
                if is_mask_symlink(Path::new(candidate))
                    && find_real_unit_in_dirs(&dir_strs, unit).is_some()
                {
                    return Err(ActionError::NotFound);
                }
                candidate.to_owned()
            }
            _ => return Err(ActionError::NotFound),
        },
    };

    if scope == ServiceScope::System {
        if !is_root()
            && let Some(res) = crate::privileged::try_service_delete_system(unit, Some(&unit_path))
        {
            return res;
        }
        let script = "\
            systemctl stop -- \"$1\" 2>/dev/null || true; \
            systemctl disable -- \"$1\" 2>/dev/null || true; \
            rm -f -- \"$2\" && \
            rm -f -- \"/etc/systemd/system/$1\" && \
            systemctl daemon-reload && \
            { systemctl reset-failed -- \"$1\" 2>/dev/null || true; }";
        return run_command(true, "/bin/sh", &["-c", script, "_", unit, &unit_path]);
    }

    let user_cfg_unit = fallback_unit.unwrap_or_default();
    if is_root_owned_user_unit_path(&unit_path) {
        // Authenticate and remove the root-owned unit file first so cancelling
        // Polkit authorization leaves running user services completely untouched.
        let removed_via_service = if !is_root() {
            match crate::privileged::try_service_delete_user_root_file(unit, &unit_path) {
                Some(Ok(())) => true,
                Some(Err(err)) => return Err(err),
                None => false,
            }
        } else {
            false
        };
        if !removed_via_service {
            run_command(true, "rm", &["-f", "--", &unit_path])?;
        }
        let _ = run_command(false, "systemctl", &["--user", "stop", "--", unit]);
        let _ = run_command(false, "systemctl", &["--user", "disable", "--", unit]);
        if !user_cfg_unit.is_empty() && Path::new(&user_cfg_unit).symlink_metadata().is_ok() {
            let _ = fs::remove_file(&user_cfg_unit);
        }
        run_command(false, "systemctl", &["--user", "daemon-reload"])?;
        let _ = run_command(false, "systemctl", &["--user", "reset-failed", "--", unit]);
        Ok(())
    } else {
        let script = "\
            systemctl --user stop -- \"$1\" 2>/dev/null || true; \
            systemctl --user disable -- \"$1\" 2>/dev/null || true; \
            rm -f -- \"$2\" && \
            { [ -z \"$3\" ] || rm -f -- \"$3\"; } && \
            systemctl --user daemon-reload && \
            { systemctl --user reset-failed -- \"$1\" 2>/dev/null || true; }";
        run_command(
            false,
            "/bin/sh",
            &["-c", script, "_", unit, &unit_path, &user_cfg_unit],
        )
    }
}

pub fn open_file_location(path: &str) -> Result<(), String> {
    let target = Path::new(path);
    if target == Path::new("/dev/null") || is_mask_symlink(target) {
        return Err(format!("无效的文件路径：{path}"));
    }
    if !target.exists() {
        return Err(format!("路径不存在：{path}"));
    }

    let abs = target
        .canonicalize()
        .unwrap_or_else(|_| target.to_path_buf());
    if abs == Path::new("/dev/null") {
        return Err(format!("无效的文件路径：{path}"));
    }
    let uri = file_uri_from_path(&abs);
    let uri_arg = format!("[\"{uri}\"]");

    if let Ok(output) = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout=3",
            "--dest",
            "org.freedesktop.FileManager1",
            "--object-path",
            "/org/freedesktop/FileManager1",
            "--method",
            "org.freedesktop.FileManager1.ShowItems",
            &uri_arg,
            "",
        ])
        .stdin(Stdio::null())
        .output()
        && output.status.success()
    {
        return Ok(());
    }

    let dir = abs.parent().unwrap_or(&abs);
    Command::new("xdg-open")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("无法打开文件位置：{e}"))?;
    Ok(())
}

fn file_uri_from_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;

    let bytes = path.as_os_str().as_bytes();
    let mut uri = String::from("file://");
    if !bytes.starts_with(b"/") {
        uri.push('/');
    }
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(b as char);
        } else {
            uri.push('%');
            uri.push(hex_upper(b >> 4));
            uri.push(hex_upper(b & 0x0f));
        }
    }
    uri
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceMark {
    pub pinned: bool,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ServiceMarks {
    path: PathBuf,
    entries: BTreeMap<String, ServiceMark>,
    load_failed: bool,
    rev: u64,
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

impl ServiceMarks {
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
            return PathBuf::from(dir).join("argus").join("service_marks.json");
        }
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join(".config")
                .join("argus")
                .join("service_marks.json");
        }
        PathBuf::from(".config/argus/service_marks.json")
    }

    pub fn load() -> Self {
        Self::load_from(Self::default_path())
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
                            entries.insert(key.to_lowercase(), ServiceMark { pinned, note });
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

    pub fn save(&self) -> Result<(), String> {
        if self.load_failed {
            return Err("无法读取原有服务标记文件，已取消覆盖保存".to_owned());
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

        let json = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| e.to_string())?;

        let file_name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("service_marks.json");

        let mut created = None;
        for _ in 0..16 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_name = format!(".{file_name}.tmp.{}.{seq}", std::process::id());
            let candidate = self.path.with_file_name(tmp_name);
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
                Err(err) => return Err(err.to_string()),
            }
        }
        let (tmp_path, mut file) =
            created.ok_or_else(|| "无法创建临时文件保存服务标记".to_owned())?;

        let write_result = (|| -> std::io::Result<()> {
            file.write_all(json.as_bytes())?;
            file.write_all(b"\n")?;
            file.flush()?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }

        if let Err(err) = fs::rename(&tmp_path, &self.path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.to_string());
        }
        Ok(())
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        self.entries
            .get(&key.to_lowercase())
            .is_some_and(|mark| mark.pinned)
    }

    pub fn note(&self, key: &str) -> Option<&str> {
        self.entries
            .get(&key.to_lowercase())
            .and_then(|mark| mark.note.as_deref())
    }

    pub fn toggle_pin(&mut self, key: &str) -> Result<bool, String> {
        let normalized_key = key.to_lowercase();
        let entry = self.entries.entry(normalized_key.clone()).or_default();
        entry.pinned = !entry.pinned;
        let new_state = entry.pinned;
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(&normalized_key);
        }
        self.rev += 1;
        self.save()?;
        Ok(new_state)
    }

    pub fn set_note(&mut self, key: &str, raw: &str) -> Result<Option<String>, String> {
        let normalized_key = key.to_lowercase();
        let normalized_note = Self::normalize_note(raw);
        let entry = self.entries.entry(normalized_key.clone()).or_default();
        entry.note = normalized_note.clone();
        if !entry.pinned && entry.note.is_none() {
            self.entries.remove(&normalized_key);
        }
        self.rev += 1;
        self.save()?;
        Ok(normalized_note)
    }

    pub fn delete_note(&mut self, key: &str) -> Result<(), String> {
        let normalized_key = key.to_lowercase();
        if let Some(entry) = self.entries.get_mut(&normalized_key) {
            entry.note = None;
            if !entry.pinned {
                self.entries.remove(&normalized_key);
            }
            self.rev += 1;
            self.save()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(state: ServiceState, start_type: Option<StartType>) -> ServiceItem {
        ServiceItem {
            scope: ServiceScope::System,
            unit: "demo.service".to_owned(),
            display_name: "demo".to_owned(),
            pid: if state.is_running() { 123 } else { 0 },
            state,
            sub_state: "dead".to_owned(),
            start_type,
            unit_file_state: String::new(),
            description: String::new(),
            fragment_path: None,
            exec_path: None,
            file_location: None,
            deletable_path: None,
            can_stop: true,
            can_start: true,
            is_system_unit: false,
        }
    }

    #[test]
    fn parse_list_units_json_and_plain() {
        let json = r#"[
            {"unit":"accounts-daemon.service","load":"loaded","active":"active","sub":"running","description":"Accounts Service"},
            {"unit":"foo@.service","load":"loaded","active":"inactive","sub":"dead","description":"Template"},
            {"unit":"custom.target","load":"loaded","active":"active","sub":"active","description":"Target"}
        ]"#;
        let parsed_json = parse_list_units_json(json).expect("json parse");
        assert_eq!(parsed_json.len(), 1);
        assert_eq!(parsed_json[0].unit, "accounts-daemon.service");
        assert_eq!(parsed_json[0].load, "loaded");
        assert_eq!(parsed_json[0].active, "active");
        assert_eq!(parsed_json[0].sub, "running");
        assert_eq!(parsed_json[0].description, "Accounts Service");

        let plain = "\
accounts-daemon.service   loaded active   running Accounts Service
foo@.service              loaded inactive dead    Template
anacron.service           loaded inactive dead    Run anacron jobs
";
        let parsed_plain = parse_list_units_plain(plain);
        assert_eq!(parsed_plain.len(), 2);
        assert_eq!(parsed_plain[0].unit, "accounts-daemon.service");
        assert_eq!(parsed_plain[0].description, "Accounts Service");
        assert_eq!(parsed_plain[1].unit, "anacron.service");
        assert_eq!(parsed_plain[1].sub, "dead");
        assert_eq!(parsed_plain[1].description, "Run anacron jobs");
    }

    #[test]
    fn parse_list_unit_files_json_and_plain() {
        let json = r#"[
            {"unit_file":"accounts-daemon.service","state":"enabled","preset":"enabled"},
            {"unit_file":"getty@.service","state":"enabled","preset":"enabled"},
            {"unit_file":"dbus-org.freedesktop.Avahi.service","state":"alias","preset":null},
            {"unit_file":"alsa-utils.service","state":"masked","preset":"enabled"}
        ]"#;
        let parsed_json = parse_list_unit_files_json(json).expect("json parse");
        assert_eq!(
            parsed_json,
            vec![
                UnitFileEntry {
                    unit: "accounts-daemon.service".to_owned(),
                    state: "enabled".to_owned(),
                },
                UnitFileEntry {
                    unit: "alsa-utils.service".to_owned(),
                    state: "masked".to_owned(),
                },
            ]
        );

        let plain = "\
accounts-daemon.service                      enabled         enabled
getty@.service                               enabled         enabled
dbus-org.freedesktop.Avahi.service           alias           -
alsa-utils.service                           masked          enabled
";
        let parsed_plain = parse_list_unit_files_plain(plain);
        assert_eq!(parsed_plain, parsed_json);
    }

    #[test]
    fn parse_systemctl_show_multi_block() {
        let raw = "\
MainPID=1178
ExecStart={ path=/usr/libexec/accounts-daemon ; argv[]=/usr/libexec/accounts-daemon ; ignore_errors=no }
Id=accounts-daemon.service
Description=Accounts Service
LoadState=loaded
ActiveState=active
SubState=running
FragmentPath=/usr/lib/systemd/system/accounts-daemon.service
UnitFileState=enabled
CanStart=yes
CanStop=yes

MainPID=0
ExecStart={ path=/opt/My App/daemon ; argv[]=/opt/My App/daemon --flag ; ignore_errors=yes }
Id=my-app.service
Description=my-app.service
LoadState=loaded
ActiveState=failed
SubState=failed
FragmentPath=/etc/systemd/system/my-app.service
UnitFileState=disabled
CanStart=yes
CanStop=no
";
        let entries = parse_systemctl_show(raw);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "accounts-daemon.service");
        assert_eq!(entries[0].main_pid, 1178);
        assert_eq!(
            entries[0].exec_path.as_deref(),
            Some("/usr/libexec/accounts-daemon")
        );
        assert_eq!(
            entries[0].fragment_path.as_deref(),
            Some("/usr/lib/systemd/system/accounts-daemon.service")
        );
        assert_eq!(entries[0].unit_file_state, "enabled");
        assert!(entries[0].can_start);
        assert!(entries[0].can_stop);

        assert_eq!(entries[1].id, "my-app.service");
        assert_eq!(entries[1].main_pid, 0);
        assert_eq!(entries[1].exec_path.as_deref(), Some("/opt/My App/daemon"));
        assert!(entries[1].can_start);
        assert!(!entries[1].can_stop);
    }

    #[test]
    fn parse_unit_file_exec_start_and_description() {
        let unit1 = "\
[Unit]
Description=Example Daemon

[Service]
ExecStart=-/usr/bin/foo --bar \\
  --baz
";
        let (desc1, exec1) = parse_unit_file_text(unit1);
        assert_eq!(desc1.as_deref(), Some("Example Daemon"));
        assert_eq!(exec1.as_deref(), Some("/usr/bin/foo"));

        let unit2 = "\
[Unit]
Description=Quoted App
[Service]
ExecStart=\"/opt/My App/daemon\" --flag
";
        let (desc2, exec2) = parse_unit_file_text(unit2);
        assert_eq!(desc2.as_deref(), Some("Quoted App"));
        assert_eq!(exec2.as_deref(), Some("/opt/My App/daemon"));

        assert_eq!(
            parse_exec_start_value("@+/usr/sbin/helper -v").as_deref(),
            Some("/usr/sbin/helper")
        );
        assert_eq!(
            parse_exec_start_value("!!:/bin/daemon").as_deref(),
            Some("/bin/daemon")
        );
    }

    #[test]
    fn state_start_type_mapping_and_eligibility() {
        assert_eq!(map_service_state("active"), ServiceState::Running);
        assert_eq!(map_service_state("activating"), ServiceState::StartPending);
        assert_eq!(map_service_state("reloading"), ServiceState::StartPending);
        assert_eq!(map_service_state("deactivating"), ServiceState::StopPending);
        assert_eq!(map_service_state("failed"), ServiceState::Failed);
        assert_eq!(map_service_state("inactive"), ServiceState::Stopped);

        assert_eq!(ServiceState::Running.sort_key(), "running");
        assert_eq!(ServiceState::StartPending.sort_key(), "startPending");
        assert_eq!(ServiceState::StopPending.sort_key(), "stopPending");
        assert_eq!(ServiceState::Failed.sort_key(), "failed");
        assert_eq!(ServiceState::Stopped.sort_key(), "stopped");
        assert_eq!(ServiceState::Failed.locale_key(), None);
        assert_eq!(ServiceState::Running.locale_key(), Some("running"));

        assert_eq!(map_start_type("enabled"), Some(StartType::Auto));
        assert_eq!(map_start_type("enabled-runtime"), Some(StartType::Auto));
        assert_eq!(map_start_type("disabled"), Some(StartType::Manual));
        assert_eq!(map_start_type("indirect"), Some(StartType::Manual));
        assert_eq!(map_start_type("generated"), Some(StartType::Manual));
        assert_eq!(map_start_type("transient"), Some(StartType::Manual));
        assert_eq!(map_start_type("static"), Some(StartType::Static));
        assert_eq!(map_start_type("masked"), Some(StartType::Disabled));
        assert_eq!(map_start_type("masked-runtime"), Some(StartType::Disabled));
        assert_eq!(map_start_type(""), None);

        let stopped_auto = sample_item(ServiceState::Stopped, Some(StartType::Auto));
        assert!(stopped_auto.can_perform_start());
        assert!(!stopped_auto.can_perform_stop());
        assert!(!stopped_auto.can_perform_restart());
        assert!(stopped_auto.can_set_auto());

        let masked = sample_item(ServiceState::Stopped, Some(StartType::Disabled));
        assert!(!masked.can_perform_start());

        let running_static = sample_item(ServiceState::Running, Some(StartType::Static));
        assert!(!running_static.can_perform_start());
        assert!(running_static.can_perform_stop());
        assert!(running_static.can_perform_restart());
        assert!(!running_static.can_set_auto());

        let mut running_disabled = sample_item(ServiceState::Running, Some(StartType::Disabled));
        assert!(running_disabled.can_perform_stop());
        assert!(!running_disabled.can_perform_restart());

        running_disabled.start_type = Some(StartType::Auto);
        running_disabled.can_start = false;
        assert!(!running_disabled.can_perform_restart());

        let pending = sample_item(ServiceState::StartPending, Some(StartType::Auto));
        assert!(!pending.can_perform_start());
        assert!(!pending.can_perform_stop());
        assert!(!pending.can_perform_restart());
    }

    #[test]
    fn scan_unit_dirs_falls_through_dev_null_mask_and_rejects_dev_null_file_location() {
        use std::os::unix::fs::symlink;

        let root = env::temp_dir().join(format!("argus-mask-fallthrough-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let etc_dir = root.join("etc/systemd/system");
        let usr_dir = root.join("usr/lib/systemd/system");
        fs::create_dir_all(&etc_dir).unwrap();
        fs::create_dir_all(&usr_dir).unwrap();

        let mask_link = etc_dir.join("ssh.service");
        symlink("/dev/null", &mask_link).unwrap();

        let exec_bin = root.join("usr/sbin/sshd");
        fs::create_dir_all(exec_bin.parent().unwrap()).unwrap();
        fs::write(&exec_bin, b"#!/bin/sh\n").unwrap();

        let usr_unit = usr_dir.join("ssh.service");
        fs::write(
            &usr_unit,
            format!(
                "[Unit]\nDescription=OpenBSD Secure Shell server\n[Service]\nExecStart={}\n",
                exec_bin.display()
            ),
        )
        .unwrap();

        // Standalone mask link with no real unit file
        let orphan_mask = etc_dir.join("orphan.service");
        symlink("/dev/null", &orphan_mask).unwrap();

        let dir_strs = [etc_dir.to_str().unwrap(), usr_dir.to_str().unwrap()];
        let scanned = scan_unit_dirs(&dir_strs);

        let ssh = scanned.get("ssh.service").expect("ssh metadata found");
        assert_eq!(ssh.fragment_path.as_deref(), usr_unit.to_str());
        assert_eq!(
            ssh.description.as_deref(),
            Some("OpenBSD Secure Shell server")
        );
        assert_eq!(ssh.exec_path.as_deref(), exec_bin.to_str());

        let orphan = scanned.get("orphan.service").expect("orphan mask recorded");
        assert_eq!(orphan.fragment_path.as_deref(), orphan_mask.to_str());
        assert_eq!(orphan.description, None);
        assert_eq!(orphan.exec_path, None);

        // file_location rejects /dev/null and mask symlinks
        assert_eq!(compute_file_location(None, orphan_mask.to_str()), None);
        assert_eq!(
            compute_file_location(Some("/dev/null"), usr_unit.to_str()),
            usr_unit.to_str().map(str::to_owned)
        );
        assert_eq!(
            compute_file_location(Some("/nonexistent/bin"), usr_unit.to_str()),
            usr_unit.to_str().map(str::to_owned)
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn file_uri_escaping_handles_special_chars_and_utf8() {
        let p = Path::new("/opt/My \"App\"/[v1]\\服务.service");
        let uri = file_uri_from_path(p);
        assert_eq!(
            uri,
            "file:///opt/My%20%22App%22/%5Bv1%5D%5C%E6%9C%8D%E5%8A%A1.service"
        );
    }

    #[test]
    fn security_validation_unit_and_path() {
        assert!(is_valid_unit_name("accounts-daemon.service"));
        assert!(is_valid_unit_name("getty@tty1.service"));
        assert!(is_valid_unit_name(
            "systemd-fsck@dev-disk-by\\x2duuid-293A\\x2dFB9D.service"
        ));

        assert!(!is_valid_unit_name(""));
        assert!(!is_valid_unit_name("../evil.service"));
        assert!(!is_valid_unit_name("/usr/bin/bash"));
        assert!(!is_valid_unit_name("foo@.service"));
        assert!(!is_valid_unit_name("-flag.service"));
        assert!(!is_valid_unit_name(".hidden.service"));
        assert!(!is_valid_unit_name("foo;id.service"));
        assert!(!is_valid_unit_name("foo$(id).service"));
        assert!(!is_valid_unit_name("foo bar.service"));
        assert!(!is_valid_unit_name("foo\nbar.service"));

        assert!(is_deletable_unit_path(
            "/etc/systemd/system/my-app.service",
            "my-app.service"
        ));
        assert!(is_deletable_unit_path(
            "/usr/lib/systemd/system/my-app.service",
            "my-app.service"
        ));
        assert!(!is_deletable_unit_path("/usr/bin/bash", "bash"));
        assert!(!is_deletable_unit_path(
            "/etc/systemd/system/../my-app.service",
            "my-app.service"
        ));
        assert!(!is_deletable_unit_path(
            "/etc/systemd/system/other.service",
            "my-app.service"
        ));
        assert!(!is_deletable_unit_path(
            "/etc/systemd/system/sub/my-app.service",
            "my-app.service"
        ));
    }

    #[test]
    fn service_marks_roundtrip_and_normalize_note() {
        assert_eq!(ServiceMarks::normalize_note("   \t \n  "), None);
        assert_eq!(
            ServiceMarks::normalize_note("  hello   world\nfrom\targus "),
            Some("hello world from argus".to_owned())
        );
        let long = "a".repeat(120);
        let norm = ServiceMarks::normalize_note(&long).expect("non-empty");
        assert_eq!(norm.chars().count(), 80);

        let dir = env::temp_dir().join(format!("argus-service-marks-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("service_marks.json");

        let mut marks = ServiceMarks::load_from(path.clone());
        assert!(!marks.is_pinned("Demo.service"));
        assert_eq!(marks.note("Demo.service"), None);

        assert!(marks.toggle_pin("Demo.service").unwrap());
        assert_eq!(marks.rev(), 1);
        assert_eq!(
            marks
                .set_note("Demo.service", "  important   service  ")
                .unwrap(),
            Some("important service".to_owned())
        );
        assert_eq!(marks.rev(), 2);

        let reloaded = ServiceMarks::load_from(path.clone());
        assert!(reloaded.is_pinned("demo.service"));
        assert_eq!(reloaded.note("demo.service"), Some("important service"));
        assert_eq!(reloaded.rev(), 0);

        let mut marks2 = reloaded;
        marks2.delete_note("demo.service").unwrap();
        assert_eq!(marks2.rev(), 1);
        assert!(marks2.is_pinned("demo.service"));
        assert_eq!(marks2.note("demo.service"), None);

        assert!(!marks2.toggle_pin("demo.service").unwrap());
        assert_eq!(marks2.rev(), 2);
        let reloaded2 = ServiceMarks::load_from(path.clone());
        assert!(!reloaded2.is_pinned("demo.service"));
        assert_eq!(reloaded2.note("demo.service"), None);

        // Multi-byte UTF-8 80-char truncation
        let utf8_long = "服务备注".repeat(30); // 120 chars
        let utf8_norm = ServiceMarks::normalize_note(&utf8_long).expect("non-empty");
        assert_eq!(utf8_norm.chars().count(), 80);

        // load_failed protection refuses to overwrite corrupted file
        fs::write(&path, "{not valid json").unwrap();
        let mut broken = ServiceMarks::load_from(path.clone());
        assert!(broken.load_failed);
        assert!(broken.toggle_pin("demo.service").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{not valid json");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_app_unit_filter_excludes_transient_generated_static_and_templates() {
        assert!(is_excluded_user_app_unit(
            "app-contoso\\x2dbrowser@3c9f1a.service",
            "transient"
        ));
        assert!(is_excluded_user_app_unit(
            "app-contoso\\x2dbrowser@3c9f1a.service",
            ""
        ));
        assert!(is_excluded_user_app_unit(
            "app-Contoso@autostart.service",
            "generated"
        ));
        assert!(is_excluded_user_app_unit(
            "app-org.example.viewer.service",
            "static"
        ));

        assert!(!is_excluded_user_app_unit(
            "contoso-worker.service",
            "enabled"
        ));
        assert!(!is_excluded_user_app_unit("pipewire.service", "static"));
        assert!(!is_excluded_user_app_unit("dbus.service", "static"));
        assert!(!is_excluded_user_app_unit("app-custom.service", "enabled"));
        assert!(!is_excluded_user_app_unit("app-custom.service", "disabled"));
    }

    #[test]
    fn mark_key_and_user_deletable_path_classification() {
        let mut sys = sample_item(ServiceState::Running, Some(StartType::Auto));
        sys.unit = "dbus.service".to_owned();
        let mut usr = sys.clone();
        usr.scope = ServiceScope::User;

        assert_eq!(sys.mark_key(), "dbus.service");
        assert_eq!(usr.mark_key(), "user:dbus.service");
        assert_ne!(sys.key(), usr.key());

        if let Some(cfg_dir) = user_config_systemd_dir() {
            let user_unit = format!("{cfg_dir}/foo.service");
            assert!(is_deletable_unit_path_for_scope(
                ServiceScope::User,
                &user_unit,
                "foo.service"
            ));
            assert!(!is_root_owned_user_unit_path(&user_unit));
        }
        let sys_user_unit = "/usr/lib/systemd/user/bar.service";
        assert!(is_deletable_unit_path_for_scope(
            ServiceScope::User,
            sys_user_unit,
            "bar.service"
        ));
        assert!(is_root_owned_user_unit_path(sys_user_unit));

        assert!(!is_deletable_unit_path_for_scope(
            ServiceScope::User,
            "/tmp/foo.service",
            "foo.service"
        ));
    }

    #[test]
    fn live_collector_smoke_readonly() {
        let mut collector = ServiceCollector::new();
        let snap = collector.collect(true);
        assert!(snap.loaded);
        if snap.error.is_none() {
            assert!(snap.total > 0);
            assert_eq!(snap.total, snap.items.len());
            assert!(snap.running <= snap.total);
            let mut keys = std::collections::HashSet::new();
            let mut sys_count = 0usize;
            let mut user_count = 0usize;
            for item in &snap.items {
                assert!(keys.insert(item.key()), "duplicate key {:?}", item.key());
                if item.is_user() {
                    user_count += 1;
                } else {
                    sys_count += 1;
                }
            }
            assert!(sys_count > 0);
            eprintln!("live_collector_smoke_readonly: system={sys_count}, user={user_count}");
        }
    }

    #[test]
    fn clear_caches_empties_scope_and_user_state() {
        let mut collector = ServiceCollector::new();
        collector
            .system
            .unit_files
            .insert("demo.service".to_owned(), "enabled".to_owned());
        collector
            .system
            .disk_meta
            .insert("demo.service".to_owned(), UnitFileMeta::default());
        collector
            .system
            .show_cache
            .insert("demo.service".to_owned(), ShowEntry::default());
        collector
            .system
            .prev_active
            .insert("demo.service".to_owned(), "active".to_owned());
        collector.system.last_unit_files_refresh = Some(Instant::now());

        collector
            .user
            .unit_files
            .insert("user-demo.service".to_owned(), "enabled".to_owned());
        collector
            .user
            .disk_meta
            .insert("user-demo.service".to_owned(), UnitFileMeta::default());
        collector.user.last_unit_files_refresh = Some(Instant::now());

        collector
            .last_user_items
            .push(sample_item(ServiceState::Running, Some(StartType::Auto)));
        collector.last_user_running = 1;
        collector.user_retry_after = Some(Instant::now());

        collector.clear_caches();

        assert!(collector.system.unit_files.is_empty());
        assert!(collector.system.disk_meta.is_empty());
        assert!(collector.system.show_cache.is_empty());
        assert!(collector.system.prev_active.is_empty());
        assert!(collector.system.last_unit_files_refresh.is_none());
        assert!(collector.user.unit_files.is_empty());
        assert!(collector.user.disk_meta.is_empty());
        assert!(collector.user.last_unit_files_refresh.is_none());
        assert!(collector.last_user_items.is_empty());
        assert_eq!(collector.last_user_running, 0);
        assert!(collector.user_retry_after.is_none());
    }
}
