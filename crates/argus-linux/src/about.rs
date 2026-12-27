//! About page metadata, embedded legal notices, project URLs, and privacy-safe diagnostics.

use crate::i18n::LocaleFile;
use crate::settings::{AppSettings, NavPosition, ThemeMode};
use crate::updater::{GITHUB_RELEASES_URL, GITHUB_REPO_URL, UpdateChannel};
use std::sync::OnceLock;

pub const REPO_URL: &str = GITHUB_REPO_URL;
pub const HOMEPAGE_URL: &str = "https://github.com/davinyue/argus-linux#readme";
pub const DOWNLOAD_URL: &str = "https://github.com/davinyue/argus-linux/releases/latest";
pub const GUIDE_URL: &str =
    "https://github.com/davinyue/argus-linux/blob/main/docs/development/build.md";
pub const PRIVACY_URL: &str = "https://github.com/davinyue/argus-linux/blob/main/PRIVACY.md";
pub const ISSUES_URL: &str = "https://github.com/davinyue/argus-linux/issues";
pub const DISCUSSIONS_URL: &str = "https://github.com/davinyue/argus-linux/discussions";
pub const RELEASES_URL: &str = GITHUB_RELEASES_URL;

pub const LICENSE_TEXT: &str = include_str!("../../../LICENSE");
pub const THIRD_PARTY_NOTICES_TEXT: &str = include_str!("../../../THIRD-PARTY-NOTICES.txt");

static LICENSE_LINES: OnceLock<Vec<&'static str>> = OnceLock::new();
static THIRD_PARTY_LINES: OnceLock<Vec<&'static str>> = OnceLock::new();

/// Looks up a flat key in `locales/<lang>/about.json` with automatic fallback.
pub fn tr(key: &str) -> &'static str {
    crate::i18n::get_str(LocaleFile::About, key)
}

/// Returns zero-copy static line slices for the embedded AGPL-3.0 license text.
pub fn license_lines() -> &'static [&'static str] {
    LICENSE_LINES
        .get_or_init(|| LICENSE_TEXT.lines().collect())
        .as_slice()
}

/// Returns zero-copy static line slices for the embedded third-party notices text.
pub fn third_party_notice_lines() -> &'static [&'static str] {
    THIRD_PARTY_LINES
        .get_or_init(|| THIRD_PARTY_NOTICES_TEXT.lines().collect())
        .as_slice()
}

/// Privacy-safe system environment metadata read from standard Linux files and XDG variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemEnvInfo {
    pub os_pretty: String,
    pub kernel_release: String,
    pub desktop_env: String,
    pub session_type: String,
}

impl SystemEnvInfo {
    pub fn collect() -> Self {
        let os_pretty = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|raw| parse_os_release(&raw))
            .unwrap_or_else(|| "Linux".into());
        let kernel_release = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let desktop_env = std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .or_else(|| std::env::var("DESKTOP_SESSION").ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let session_type = std::env::var("XDG_SESSION_TYPE")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        Self {
            os_pretty,
            kernel_release,
            desktop_env,
            session_type,
        }
    }
}

/// Parses `PRETTY_NAME` (or `NAME` + `VERSION_ID` fallback) from `/etc/os-release` text.
pub fn parse_os_release(raw: &str) -> Option<String> {
    let mut pretty = None;
    let mut name = None;
    let mut version_id = None;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let cleaned = val.trim().trim_matches('"').trim_matches('\'').trim();
        if cleaned.is_empty() {
            continue;
        }
        match key.trim() {
            "PRETTY_NAME" => pretty = Some(cleaned.to_owned()),
            "NAME" => name = Some(cleaned.to_owned()),
            "VERSION_ID" => version_id = Some(cleaned.to_owned()),
            _ => {}
        }
    }
    pretty.or_else(|| match (name, version_id) {
        (Some(n), Some(v)) => Some(format!("{n} {v}")),
        (Some(n), None) => Some(n),
        _ => None,
    })
}

/// Input bundle for generating a privacy-safe diagnostic summary suitable for bug reports.
#[derive(Clone, Debug)]
pub struct DiagnosticsInput {
    pub app_version: String,
    pub arch: String,
    pub is_root: bool,
    pub privileged_service_state: String,
    pub env: SystemEnvInfo,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub cpu_logical: usize,
    pub memory_total_kib: u64,
    pub gpu_names: Vec<String>,
    pub tray_enabled: bool,
    pub tray_active: bool,
    pub keep_running: bool,
    pub desktop_monitor_enabled: bool,
    pub taskbar_monitor_enabled: bool,
    pub settings: AppSettings,
}

/// Builds a concise, privacy-safe diagnostics text block for clipboard copy.
/// Intentionally excludes username, home directory, hostname, IP/MAC addresses,
/// hardware serial numbers, and process command lines.
pub fn build_diagnostics_report(input: &DiagnosticsInput) -> String {
    let channel = match input.settings.update.channel {
        UpdateChannel::Stable => "stable",
        UpdateChannel::Beta => "beta",
    };
    let privilege = if input.is_root { "root" } else { "standard" };
    let theme = match input.settings.theme {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    };
    let nav = match input.settings.nav_position {
        NavPosition::Side => "side",
        NavPosition::Top => "top",
    };
    let mem_gib = (input.memory_total_kib as f64) / (1024.0 * 1024.0);
    let gpus = if input.gpu_names.is_empty() {
        "none".to_owned()
    } else {
        input.gpu_names.join(", ")
    };

    let mut lines = Vec::with_capacity(18);
    lines.push("Argus Linux Diagnostics".to_owned());
    lines.push("-----------------------".to_owned());
    lines.push(format!(
        "Version: {} ({}, {})",
        input.app_version, channel, input.arch
    ));
    lines.push(format!(
        "Privilege: {} (privileged service: {})",
        privilege, input.privileged_service_state
    ));
    lines.push(format!("OS: {}", input.env.os_pretty));
    lines.push(format!("Kernel: {}", input.env.kernel_release));
    lines.push(format!(
        "Desktop: {} (session: {})",
        input.env.desktop_env, input.env.session_type
    ));
    lines.push(format!(
        "CPU: {} ({} cores / {} logical)",
        input.cpu_model, input.cpu_cores, input.cpu_logical
    ));
    lines.push(format!("Memory: {:.1} GiB", mem_gib));
    lines.push(format!("GPU: {gpus}"));
    lines.push(format!(
        "Display: theme={theme}, nav={nav}, scale={}%, font={}px, lang={:?}",
        input.settings.ui_scale, input.settings.font_size, input.settings.language
    ));
    lines.push(format!(
        "Sampling: refresh={}ms, minimized={}s, kernel_sensors={}",
        input.settings.refresh_interval_ms,
        input.settings.minimized_refresh_seconds,
        input.settings.kernel_sensors_enabled
    ));
    lines.push(format!(
        "Components: tray={} (active={}), keep_running={}, taskbar={}, desktop={}",
        input.tray_enabled,
        input.tray_active,
        input.keep_running,
        input.taskbar_monitor_enabled,
        input.desktop_monitor_enabled
    ));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_urls_use_https() {
        for url in [
            REPO_URL,
            HOMEPAGE_URL,
            DOWNLOAD_URL,
            GUIDE_URL,
            PRIVACY_URL,
            ISSUES_URL,
            DISCUSSIONS_URL,
            RELEASES_URL,
        ] {
            assert!(url.starts_with("https://"), "expected https URL: {url}");
        }
    }

    #[test]
    fn embedded_legal_texts_are_non_empty() {
        assert!(license_lines().len() > 100);
        assert!(
            LICENSE_TEXT.contains("GNU AFFERO GENERAL PUBLIC LICENSE"),
            "LICENSE should contain AGPL header"
        );
        assert!(third_party_notice_lines().len() > 1000);
    }

    #[test]
    fn parse_os_release_prefers_pretty_name_with_fallback() {
        let sample = "NAME=\"Example Linux\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Example Linux 24.04 LTS\"\n";
        assert_eq!(
            parse_os_release(sample).as_deref(),
            Some("Example Linux 24.04 LTS")
        );

        let fallback = "NAME=\"Minimal Linux\"\nVERSION_ID=\"1.0\"\n";
        assert_eq!(
            parse_os_release(fallback).as_deref(),
            Some("Minimal Linux 1.0")
        );
    }

    #[test]
    fn diagnostics_report_formats_fields_without_private_paths() {
        let report = build_diagnostics_report(&DiagnosticsInput {
            app_version: "0.0.3".into(),
            arch: "x86_64".into(),
            is_root: false,
            privileged_service_state: "connected".into(),
            env: SystemEnvInfo {
                os_pretty: "Example Linux 13".into(),
                kernel_release: "6.12.0-generic".into(),
                desktop_env: "GNOME".into(),
                session_type: "wayland".into(),
            },
            cpu_model: "Example CPU 8-Core".into(),
            cpu_cores: 8,
            cpu_logical: 16,
            memory_total_kib: 32 * 1024 * 1024,
            gpu_names: vec!["Example GPU".into()],
            tray_enabled: true,
            tray_active: true,
            keep_running: true,
            desktop_monitor_enabled: false,
            taskbar_monitor_enabled: true,
            settings: AppSettings::default(),
        });
        assert!(report.contains("Version: 0.0.3 (stable, x86_64)"));
        assert!(report.contains("Privilege: standard (privileged service: connected)"));
        assert!(report.contains("OS: Example Linux 13"));
        assert!(report.contains("Desktop: GNOME (session: wayland)"));
        assert!(report.contains("Memory: 32.0 GiB"));
        assert!(report.contains("GPU: Example GPU"));
        assert!(!report.contains("/home/"));
    }
}
