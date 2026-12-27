use serde::{Deserialize, Serialize};
use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub use crate::rules::ProcessRule;
pub use crate::units::{ByteUnitStyle, NetworkSpeedUnit};
pub use crate::updater::UpdateSettings;

pub const AUTOSTART_FILENAME: &str = "dev.argus.taskmanager.desktop";
const MAX_DESKTOP_ENTRY_BYTES: u64 = 256 * 1024;

pub const REFRESH_INTERVAL_MS_OPTIONS: [u64; 4] = [500, 1000, 2000, 5000];
pub const MINIMIZED_REFRESH_SECONDS_OPTIONS: [u64; 6] = [1, 2, 5, 10, 30, 60];
pub const HIDE_RELEASE_MEMORY_MINUTES_OPTIONS: [Option<u32>; 6] =
    [None, Some(0), Some(1), Some(5), Some(10), Some(30)];
pub const HISTORY_MAX_PROCESSES_OPTIONS: [Option<usize>; 5] =
    [Some(0), Some(10), Some(20), Some(50), None];
pub const HISTORY_RETENTION_DAYS_OPTIONS: [Option<u32>; 6] =
    [Some(1), Some(7), Some(30), Some(90), Some(365), None];
pub const HISTORY_RETENTION_MAX_MB_OPTIONS: [Option<u64>; 7] = [
    Some(100),
    Some(500),
    Some(1024),
    Some(2048),
    Some(5120),
    Some(10240),
    None,
];
pub const HISTORY_ROLLUP_DAYS_OPTIONS: [Option<u32>; 6] =
    [Some(1), Some(3), Some(7), Some(14), Some(30), None];

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn tr(key: &str) -> &'static str {
    crate::i18n::settings_tr(key)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultPage {
    #[default]
    Processes,
    Performance,
    Services,
    Startup,
    Connections,
    History,
    Components,
}

impl DefaultPage {
    pub const ALL: [Self; 7] = [
        Self::Processes,
        Self::Performance,
        Self::Services,
        Self::Startup,
        Self::Connections,
        Self::History,
        Self::Components,
    ];

    pub const fn shell_key(self) -> &'static str {
        match self {
            Self::Processes => "processes",
            Self::Performance => "performance",
            Self::Services => "services",
            Self::Startup => "startup",
            Self::Connections => "network",
            Self::History => "history",
            Self::Components => "components",
        }
    }
}

fn deserialize_default_page<'de, D>(deserializer: D) -> Result<DefaultPage, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("processes") => DefaultPage::Processes,
        Some("performance") => DefaultPage::Performance,
        Some("services") => DefaultPage::Services,
        Some("startup") => DefaultPage::Startup,
        Some("connections") | Some("network") => DefaultPage::Connections,
        Some("history") => DefaultPage::History,
        Some("components") => DefaultPage::Components,
        _ => DefaultPage::Processes,
    })
}

static KERNEL_SENSORS_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn kernel_sensors_enabled() -> bool {
    KERNEL_SENSORS_ENABLED.load(Ordering::Acquire)
}

pub fn sync_kernel_sensors_enabled(enabled: bool) {
    KERNEL_SENSORS_ENABLED.store(enabled, Ordering::Release);
}

fn default_true() -> bool {
    true
}

fn default_ui_scale() -> u16 {
    AppSettings::UI_SCALE_DEFAULT
}

fn default_font_size() -> u16 {
    AppSettings::FONT_SIZE_DEFAULT
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "zh-TW")]
    ZhTw,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "de")]
    De,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "ko")]
    Ko,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "ru")]
    Ru,
    #[serde(rename = "tr")]
    Tr,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "he")]
    He,
    #[serde(rename = "uk")]
    Uk,
}

impl Language {
    pub const ALL: [Self; 14] = [
        Self::System,
        Self::ZhCn,
        Self::ZhTw,
        Self::En,
        Self::Es,
        Self::De,
        Self::Ja,
        Self::Ko,
        Self::Fr,
        Self::Ru,
        Self::Tr,
        Self::PtBr,
        Self::He,
        Self::Uk,
    ];

    pub const fn native_label(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::ZhCn => Some("简体中文"),
            Self::ZhTw => Some("繁體中文"),
            Self::En => Some("English"),
            Self::Es => Some("Español"),
            Self::De => Some("Deutsch"),
            Self::Ja => Some("日本語"),
            Self::Ko => Some("한국어"),
            Self::Fr => Some("Français"),
            Self::Ru => Some("Русский"),
            Self::Tr => Some("Türkçe"),
            Self::PtBr => Some("Português (Brasil)"),
            Self::He => Some("עברית"),
            Self::Uk => Some("Українська"),
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::En => "en",
            Self::Es => "es",
            Self::De => "de",
            Self::Ja => "ja",
            Self::Ko => "ko",
            Self::Fr => "fr",
            Self::Ru => "ru",
            Self::Tr => "tr",
            Self::PtBr => "pt-BR",
            Self::He => "he",
            Self::Uk => "uk",
        }
    }
}

fn deserialize_language<'de, D>(deserializer: D) -> Result<Language, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some(code) => Language::ALL
            .into_iter()
            .find(|lang| lang.code() == code)
            .unwrap_or(Language::System),
        None => Language::System,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

fn deserialize_theme_mode<'de, D>(deserializer: D) -> Result<ThemeMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("system") => ThemeMode::System,
        Some("light") => ThemeMode::Light,
        Some("dark") => ThemeMode::Dark,
        _ => ThemeMode::System,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavPosition {
    Side,
    #[default]
    Top,
}

fn deserialize_nav_position<'de, D>(deserializer: D) -> Result<NavPosition, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("side") => NavPosition::Side,
        Some("top") => NavPosition::Top,
        _ => NavPosition::Top,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverviewStripMode {
    #[default]
    Auto,
    AlwaysShow,
    Hide,
}

fn deserialize_overview_strip_mode<'de, D>(deserializer: D) -> Result<OverviewStripMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("auto") => OverviewStripMode::Auto,
        Some("always_show") => OverviewStripMode::AlwaysShow,
        Some("hide") => OverviewStripMode::Hide,
        _ => OverviewStripMode::Auto,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupByUserMode {
    #[default]
    Auto,
    Always,
    Never,
}

fn deserialize_group_by_user_mode<'de, D>(deserializer: D) -> Result<GroupByUserMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("auto") => GroupByUserMode::Auto,
        Some("always") => GroupByUserMode::Always,
        Some("never") => GroupByUserMode::Never,
        _ => GroupByUserMode::Auto,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessHideRules {
    pub always_show: Vec<String>,
    pub always_hide: Vec<String>,
}

impl ProcessHideRules {
    pub fn normalize_pattern(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }

    fn add_rule(target: &mut Vec<String>, opposite: &mut Vec<String>, raw: &str) -> bool {
        let Some(pattern) = Self::normalize_pattern(raw) else {
            return false;
        };
        let prev_opp_len = opposite.len();
        opposite.retain(|existing| !existing.eq_ignore_ascii_case(&pattern));
        let removed_conflict = opposite.len() != prev_opp_len;
        if target
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&pattern))
        {
            return removed_conflict;
        }
        target.push(pattern);
        true
    }

    pub fn add_always_show(&mut self, raw: &str) -> bool {
        Self::add_rule(&mut self.always_show, &mut self.always_hide, raw)
    }

    pub fn add_always_hide(&mut self, raw: &str) -> bool {
        Self::add_rule(&mut self.always_hide, &mut self.always_show, raw)
    }

    pub fn remove_always_show(&mut self, index: usize) -> bool {
        if index < self.always_show.len() {
            self.always_show.remove(index);
            true
        } else {
            false
        }
    }

    pub fn remove_always_hide(&mut self, index: usize) -> bool {
        if index < self.always_hide.len() {
            self.always_hide.remove(index);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.always_show.clear();
        self.always_hide.clear();
    }

    pub fn matches_process(patterns: &[String], name: &str, executable: &str) -> bool {
        let proc_name = name.trim();
        let exe_trimmed = executable.trim();
        let exe_clean = exe_trimmed
            .strip_suffix(" (deleted)")
            .unwrap_or(exe_trimmed);
        let exe_base = exe_clean.rsplit('/').next().unwrap_or(exe_clean);

        patterns.iter().any(|raw| {
            let pat = raw.trim();
            if pat.is_empty() {
                return false;
            }
            let matches_name = !proc_name.is_empty() && proc_name.eq_ignore_ascii_case(pat);
            let matches_base = !exe_base.is_empty() && exe_base.eq_ignore_ascii_case(pat);
            let matches_full_exe =
                pat.contains('/') && !exe_clean.is_empty() && exe_clean.eq_ignore_ascii_case(pat);
            matches_name || matches_base || matches_full_exe
        })
    }

    pub fn should_hide(&self, name: &str, executable: &str, is_system: bool) -> bool {
        if Self::matches_process(&self.always_show, name, executable) {
            return false;
        }
        if Self::matches_process(&self.always_hide, name, executable) {
            return true;
        }
        is_system
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NameBadgesSettings {
    #[serde(default = "default_true")]
    pub elevated: bool,
    #[serde(default = "default_true")]
    pub suspended: bool,
    #[serde(default = "default_true")]
    pub sandbox: bool,
    #[serde(default = "default_true")]
    pub service: bool,
}

impl Default for NameBadgesSettings {
    fn default() -> Self {
        Self {
            elevated: true,
            suspended: true,
            sandbox: true,
            service: true,
        }
    }
}

impl NameBadgesSettings {
    pub const TOTAL: usize = 4;

    pub const fn enabled_count(self) -> usize {
        (self.elevated as usize)
            + (self.suspended as usize)
            + (self.sandbox as usize)
            + (self.service as usize)
    }
}

fn deserialize_clamped_u16<'de, D>(
    deserializer: D,
    default: u16,
    min: u16,
    max: u16,
) -> Result<u16, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    if let Some(n) = value.as_i64() {
        Ok(n.clamp(i64::from(min), i64::from(max)) as u16)
    } else if let Some(n) = value.as_u64() {
        Ok(n.clamp(u64::from(min), u64::from(max)) as u16)
    } else {
        Ok(default)
    }
}

fn deserialize_ui_scale<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserialize_clamped_u16(
        deserializer,
        AppSettings::UI_SCALE_DEFAULT,
        AppSettings::UI_SCALE_MIN,
        AppSettings::UI_SCALE_MAX,
    )
}

fn deserialize_font_size<'de, D>(deserializer: D) -> Result<u16, D::Error>
where
    D: serde::Deserializer<'de>,
{
    deserialize_clamped_u16(
        deserializer,
        AppSettings::FONT_SIZE_DEFAULT,
        AppSettings::FONT_SIZE_MIN,
        AppSettings::FONT_SIZE_MAX,
    )
}

fn deserialize_optional_font<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }))
}

fn default_global_hotkey() -> Option<String> {
    Some(crate::global_hotkey::GlobalHotkey::default_toggle().to_canonical_string())
}

fn deserialize_global_hotkey<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if let Some(hk) = crate::global_hotkey::GlobalHotkey::parse(trimmed) {
                Some(hk.to_canonical_string())
            } else {
                default_global_hotkey()
            }
        }
        _ => default_global_hotkey(),
    })
}

fn default_refresh_interval_ms() -> u64 {
    1000
}

fn default_minimized_refresh_seconds() -> u64 {
    5
}

fn default_hide_release_memory_minutes() -> Option<u32> {
    Some(10)
}

fn default_history_max_processes() -> Option<usize> {
    Some(20)
}

fn default_history_retention_days() -> Option<u32> {
    Some(7)
}

fn default_history_retention_max_mb() -> Option<u64> {
    Some(500)
}

fn default_history_rollup_days() -> Option<u32> {
    Some(7)
}

fn deserialize_refresh_interval_ms<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_u64()
        .filter(|v| REFRESH_INTERVAL_MS_OPTIONS.contains(v))
        .unwrap_or_else(default_refresh_interval_ms))
}

fn deserialize_minimized_refresh_seconds<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value
        .as_u64()
        .filter(|v| MINIMIZED_REFRESH_SECONDS_OPTIONS.contains(v))
        .unwrap_or_else(default_minimized_refresh_seconds))
}

fn deserialize_hide_release_memory_minutes<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .map(Some)
            .filter(|opt| HIDE_RELEASE_MEMORY_MINUTES_OPTIONS.contains(opt))
            .unwrap_or_else(default_hide_release_memory_minutes),
        _ => default_hide_release_memory_minutes(),
    })
}

fn deserialize_byte_unit_style<'de, D>(deserializer: D) -> Result<ByteUnitStyle, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("traditional") => ByteUnitStyle::Traditional,
        Some("binary") | Some("iec") => ByteUnitStyle::Binary,
        Some("decimal") | Some("si") => ByteUnitStyle::Decimal,
        _ => ByteUnitStyle::Traditional,
    })
}

fn deserialize_network_speed_unit<'de, D>(deserializer: D) -> Result<NetworkSpeedUnit, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("bytes_per_second") | Some("bytes") => NetworkSpeedUnit::BytesPerSecond,
        Some("bits_per_second") | Some("bits") => NetworkSpeedUnit::BitsPerSecond,
        _ => NetworkSpeedUnit::BytesPerSecond,
    })
}

fn deserialize_history_max_processes<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .map(Some)
            .filter(|opt| HISTORY_MAX_PROCESSES_OPTIONS.contains(opt))
            .unwrap_or_else(default_history_max_processes),
        _ => default_history_max_processes(),
    })
}

fn deserialize_history_retention_days<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .map(Some)
            .filter(|opt| HISTORY_RETENTION_DAYS_OPTIONS.contains(opt))
            .unwrap_or_else(default_history_retention_days),
        _ => default_history_retention_days(),
    })
}

fn deserialize_history_retention_max_mb<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(n) => n
            .as_u64()
            .map(Some)
            .filter(|opt| HISTORY_RETENTION_MAX_MB_OPTIONS.contains(opt))
            .unwrap_or_else(default_history_retention_max_mb),
        _ => default_history_retention_max_mb(),
    })
}

fn deserialize_history_rollup_days<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => None,
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .map(Some)
            .filter(|opt| HISTORY_ROLLUP_DAYS_OPTIONS.contains(opt))
            .unwrap_or_else(default_history_rollup_days),
        _ => default_history_rollup_days(),
    })
}

fn deserialize_optional_abs_dir<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(value.as_str().and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.chars().any(char::is_control)
            || !Path::new(trimmed).is_absolute()
        {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub processor_details: bool,
    #[serde(default = "default_true")]
    pub sensors: bool,
    #[serde(default = "default_true")]
    pub memory_details: bool,
    #[serde(default = "default_true")]
    pub system_counts: bool,
    #[serde(default = "default_true")]
    pub per_disk: bool,
    #[serde(default = "default_true")]
    pub per_nic: bool,
    #[serde(default = "default_true")]
    pub per_gpu: bool,
    #[serde(default = "default_true")]
    pub battery_details: bool,
    #[serde(default = "default_true")]
    pub process_disk_io: bool,
    #[serde(default = "default_true")]
    pub process_gpu_and_counts: bool,
    #[serde(
        default = "default_history_max_processes",
        deserialize_with = "deserialize_history_max_processes"
    )]
    pub max_processes_per_frame: Option<usize>,
    #[serde(
        default = "default_history_retention_days",
        deserialize_with = "deserialize_history_retention_days"
    )]
    pub retention_days: Option<u32>,
    #[serde(
        default = "default_history_retention_max_mb",
        deserialize_with = "deserialize_history_retention_max_mb"
    )]
    pub retention_max_mb: Option<u64>,
    #[serde(
        default = "default_history_rollup_days",
        deserialize_with = "deserialize_history_rollup_days"
    )]
    pub rollup_after_days: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_abs_dir"
    )]
    pub storage_dir: Option<String>,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            processor_details: true,
            sensors: true,
            memory_details: true,
            system_counts: true,
            per_disk: true,
            per_nic: true,
            per_gpu: true,
            battery_details: true,
            process_disk_io: true,
            process_gpu_and_counts: true,
            max_processes_per_frame: default_history_max_processes(),
            retention_days: default_history_retention_days(),
            retention_max_mb: default_history_retention_max_mb(),
            rollup_after_days: default_history_rollup_days(),
            storage_dir: None,
        }
    }
}

fn deserialize_process_rules<'de, D>(deserializer: D) -> Result<Vec<ProcessRule>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(arr) = value.as_array() else {
        return Ok(Vec::new());
    };
    let mut out: Vec<ProcessRule> = Vec::new();
    for item in arr {
        let Ok(mut rule) = serde_json::from_value::<ProcessRule>(item.clone()) else {
            continue;
        };
        let Some(norm) = ProcessRule::normalize_pattern(&rule.pattern) else {
            continue;
        };
        rule.pattern = norm;
        if !out
            .iter()
            .any(|existing| existing.pattern.eq_ignore_ascii_case(&rule.pattern))
        {
            out.push(rule);
        }
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(deserialize_with = "deserialize_default_page")]
    pub default_page: DefaultPage,
    #[serde(default = "default_true")]
    pub kernel_sensors_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_xfce_shortcut: Option<String>,
    #[serde(default)]
    pub global_hotkey_enabled: bool,
    #[serde(
        default = "default_global_hotkey",
        deserialize_with = "deserialize_global_hotkey"
    )]
    pub global_hotkey: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_xfce_toggle_shortcut: Option<String>,
    #[serde(default, deserialize_with = "deserialize_language")]
    pub language: Language,
    #[serde(default, deserialize_with = "deserialize_theme_mode")]
    pub theme: ThemeMode,
    #[serde(default, deserialize_with = "deserialize_nav_position")]
    pub nav_position: NavPosition,
    #[serde(
        default = "default_ui_scale",
        deserialize_with = "deserialize_ui_scale"
    )]
    pub ui_scale: u16,
    #[serde(
        default = "default_font_size",
        deserialize_with = "deserialize_font_size"
    )]
    pub font_size: u16,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_font"
    )]
    pub ui_font: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_font"
    )]
    pub mono_font: Option<String>,
    #[serde(default, deserialize_with = "deserialize_overview_strip_mode")]
    pub process_overview_strip: OverviewStripMode,
    #[serde(default)]
    pub hide_rules: ProcessHideRules,
    #[serde(default, deserialize_with = "deserialize_group_by_user_mode")]
    pub group_by_user: GroupByUserMode,
    #[serde(default = "default_true")]
    pub pause_sort_on_hover: bool,
    #[serde(default = "default_true")]
    pub confirm_end_process: bool,
    #[serde(default = "default_true")]
    pub resource_leak_alert: bool,
    #[serde(default)]
    pub name_badges: NameBadgesSettings,
    #[serde(
        default = "default_refresh_interval_ms",
        deserialize_with = "deserialize_refresh_interval_ms"
    )]
    pub refresh_interval_ms: u64,
    #[serde(
        default = "default_minimized_refresh_seconds",
        deserialize_with = "deserialize_minimized_refresh_seconds"
    )]
    pub minimized_refresh_seconds: u64,
    #[serde(
        default = "default_hide_release_memory_minutes",
        deserialize_with = "deserialize_hide_release_memory_minutes"
    )]
    pub hide_release_memory_minutes: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_byte_unit_style")]
    pub byte_unit: ByteUnitStyle,
    #[serde(default, deserialize_with = "deserialize_network_speed_unit")]
    pub network_speed_unit: NetworkSpeedUnit,
    #[serde(default)]
    pub history: HistorySettings,
    #[serde(default, deserialize_with = "deserialize_process_rules")]
    pub rules: Vec<ProcessRule>,
    #[serde(default)]
    pub update: UpdateSettings,
    #[serde(default)]
    pub onboarding_completed: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_page: DefaultPage::Processes,
            kernel_sensors_enabled: true,
            saved_xfce_shortcut: None,
            global_hotkey_enabled: false,
            global_hotkey: default_global_hotkey(),
            saved_xfce_toggle_shortcut: None,
            language: Language::System,
            theme: ThemeMode::System,
            nav_position: NavPosition::Top,
            ui_scale: Self::UI_SCALE_DEFAULT,
            font_size: Self::FONT_SIZE_DEFAULT,
            ui_font: None,
            mono_font: None,
            process_overview_strip: OverviewStripMode::Auto,
            hide_rules: ProcessHideRules::default(),
            group_by_user: GroupByUserMode::Auto,
            pause_sort_on_hover: true,
            confirm_end_process: true,
            resource_leak_alert: true,
            name_badges: NameBadgesSettings::default(),
            refresh_interval_ms: default_refresh_interval_ms(),
            minimized_refresh_seconds: default_minimized_refresh_seconds(),
            hide_release_memory_minutes: default_hide_release_memory_minutes(),
            byte_unit: ByteUnitStyle::Traditional,
            network_speed_unit: NetworkSpeedUnit::BytesPerSecond,
            history: HistorySettings::default(),
            rules: Vec::new(),
            update: UpdateSettings::default(),
            onboarding_completed: false,
        }
    }
}

fn config_base_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".config"))
        })
}

fn atomic_write_file(path: &Path, prefix: &str, mode: u32, content: &[u8]) -> io::Result<()> {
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

impl AppSettings {
    pub const UI_SCALE_DEFAULT: u16 = 100;
    pub const UI_SCALE_MIN: u16 = 80;
    pub const UI_SCALE_MAX: u16 = 150;
    pub const FONT_SIZE_DEFAULT: u16 = 13;
    pub const FONT_SIZE_MIN: u16 = 11;
    pub const FONT_SIZE_MAX: u16 = 20;

    fn path() -> Option<PathBuf> {
        Some(config_base_dir()?.join("argus-linux").join("settings.json"))
    }

    pub fn load() -> Self {
        let settings = Self::path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default();
        sync_kernel_sensors_enabled(settings.kernel_sensors_enabled);
        crate::i18n::set_language(settings.language);
        crate::units::sync(settings.byte_unit, settings.network_speed_unit);
        settings
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(data) = fs::read(path) else {
            return Self::default();
        };
        serde_json::from_slice(&data).unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path().ok_or_else(|| io::Error::other("No configuration directory"))?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        atomic_write_file(path, "settings", 0o600, &data)
    }

    pub fn parsed_global_hotkey(&self) -> Option<crate::global_hotkey::GlobalHotkey> {
        self.global_hotkey
            .as_deref()
            .and_then(crate::global_hotkey::GlobalHotkey::parse)
    }
}

fn user_autostart_dir() -> Option<PathBuf> {
    Some(config_base_dir()?.join("autostart"))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn system_autostart_dirs(user_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut base_dirs: Vec<PathBuf> = std::env::var_os("XDG_CONFIG_DIRS")
        .map(|val| {
            std::env::split_paths(&val)
                .filter(|p| !p.as_os_str().is_empty() && p.is_absolute())
                .collect()
        })
        .unwrap_or_default();
    if base_dirs.is_empty() {
        base_dirs.push(PathBuf::from("/etc/xdg"));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for base in base_dirs {
        let autostart = base.join("autostart");
        if user_dir.is_some_and(|u| same_dir(&autostart, u)) {
            continue;
        }
        if !out.iter().any(|existing| same_dir(existing, &autostart)) {
            out.push(autostart);
        }
    }
    out
}

#[derive(Clone, Default)]
struct DesktopAutostartEntry {
    entry_type: Option<String>,
    exec: Option<String>,
    hidden: Option<bool>,
    gnome_enabled: Option<bool>,
    only_show_in: Option<Vec<String>>,
    not_show_in: Option<Vec<String>>,
}

impl DesktopAutostartEntry {
    fn merge_override(&self, user: &Self) -> Self {
        if user.exec.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            return user.clone();
        }
        Self {
            entry_type: user.entry_type.clone().or_else(|| self.entry_type.clone()),
            exec: self.exec.clone(),
            hidden: user.hidden,
            gnome_enabled: user.gnome_enabled,
            only_show_in: user
                .only_show_in
                .clone()
                .or_else(|| self.only_show_in.clone()),
            not_show_in: user
                .not_show_in
                .clone()
                .or_else(|| self.not_show_in.clone()),
        }
    }
}

fn is_mask_symlink(path: &Path) -> bool {
    fs::read_link(path).is_ok_and(|target| target == Path::new("/dev/null"))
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

fn parse_desktop_entry(content: &str) -> DesktopAutostartEntry {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut entry = DesktopAutostartEntry::default();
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
            "Exec" => entry.exec = Some(val.to_owned()),
            "Hidden" => entry.hidden = parse_desktop_bool(val),
            "X-GNOME-Autostart-enabled" => entry.gnome_enabled = parse_desktop_bool(val),
            "OnlyShowIn" => entry.only_show_in = Some(parse_desktop_list(val)),
            "NotShowIn" => entry.not_show_in = Some(parse_desktop_list(val)),
            _ => {}
        }
    }

    entry
}

fn hidden_mask_entry() -> DesktopAutostartEntry {
    DesktopAutostartEntry {
        hidden: Some(true),
        ..Default::default()
    }
}

fn read_desktop_entry(path: &Path) -> Option<DesktopAutostartEntry> {
    if let Err(err) = fs::symlink_metadata(path) {
        if err.kind() == io::ErrorKind::NotFound {
            return None;
        }
        return Some(hidden_mask_entry());
    }
    if is_mask_symlink(path) {
        return Some(hidden_mask_entry());
    }
    let Ok(meta) = fs::metadata(path) else {
        // Block fallthrough to system entries on dangling symlinks or inaccessible paths.
        return Some(hidden_mask_entry());
    };
    if !meta.is_file() {
        // Never open FIFOs, devices, or directories on the UI thread.
        return Some(hidden_mask_entry());
    }
    let Ok(file) = File::open(path) else {
        return Some(hidden_mask_entry());
    };
    let mut bytes = Vec::new();
    if file
        .take(MAX_DESKTOP_ENTRY_BYTES)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Some(hidden_mask_entry());
    }
    let content = String::from_utf8_lossy(&bytes);
    Some(parse_desktop_entry(&content))
}

pub fn is_autostart_enabled() -> bool {
    let user_dir = user_autostart_dir();
    let system_dirs = system_autostart_dirs(user_dir.as_deref());
    let current_desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    is_autostart_enabled_in(user_dir.as_deref(), &system_dirs, &current_desktop)
}

fn is_autostart_enabled_in(
    user_dir: Option<&Path>,
    system_dirs: &[PathBuf],
    current_desktop: &str,
) -> bool {
    let system_entry = system_dirs
        .iter()
        .find_map(|dir| read_desktop_entry(&dir.join(AUTOSTART_FILENAME)));
    let user_entry = user_dir.and_then(|dir| read_desktop_entry(&dir.join(AUTOSTART_FILENAME)));

    let merged = match (system_entry, user_entry) {
        (None, None) => return false,
        (Some(sys), None) => sys,
        (None, Some(user)) => user,
        (Some(sys), Some(user)) => sys.merge_override(&user),
    };

    let valid_type = merged
        .entry_type
        .as_deref()
        .map(str::trim)
        .is_none_or(|t| t.is_empty() || t == "Application");
    let has_exec = merged.exec.as_deref().is_some_and(|e| !e.trim().is_empty());
    let matches_desktop = matches_current_desktop(
        merged.only_show_in.as_deref(),
        merged.not_show_in.as_deref(),
        current_desktop,
    );

    valid_type
        && merged.hidden != Some(true)
        && merged.gnome_enabled != Some(false)
        && has_exec
        && matches_desktop
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
}

fn resolve_autostart_executable_from(
    current_exe: &Path,
    appimage: Option<&OsStr>,
    appdir: Option<&OsStr>,
) -> io::Result<PathBuf> {
    if let Some(appdir) = appdir.filter(|v| !v.is_empty())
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
                return Ok(appimage_path.to_path_buf());
            }
        }
    }

    if let Some(raw) = current_exe.to_str()
        && let Some(stripped) = raw.strip_suffix(" (deleted)")
    {
        let candidate = PathBuf::from(stripped);
        if is_executable_file(&candidate) {
            return Ok(candidate);
        }
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Current executable no longer exists",
        ));
    }

    Ok(current_exe.to_path_buf())
}

fn resolve_autostart_executable() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    resolve_autostart_executable_from(
        &exe,
        std::env::var_os("APPIMAGE").as_deref(),
        std::env::var_os("APPDIR").as_deref(),
    )
}

fn format_desktop_exec(exe: &Path) -> io::Result<String> {
    let raw = exe
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Non-UTF-8 executable path"))?;
    if raw.is_empty() || raw.chars().any(char::is_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid executable path for desktop entry",
        ));
    }
    let pct_escaped = raw.replace('%', "%%");
    const QUOTE_CHARS: &[char] = &[
        ' ', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(', ')', '`', '=',
    ];
    let needs_quote = pct_escaped.chars().any(|c| QUOTE_CHARS.contains(&c));
    if !needs_quote {
        return Ok(format!("{pct_escaped} --hidden"));
    }

    let mut out = String::with_capacity(pct_escaped.len() + 16);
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
    out.push_str("\" --hidden");
    Ok(out)
}

fn render_autostart_entry(exe: &Path) -> io::Result<String> {
    let exec = format_desktop_exec(exe)?;
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.5\n\
         Name=Argus\n\
         GenericName=Task Manager\n\
         GenericName[zh_CN]=任务管理器\n\
         Comment=Modern native system and process monitor\n\
         Comment[zh_CN]=现代原生系统监控与任务管理器\n\
         Exec={exec}\n\
         Icon=dev.argus.taskmanager\n\
         Terminal=false\n\
         Categories=System;Monitor;\n\
         StartupWMClass=dev.argus.taskmanager\n\
         StartupNotify=false\n\
         X-GNOME-Autostart-enabled=true\n\
         Hidden=false\n"
    ))
}

pub fn set_autostart_enabled(enabled: bool) -> io::Result<()> {
    let user_dir = user_autostart_dir()
        .ok_or_else(|| io::Error::other("No user autostart configuration directory"))?;
    let system_dirs = system_autostart_dirs(Some(&user_dir));
    let exe = if enabled {
        resolve_autostart_executable()?
    } else {
        PathBuf::new()
    };
    set_autostart_enabled_in(enabled, &user_dir, &system_dirs, &exe)
}

fn set_autostart_enabled_in(
    enabled: bool,
    user_dir: &Path,
    system_dirs: &[PathBuf],
    exe: &Path,
) -> io::Result<()> {
    let user_file = user_dir.join(AUTOSTART_FILENAME);
    if enabled {
        let rendered = render_autostart_entry(exe)?;
        atomic_write_file(&user_file, "autostart", 0o644, rendered.as_bytes())
    } else if system_dirs
        .iter()
        .any(|dir| fs::symlink_metadata(dir.join(AUTOSTART_FILENAME)).is_ok())
    {
        let override_entry =
            "[Desktop Entry]\nType=Application\nHidden=true\nX-GNOME-Autostart-enabled=false\n";
        atomic_write_file(&user_file, "autostart", 0o644, override_entry.as_bytes())
    } else {
        match fs::remove_file(&user_file) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::ProcessPriority;
    use crate::updater::{DownloadRoute, MirrorProxy, UpdateChannel};
    use std::os::unix::fs::{PermissionsExt, symlink};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "argus-settings-test-{name}-{}-{seq}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_executable(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn app_settings_round_trip_and_fallback() {
        let tmp = TempDir::new("settings");
        let path = tmp.path().join("argus-linux/settings.json");

        // Missing file falls back to default.
        let defaults = AppSettings::default();
        assert_eq!(defaults.default_page, DefaultPage::Processes);
        assert!(defaults.kernel_sensors_enabled);
        assert_eq!(defaults.saved_xfce_shortcut, None);
        assert_eq!(AppSettings::load_from(&path), defaults);

        // Round-trip all DefaultPage variants.
        for page in DefaultPage::ALL {
            let cfg = AppSettings {
                default_page: page,
                ..AppSettings::default()
            };
            cfg.save_to(&path).unwrap();
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
            assert_eq!(AppSettings::load_from(&path), cfg);
        }

        // Older settings.json without kernel_sensors_enabled keeps it enabled by default.
        fs::write(&path, br#"{"default_page":"performance"}"#).unwrap();
        let legacy = AppSettings::load_from(&path);
        assert_eq!(legacy.default_page, DefaultPage::Performance);
        assert!(legacy.kernel_sensors_enabled);
        assert!(!legacy.onboarding_completed);
        assert_eq!(legacy.saved_xfce_shortcut, None);

        // Round-trip with kernel_sensors_enabled: false, onboarding_completed: true, and saved_xfce_shortcut set.
        let custom = AppSettings {
            default_page: DefaultPage::Components,
            kernel_sensors_enabled: false,
            saved_xfce_shortcut: Some("xfce4-taskmanager".into()),
            onboarding_completed: true,
            ..AppSettings::default()
        };
        custom.save_to(&path).unwrap();
        assert_eq!(AppSettings::load_from(&path), custom);

        // Runtime atomic toggle updates cleanly.
        sync_kernel_sensors_enabled(false);
        assert!(!kernel_sensors_enabled());
        sync_kernel_sensors_enabled(true);
        assert!(kernel_sensors_enabled());

        // Corrupt JSON falls back cleanly.
        fs::write(&path, b"{not valid json").unwrap();
        assert_eq!(AppSettings::load_from(&path), AppSettings::default());

        // Forward-compatible unknown string and invalid JSON type fall back to Processes.
        fs::write(&path, br#"{"default_page":"about"}"#).unwrap();
        assert_eq!(
            AppSettings::load_from(&path).default_page,
            DefaultPage::Processes
        );
        fs::write(&path, br#"{"default_page":42}"#).unwrap();
        assert_eq!(
            AppSettings::load_from(&path).default_page,
            DefaultPage::Processes
        );

        // Extra unknown fields preserve valid default_page.
        fs::write(
            &path,
            br#"{"default_page":"history","future_flag":true,"nested":{"x":1}}"#,
        )
        .unwrap();
        assert_eq!(
            AppSettings::load_from(&path).default_page,
            DefaultPage::History
        );

        // "network" alias maps to Connections.
        fs::write(&path, br#"{"default_page":"network"}"#).unwrap();
        assert_eq!(
            AppSettings::load_from(&path).default_page,
            DefaultPage::Connections
        );
    }

    #[test]
    fn format_desktop_exec_handles_quoting_escaping_and_rejects_control_chars() {
        assert_eq!(
            format_desktop_exec(Path::new("/usr/bin/argus-linux")).unwrap(),
            "/usr/bin/argus-linux --hidden"
        );
        assert_eq!(
            format_desktop_exec(Path::new("/opt/My App/argus-linux")).unwrap(),
            "\"/opt/My App/argus-linux\" --hidden"
        );
        assert_eq!(
            format_desktop_exec(Path::new("/tmp/100%/argus")).unwrap(),
            "/tmp/100%%/argus --hidden"
        );
        assert_eq!(
            format_desktop_exec(Path::new(r#"/tmp/a$b"c`d\e%f/argus"#)).unwrap(),
            r#""/tmp/a\\$b\\"c\\`d\\\\e%%f/argus" --hidden"#
        );
        assert!(format_desktop_exec(Path::new("")).is_err());
        assert!(format_desktop_exec(Path::new("/tmp/bad\npath")).is_err());
        assert!(format_desktop_exec(Path::new("/tmp/bad\rpath")).is_err());
        assert!(format_desktop_exec(Path::new("/tmp/bad\tpath")).is_err());
        assert!(format_desktop_exec(Path::new("/tmp/bad\x1bpath")).is_err());
        assert!(format_desktop_exec(Path::new("/tmp/bad\x7fpath")).is_err());
    }

    #[test]
    fn resolve_autostart_executable_checks_appdir_and_deleted_paths() {
        let tmp = TempDir::new("resolve-exe");
        let appdir = tmp.path().join("mount");
        let inner_exe = appdir.join("usr/bin/argus-linux");
        let outer_exe = tmp.path().join("sys/usr/bin/argus-linux");
        let appimage = tmp.path().join("Argus.AppImage");
        write_executable(&inner_exe);
        write_executable(&outer_exe);
        write_executable(&appimage);

        // APPIMAGE is used when current_exe resides inside APPDIR.
        assert_eq!(
            resolve_autostart_executable_from(
                &inner_exe,
                Some(appimage.as_os_str()),
                Some(appdir.as_os_str()),
            )
            .unwrap(),
            appimage
        );

        // Inherited APPIMAGE from a parent process is ignored for system-installed binaries.
        assert_eq!(
            resolve_autostart_executable_from(
                &outer_exe,
                Some(appimage.as_os_str()),
                Some(appdir.as_os_str()),
            )
            .unwrap(),
            outer_exe
        );

        // Non-executable APPIMAGE is rejected.
        fs::set_permissions(&appimage, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            resolve_autostart_executable_from(
                &inner_exe,
                Some(appimage.as_os_str()),
                Some(appdir.as_os_str()),
            )
            .unwrap(),
            inner_exe
        );

        // "(deleted)" suffix recovers valid replacement executable.
        let deleted_ok = PathBuf::from(format!("{} (deleted)", outer_exe.display()));
        assert_eq!(
            resolve_autostart_executable_from(&deleted_ok, None, None).unwrap(),
            outer_exe
        );

        // "(deleted)" suffix fails when the stripped path is missing.
        let missing = tmp.path().join("missing-argus (deleted)");
        let err = resolve_autostart_executable_from(&missing, None, None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn autostart_enable_disable_without_system_file() {
        let tmp = TempDir::new("autostart-user");
        let user_dir = tmp.path().join("user");
        let sys_dirs: Vec<PathBuf> = vec![tmp.path().join("sys")];
        let exe = Path::new("/usr/bin/argus-linux");

        assert!(!is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        set_autostart_enabled_in(true, &user_dir, &sys_dirs, exe).unwrap();
        let user_file = user_dir.join(AUTOSTART_FILENAME);
        assert!(user_file.exists());
        let mode = fs::metadata(&user_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o644);
        assert!(is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        set_autostart_enabled_in(false, &user_dir, &sys_dirs, exe).unwrap();
        assert!(!user_file.exists());
        assert!(!is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));
    }

    #[test]
    fn autostart_system_override_and_dev_null_mask() {
        let tmp = TempDir::new("autostart-sys");
        let user_dir = tmp.path().join("user");
        let sys_dir = tmp.path().join("sys");
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(&sys_dir).unwrap();
        let sys_dirs = vec![sys_dir.clone()];
        let exe = Path::new("/usr/bin/argus-linux");

        let sys_file = sys_dir.join(AUTOSTART_FILENAME);
        fs::write(
            &sys_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus-linux --hidden\n",
        )
        .unwrap();
        assert!(is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        // Disabling when system entry exists writes user override instead of removing.
        set_autostart_enabled_in(false, &user_dir, &sys_dirs, exe).unwrap();
        let user_file = user_dir.join(AUTOSTART_FILENAME);
        assert!(user_file.exists());
        assert!(!is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        // Dangling symlink in user dir blocks fallthrough to enabled system entry.
        fs::remove_file(&user_file).unwrap();
        symlink(tmp.path().join("does-not-exist"), &user_file).unwrap();
        assert!(!is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        // Re-enabling over /dev/null mask symlink replaces symlink safely.
        fs::remove_file(&user_file).unwrap();
        symlink("/dev/null", &user_file).unwrap();
        assert!(!is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        set_autostart_enabled_in(true, &user_dir, &sys_dirs, exe).unwrap();
        assert!(
            !fs::symlink_metadata(&user_file)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));

        // Full user entry (with Exec and omitted Hidden/X-GNOME-Autostart-enabled) overrides
        // a disabled system entry per XDG Autostart Spec.
        fs::write(
            &sys_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus-linux\nHidden=true\nX-GNOME-Autostart-enabled=false\n",
        )
        .unwrap();
        fs::write(
            &user_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus-linux --hidden\n",
        )
        .unwrap();
        assert!(is_autostart_enabled_in(Some(&user_dir), &sys_dirs, ""));
    }

    #[test]
    fn autostart_parsing_flags_sections_bom_crlf_and_desktop_filters() {
        let tmp = TempDir::new("autostart-parse");
        let user_dir = tmp.path().join("user");
        fs::create_dir_all(&user_dir).unwrap();
        let user_file = user_dir.join(AUTOSTART_FILENAME);

        // Disabled via Hidden=true.
        fs::write(
            &user_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus\nHidden=true\n",
        )
        .unwrap();
        assert!(!is_autostart_enabled_in(Some(&user_dir), &[], ""));

        // Disabled via X-GNOME-Autostart-enabled=false.
        fs::write(
            &user_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus\nX-GNOME-Autostart-enabled=false\n",
        )
        .unwrap();
        assert!(!is_autostart_enabled_in(Some(&user_dir), &[], ""));

        // Keys in [Desktop Action ...] are ignored; UTF-8 BOM and CRLF are tolerated.
        let bom_crlf = "\u{feff}# comment\r\n\
                        [Desktop Entry]\r\n\
                        Type=Application\r\n\
                        Exec=/usr/bin/argus --hidden\r\n\
                        \r\n\
                        [Desktop Action Extra]\r\n\
                        Hidden=true\r\n\
                        X-GNOME-Autostart-enabled=false\r\n";
        fs::write(&user_file, bom_crlf.as_bytes()).unwrap();
        assert!(is_autostart_enabled_in(Some(&user_dir), &[], ""));

        // OnlyShowIn / NotShowIn matching against XDG_CURRENT_DESKTOP.
        fs::write(
            &user_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus\nOnlyShowIn=GNOME;XFCE;\n",
        )
        .unwrap();
        assert!(is_autostart_enabled_in(Some(&user_dir), &[], "GNOME"));
        assert!(is_autostart_enabled_in(
            Some(&user_dir),
            &[],
            "ubuntu:GNOME"
        ));
        assert!(!is_autostart_enabled_in(Some(&user_dir), &[], "KDE"));

        fs::write(
            &user_file,
            "[Desktop Entry]\nType=Application\nExec=/usr/bin/argus\nNotShowIn=KDE;\n",
        )
        .unwrap();
        assert!(is_autostart_enabled_in(Some(&user_dir), &[], "GNOME"));
        assert!(!is_autostart_enabled_in(Some(&user_dir), &[], "KDE"));
    }

    #[test]
    fn extended_settings_round_trip_and_language_metadata() {
        let tmp = TempDir::new("extended-settings");
        let path = tmp.path().join("settings.json");

        assert_eq!(Language::ALL.len(), 14);
        assert_eq!(Language::ALL[0], Language::System);
        assert_eq!(Language::System.native_label(), None);
        assert_eq!(Language::ZhCn.native_label(), Some("简体中文"));
        assert_eq!(Language::PtBr.native_label(), Some("Português (Brasil)"));
        assert_eq!(Language::Uk.native_label(), Some("Українська"));

        let expected_codes = [
            "system", "zh-CN", "zh-TW", "en", "es", "de", "ja", "ko", "fr", "ru", "tr", "pt-BR",
            "he", "uk",
        ];
        for (lang, expected_code) in Language::ALL.into_iter().zip(expected_codes) {
            assert_eq!(lang.code(), expected_code);
            if lang != Language::System {
                assert!(lang.native_label().is_some());
            }
            let cfg = AppSettings {
                language: lang,
                ..AppSettings::default()
            };
            cfg.save_to(&path).unwrap();
            assert_eq!(AppSettings::load_from(&path), cfg);
        }

        let mut rules = ProcessHideRules::default();
        rules.add_always_show("systemd");
        rules.add_always_hide("chrome");

        let custom = AppSettings {
            default_page: DefaultPage::History,
            kernel_sensors_enabled: false,
            saved_xfce_shortcut: Some("xfce4-taskmanager".into()),
            global_hotkey_enabled: true,
            global_hotkey: Some("Ctrl+Shift+M".into()),
            saved_xfce_toggle_shortcut: Some("/commands/custom/<Primary><Shift>m".into()),
            language: Language::Ja,
            theme: ThemeMode::Dark,
            nav_position: NavPosition::Side,
            ui_scale: 125,
            font_size: 16,
            ui_font: Some("Noto Sans".into()),
            mono_font: Some("JetBrains Mono".into()),
            process_overview_strip: OverviewStripMode::AlwaysShow,
            hide_rules: rules,
            group_by_user: GroupByUserMode::Always,
            pause_sort_on_hover: false,
            confirm_end_process: false,
            resource_leak_alert: false,
            name_badges: NameBadgesSettings {
                elevated: true,
                suspended: false,
                sandbox: true,
                service: false,
            },
            ..AppSettings::default()
        };
        custom.save_to(&path).unwrap();
        assert_eq!(AppSettings::load_from(&path), custom);
    }

    #[test]
    fn extended_settings_clamping_normalization_and_fallbacks() {
        let tmp = TempDir::new("extended-fallback");
        let path = tmp.path().join("settings.json");

        // Legacy JSON preserves all new defaults.
        fs::write(&path, br#"{"default_page":"services"}"#).unwrap();
        let legacy = AppSettings::load_from(&path);
        assert_eq!(legacy.default_page, DefaultPage::Services);
        assert_eq!(legacy.language, Language::System);
        assert_eq!(legacy.theme, ThemeMode::System);
        assert_eq!(legacy.nav_position, NavPosition::Top);
        assert_eq!(legacy.ui_scale, AppSettings::UI_SCALE_DEFAULT);
        assert_eq!(legacy.font_size, AppSettings::FONT_SIZE_DEFAULT);
        assert_eq!(legacy.ui_font, None);
        assert_eq!(legacy.mono_font, None);
        assert_eq!(legacy.process_overview_strip, OverviewStripMode::Auto);
        assert_eq!(legacy.hide_rules, ProcessHideRules::default());
        assert_eq!(legacy.group_by_user, GroupByUserMode::Auto);
        assert!(legacy.pause_sort_on_hover);
        assert!(legacy.confirm_end_process);
        assert!(legacy.resource_leak_alert);
        assert_eq!(legacy.name_badges, NameBadgesSettings::default());

        // Clamping below min and above max.
        fs::write(
            &path,
            br#"{"ui_scale":10,"font_size":99,"ui_font":"   ","mono_font":"  Fira Code  "}"#,
        )
        .unwrap();
        let clamped_low_high = AppSettings::load_from(&path);
        assert_eq!(clamped_low_high.ui_scale, AppSettings::UI_SCALE_MIN);
        assert_eq!(clamped_low_high.font_size, AppSettings::FONT_SIZE_MAX);
        assert_eq!(clamped_low_high.ui_font, None);
        assert_eq!(clamped_low_high.mono_font.as_deref(), Some("Fira Code"));

        fs::write(
            &path,
            br#"{"ui_scale":500,"font_size":-3,"ui_font":"bad\nfont"}"#,
        )
        .unwrap();
        let clamped_high_neg = AppSettings::load_from(&path);
        assert_eq!(clamped_high_neg.ui_scale, AppSettings::UI_SCALE_MAX);
        assert_eq!(clamped_high_neg.font_size, AppSettings::FONT_SIZE_MIN);
        assert_eq!(clamped_high_neg.ui_font, None);

        // Unknown enum strings & invalid types fall back cleanly.
        fs::write(
            &path,
            br#"{
                "language": "klingon",
                "theme": "solarized",
                "nav_position": 123,
                "process_overview_strip": "compact",
                "group_by_user": true,
                "ui_scale": "huge",
                "font_size": null
            }"#,
        )
        .unwrap();
        let fallback = AppSettings::load_from(&path);
        assert_eq!(fallback.language, Language::System);
        assert_eq!(fallback.theme, ThemeMode::System);
        assert_eq!(fallback.nav_position, NavPosition::Top);
        assert_eq!(fallback.process_overview_strip, OverviewStripMode::Auto);
        assert_eq!(fallback.group_by_user, GroupByUserMode::Auto);
        assert_eq!(fallback.ui_scale, AppSettings::UI_SCALE_DEFAULT);
        assert_eq!(fallback.font_size, AppSettings::FONT_SIZE_DEFAULT);
    }

    #[test]
    fn process_hide_rules_precedence_and_matching() {
        assert_eq!(ProcessHideRules::normalize_pattern("   "), None);
        assert_eq!(ProcessHideRules::normalize_pattern("bad\npat"), None);
        assert_eq!(
            ProcessHideRules::normalize_pattern("  Firefox  ").as_deref(),
            Some("Firefox")
        );

        let mut rules = ProcessHideRules::default();
        assert!(rules.add_always_hide("  python3 "));
        // Case-insensitive duplicate is rejected.
        assert!(!rules.add_always_hide("PYTHON3"));
        assert_eq!(rules.always_hide, vec!["python3"]);

        // Adding to always_show removes conflicting entry from always_hide.
        assert!(rules.add_always_show("Python3"));
        assert!(rules.always_hide.is_empty());
        assert_eq!(rules.always_show, vec!["Python3"]);

        // Adding back to always_hide removes from always_show.
        assert!(rules.add_always_hide("python3"));
        assert!(rules.always_show.is_empty());
        assert_eq!(rules.always_hide, vec!["python3"]);

        // always_show wins over always_hide and is_system.
        assert!(rules.add_always_show("systemd"));
        assert!(rules.add_always_hide("systemd")); // Wait: moves to always_hide
        assert!(rules.add_always_show("systemd")); // Moves back to always_show
        rules.always_hide.push("systemd".into()); // Simulate hand-edited conflict
        assert!(!rules.should_hide("systemd", "/usr/lib/systemd/systemd", true));

        // Exe basename matching with "(deleted)" suffix stripped.
        assert!(rules.should_hide("worker", "/usr/bin/Python3 (deleted)", false));
        // Full exe path matching when pattern contains '/'.
        assert!(rules.add_always_hide("/opt/custom/agent"));
        assert!(rules.should_hide("agent-bin", "/opt/custom/agent (deleted)", false));
        assert!(!rules.should_hide("agent-bin", "/usr/bin/agent", false));
        // Kernel thread name with '/' still matches name.
        assert!(rules.add_always_hide("kworker/0:1"));
        assert!(rules.should_hide("kworker/0:1", "", false));

        // Removal & clear.
        assert!(!rules.remove_always_show(99));
        assert!(rules.remove_always_show(0));
        assert!(!rules.remove_always_hide(99));
        assert!(rules.remove_always_hide(0));
        rules.clear();
        assert!(rules.always_show.is_empty());
        assert!(rules.always_hide.is_empty());
    }

    #[test]
    fn name_badges_enabled_count_and_partial_deserialize() {
        assert_eq!(NameBadgesSettings::TOTAL, 4);
        let all = NameBadgesSettings::default();
        assert_eq!(all.enabled_count(), 4);

        let partial: NameBadgesSettings =
            serde_json::from_str(r#"{"elevated":false,"service":false}"#).unwrap();
        assert!(!partial.elevated);
        assert!(partial.suspended);
        assert!(partial.sandbox);
        assert!(!partial.service);
        assert_eq!(partial.enabled_count(), 2);

        let none = NameBadgesSettings {
            elevated: false,
            suspended: false,
            sandbox: false,
            service: false,
        };
        assert_eq!(none.enabled_count(), 0);
    }

    #[test]
    fn global_hotkey_settings_round_trip_null_and_fallback() {
        let tmp = TempDir::new("global-hotkey-settings");
        let path = tmp.path().join("settings.json");

        let defaults = AppSettings::default();
        assert!(!defaults.global_hotkey_enabled);
        assert_eq!(defaults.global_hotkey.as_deref(), Some("Ctrl+Alt+Esc"));
        assert_eq!(defaults.saved_xfce_toggle_shortcut, None);
        assert_eq!(
            defaults.parsed_global_hotkey(),
            Some(crate::global_hotkey::GlobalHotkey::default_toggle())
        );

        // Round-trip custom hotkey & enabled state.
        let enabled_cfg = AppSettings {
            global_hotkey_enabled: true,
            global_hotkey: Some("Ctrl+Shift+F9".into()),
            saved_xfce_toggle_shortcut: Some("/commands/custom/<Primary><Shift>F9".into()),
            ..AppSettings::default()
        };
        enabled_cfg.save_to(&path).unwrap();
        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded, enabled_cfg);
        assert_eq!(
            loaded.parsed_global_hotkey(),
            crate::global_hotkey::GlobalHotkey::parse("Ctrl+Shift+F9")
        );

        // Explicit null or empty string clears the hotkey without falling back to default.
        fs::write(
            &path,
            br#"{"global_hotkey_enabled":false,"global_hotkey":null}"#,
        )
        .unwrap();
        let cleared_null = AppSettings::load_from(&path);
        assert_eq!(cleared_null.global_hotkey, None);
        assert_eq!(cleared_null.parsed_global_hotkey(), None);

        fs::write(&path, br#"{"global_hotkey":"   "}"#).unwrap();
        let cleared_empty = AppSettings::load_from(&path);
        assert_eq!(cleared_empty.global_hotkey, None);
        assert_eq!(cleared_empty.parsed_global_hotkey(), None);

        // Alias normalizes to canonical string, and invalid non-empty values heal to default.
        fs::write(&path, br#"{"global_hotkey":"control+meta+return"}"#).unwrap();
        let normalized = AppSettings::load_from(&path);
        assert_eq!(
            normalized.global_hotkey.as_deref(),
            Some("Ctrl+Super+Enter")
        );

        fs::write(&path, br#"{"global_hotkey":"not-a-valid-hotkey"}"#).unwrap();
        let healed = AppSettings::load_from(&path);
        assert_eq!(healed.global_hotkey.as_deref(), Some("Ctrl+Alt+Esc"));

        fs::write(&path, br#"{"global_hotkey":12345}"#).unwrap();
        let healed_type = AppSettings::load_from(&path);
        assert_eq!(healed_type.global_hotkey.as_deref(), Some("Ctrl+Alt+Esc"));
    }

    #[test]
    fn data_and_history_settings_round_trip_and_fallback() {
        let tmp = TempDir::new("data-history-settings");
        let path = tmp.path().join("settings.json");

        let custom = AppSettings {
            refresh_interval_ms: 500,
            minimized_refresh_seconds: 30,
            hide_release_memory_minutes: None,
            byte_unit: ByteUnitStyle::Binary,
            network_speed_unit: NetworkSpeedUnit::BitsPerSecond,
            history: HistorySettings {
                enabled: false,
                processor_details: false,
                sensors: false,
                memory_details: false,
                system_counts: false,
                per_disk: false,
                per_nic: false,
                per_gpu: false,
                battery_details: false,
                process_disk_io: false,
                process_gpu_and_counts: false,
                max_processes_per_frame: None,
                retention_days: None,
                retention_max_mb: Some(5120),
                rollup_after_days: None,
                storage_dir: Some("/var/tmp/argus-history".into()),
            },
            ..AppSettings::default()
        };
        custom.save_to(&path).unwrap();
        let loaded = AppSettings::load_from(&path);
        assert_eq!(loaded, custom);

        let defaults = AppSettings::default();
        assert_eq!(defaults.history.retention_days, Some(7));
        assert_eq!(defaults.history.retention_max_mb, Some(500));

        // Invalid values fall back safely per field while explicit nulls remain unlimited.
        fs::write(
            &path,
            br#"{
                "refresh_interval_ms": 9999,
                "minimized_refresh_seconds": 999,
                "hide_release_memory_minutes": 42,
                "byte_unit": "unknown",
                "network_speed_unit": "invalid",
                "history": {
                    "max_processes_per_frame": 999,
                    "retention_days": 123,
                    "retention_max_mb": 999999,
                    "rollup_after_days": 999,
                    "storage_dir": "relative/not-allowed"
                }
            }"#,
        )
        .unwrap();
        let healed = AppSettings::load_from(&path);
        assert_eq!(healed.refresh_interval_ms, 1000);
        assert_eq!(healed.minimized_refresh_seconds, 5);
        assert_eq!(healed.hide_release_memory_minutes, Some(10));
        assert_eq!(healed.byte_unit, ByteUnitStyle::Traditional);
        assert_eq!(healed.network_speed_unit, NetworkSpeedUnit::BytesPerSecond);
        assert_eq!(healed.history.max_processes_per_frame, Some(20));
        assert_eq!(healed.history.retention_days, Some(7));
        assert_eq!(healed.history.retention_max_mb, Some(500));
        assert_eq!(healed.history.rollup_after_days, Some(7));
        assert_eq!(healed.history.storage_dir, None);

        // Explicit null keeps space limit unlimited.
        fs::write(&path, br#"{"history":{"retention_max_mb":null}}"#).unwrap();
        assert_eq!(AppSettings::load_from(&path).history.retention_max_mb, None);
    }

    #[test]
    fn rules_and_update_settings_round_trip_and_fallback() {
        let tmp = TempDir::new("rules-update-settings");
        let path = tmp.path().join("settings.json");

        let custom = AppSettings {
            rules: vec![
                ProcessRule {
                    pattern: "firefox".into(),
                    priority: ProcessPriority::BelowNormal,
                    efficiency_mode: false,
                    enabled: true,
                },
                ProcessRule {
                    pattern: "ffmpeg".into(),
                    priority: ProcessPriority::Low,
                    efficiency_mode: true,
                    enabled: true,
                },
            ],
            update: UpdateSettings {
                auto_check: false,
                notify_new_version: false,
                show_release_notes: false,
                channel: UpdateChannel::Beta,
                download_route: DownloadRoute::ProxyFirst,
                mirror: MirrorProxy::GhFast,
                star_reminder: true,
                last_checked_at: Some(1_700_000_123),
                last_checked_source: Some("GitHub".into()),
                last_seen_version: Some("0.0.3".into()),
                last_star_prompt_date: Some("2026-12-27".into()),
            },
            ..AppSettings::default()
        };
        custom.save_to(&path).unwrap();
        assert_eq!(AppSettings::load_from(&path), custom);

        // Deduplicates case-insensitive rule patterns and skips invalid entries.
        fs::write(
            &path,
            br#"{
                "rules": [
                    {"pattern": "  Firefox ", "priority": "low", "efficiency_mode": true, "enabled": true},
                    {"pattern": "firefox", "priority": "high"},
                    {"pattern": "   "},
                    123
                ],
                "update": {
                    "channel": "unknown",
                    "download_route": "bad",
                    "mirror": "bad"
                }
            }"#,
        )
        .unwrap();
        let healed = AppSettings::load_from(&path);
        assert_eq!(healed.rules.len(), 1);
        assert_eq!(healed.rules[0].pattern, "Firefox");
        assert_eq!(healed.rules[0].priority, ProcessPriority::Low);
        assert!(healed.rules[0].efficiency_mode);
        assert_eq!(healed.update.channel, UpdateChannel::Stable);
        assert_eq!(healed.update.download_route, DownloadRoute::Auto);
        assert_eq!(healed.update.mirror, MirrorProxy::GhProxy);
    }
}
