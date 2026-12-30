//! Portable configuration export/import excluding history and machine-specific state.
use crate::components::Settings as ComponentSettings;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

pub const CONFIG_FORMAT_ID: &str = "argus-linux-config";
pub const CONFIG_SCHEMA_VERSION: u32 = 1;
const MAX_IMPORT_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfigExportBundle {
    pub format: String,
    pub schema_version: u32,
    pub exported_by_version: String,
    pub app_settings: AppSettings,
    #[serde(default)]
    pub components: Option<ComponentSettings>,
}

/// Strips machine-specific fields (permissions, XFCE backups, local history dir, runtime timestamps).
pub fn sanitize_app_settings_for_export(src: &AppSettings) -> AppSettings {
    let mut out = src.clone();
    out.kernel_sensors_enabled = true;
    out.saved_xfce_shortcut = None;
    out.saved_xfce_toggle_shortcut = None;
    out.history.storage_dir = None;
    out.update.last_checked_at = None;
    out.update.last_checked_source = None;
    out.update.last_seen_version = None;
    out.update.last_star_prompt_date = None;
    out.onboarding_completed = false;
    out
}

/// Strips machine-specific component state (window position, display name, hardware-specific devices).
pub fn sanitize_components_for_export(src: &ComponentSettings) -> ComponentSettings {
    let mut out = src.clone();
    out.initialized_devices = false;
    out.position = ComponentSettings::default().position;
    out.selected.retain(|m| m.device.is_empty());
    out.order.retain(|m| m.device.is_empty());
    out.taskbar.display.clear();
    out.taskbar.selected.retain(|m| m.device.is_empty());
    out.taskbar.order.retain(|m| m.device.is_empty());
    out.taskbar.labels.retain(|(m, _)| m.device.is_empty());
    out
}

pub fn build_export_bundle(app: &AppSettings, comp: &ComponentSettings) -> ConfigExportBundle {
    ConfigExportBundle {
        format: CONFIG_FORMAT_ID.to_owned(),
        schema_version: CONFIG_SCHEMA_VERSION,
        exported_by_version: env!("CARGO_PKG_VERSION").to_owned(),
        app_settings: sanitize_app_settings_for_export(app),
        components: Some(sanitize_components_for_export(comp)),
    }
}

/// Merges imported portable settings into the current machine's configuration while preserving
/// local machine-specific fields (permissions, shortcuts backups, storage dir, window position, display).
pub fn merge_imported_bundle(
    current_app: &AppSettings,
    current_comp: &ComponentSettings,
    bundle: ConfigExportBundle,
) -> Result<(AppSettings, ComponentSettings), String> {
    if bundle.format != CONFIG_FORMAT_ID {
        return Err("Unrecognized Argus configuration file format".into());
    }
    if bundle.schema_version == 0 || bundle.schema_version > CONFIG_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported configuration schema version: {}",
            bundle.schema_version
        ));
    }

    let mut next_app = bundle.app_settings;
    // Preserve machine-specific fields.
    next_app.kernel_sensors_enabled = current_app.kernel_sensors_enabled;
    next_app.saved_xfce_shortcut = current_app.saved_xfce_shortcut.clone();
    next_app.saved_xfce_toggle_shortcut = current_app.saved_xfce_toggle_shortcut.clone();
    next_app.history.storage_dir = current_app.history.storage_dir.clone();
    next_app.update.last_checked_at = current_app.update.last_checked_at;
    next_app.update.last_checked_source = current_app.update.last_checked_source.clone();
    next_app.update.last_seen_version = current_app.update.last_seen_version.clone();
    next_app.update.last_star_prompt_date = current_app.update.last_star_prompt_date.clone();
    next_app.onboarding_completed = current_app.onboarding_completed;

    let next_comp = if let Some(imported) = bundle.components {
        let mut merged = sanitize_components_for_export(&imported);
        merged.initialized_devices = current_comp.initialized_devices;
        merged.position = current_comp.position;
        merged.taskbar.display = current_comp.taskbar.display.clone();
        // Preserve local hardware-specific device selections, ordering, and labels.
        for m in &current_comp.selected {
            if !m.device.is_empty() {
                merged.selected.insert(m.clone());
            }
        }
        for m in &current_comp.order {
            if !m.device.is_empty() && !merged.order.contains(m) {
                merged.order.push(m.clone());
            }
        }
        for m in &current_comp.taskbar.selected {
            if !m.device.is_empty() {
                merged.taskbar.selected.insert(m.clone());
            }
        }
        for m in &current_comp.taskbar.order {
            if !m.device.is_empty() && !merged.taskbar.order.contains(m) {
                merged.taskbar.order.push(m.clone());
            }
        }
        for (m, lbl) in &current_comp.taskbar.labels {
            if !m.device.is_empty() && !merged.taskbar.labels.iter().any(|(x, _)| x == m) {
                merged.taskbar.labels.push((m.clone(), lbl.clone()));
            }
        }
        merged.opacity = merged.opacity.clamp(30, 100);
        merged.taskbar.opacity = merged.taskbar.opacity.clamp(30, 100);
        merged.taskbar.font_size = merged.taskbar.font_size.clamp(10, 24);
        merged.taskbar.decimals = merged.taskbar.decimals.min(2);
        merged.taskbar.smoothing = merged.taskbar.smoothing.clamp(1, 10);
        merged.taskbar.offset = merged.taskbar.offset.clamp(-1200, 2400);
        if ![3, 5, 10, 30, 60].contains(&merged.background_seconds) {
            merged.background_seconds = 5;
        }
        merged.thresholds.sanitize();
        merged
    } else {
        current_comp.clone()
    };

    Ok((next_app, next_comp))
}

pub fn write_export_file(path: &Path, bundle: &ConfigExportBundle) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(bundle)
        .map_err(|e| format!("Failed to serialize configuration: {e}"))?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create parent directory: {e}"))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = dir.join(format!(".argus-export-{}-{nanos}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| format!("Failed to create export file: {e}"))?;
    let res = (|| {
        file.write_all(&data)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if let Err(err) = res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Failed to write export file: {err}"));
    }
    Ok(())
}

pub fn read_import_file(path: &Path) -> Result<ConfigExportBundle, String> {
    let meta = fs::metadata(path).map_err(|e| format!("Failed to read file metadata: {e}"))?;
    if !meta.is_file() {
        return Err("Selected path is not a regular file".into());
    }
    if meta.len() > MAX_IMPORT_BYTES {
        return Err("Configuration file is too large (exceeds 2 MB)".into());
    }
    let raw = fs::read(path).map_err(|e| format!("Failed to read configuration file: {e}"))?;
    let bundle: ConfigExportBundle =
        serde_json::from_slice(&raw).map_err(|e| format!("Invalid configuration JSON: {e}"))?;
    if bundle.format != CONFIG_FORMAT_ID {
        return Err("Unrecognized Argus configuration file format".into());
    }
    if bundle.schema_version == 0 || bundle.schema_version > CONFIG_SCHEMA_VERSION {
        return Err(format!(
            "Unsupported configuration schema version: {}",
            bundle.schema_version
        ));
    }
    Ok(bundle)
}

fn decode_file_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path_part = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path_part.starts_with('/') {
        return None;
    }
    let bytes = path_part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let val = u8::from_str_radix(hex, 16).ok()?;
            decoded.push(val);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(decoded));
    path.is_absolute().then_some(path)
}

fn pick_file_portal(
    save: bool,
    title: &str,
    default_name: &str,
) -> Result<Option<PathBuf>, String> {
    use zbus::export::futures_core::Stream;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
    use zbus::{MatchRule, MessageStream};

    let title_owned = title.to_owned();
    let default_name_owned = default_name.to_owned();

    zbus::block_on(async move {
        let conn = crate::taskmgr_shortcut::connect_session_bus().await?;
        let unique = conn
            .unique_name()
            .ok_or_else(|| "Missing D-Bus unique name".to_owned())?
            .as_str()
            .trim_start_matches(':')
            .replace('.', "_");
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let token = format!("argus_cfg_{}_{nonce}", std::process::id());
        let expected_path = format!("/org/freedesktop/portal/desktop/request/{unique}/{token}");

        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(expected_path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        let mut stream = MessageStream::for_match_rule(rule, &conn, Some(8))
            .await
            .map_err(|e| format!("Portal signal subscription failed: {e}"))?;

        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options.insert("modal", Value::from(true));
        if save && !default_name_owned.is_empty() {
            options.insert("current_name", Value::from(default_name_owned.as_str()));
        }

        let method = if save { "SaveFile" } else { "OpenFile" };
        let reply = conn
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.FileChooser"),
                method,
                &("", title_owned.as_str(), options),
            )
            .await
            .map_err(|e| format!("Portal FileChooser {method} failed: {e}"))?;

        let actual_path: OwnedObjectPath = reply
            .body()
            .deserialize()
            .map_err(|e| format!("Portal reply parse failed: {e}"))?;

        if actual_path.as_str() != expected_path {
            let fallback_rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.freedesktop.portal.Request")
                .map_err(|e| e.to_string())?
                .member("Response")
                .map_err(|e| e.to_string())?
                .path(actual_path.as_str())
                .map_err(|e| e.to_string())?
                .build();
            stream = MessageStream::for_match_rule(fallback_rule, &conn, Some(8))
                .await
                .map_err(|e| format!("Portal fallback signal subscription failed: {e}"))?;
        }

        let next_msg = std::future::poll_fn(|cx| {
            let pinned = std::pin::Pin::new(&mut stream);
            pinned.poll_next(cx)
        })
        .await;

        let msg = next_msg
            .ok_or_else(|| "Portal request stream closed unexpectedly".to_owned())?
            .map_err(|e| format!("Portal response error: {e}"))?;

        let (code, results): (u32, HashMap<String, OwnedValue>) = msg
            .body()
            .deserialize()
            .map_err(|e| format!("Portal response parse failed: {e}"))?;

        if code != 0 {
            return Ok(None);
        }
        let uris: Vec<String> = results
            .get("uris")
            .and_then(|v| v.clone().try_into().ok())
            .unwrap_or_default();
        Ok(uris.first().and_then(|u| decode_file_uri(u)))
    })
}

fn pick_file_cli(save: bool, title: &str, default_name: &str) -> Result<Option<PathBuf>, String> {
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg(format!("--title={title}"))
        .arg("--file-filter=JSON files (*.json) | *.json");
    if save {
        zenity.arg("--save").arg("--confirm-overwrite");
        if !default_name.is_empty() {
            zenity.arg(format!("--filename={default_name}"));
        }
    }
    if let Ok(output) = zenity.stdin(Stdio::null()).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let path = PathBuf::from(text);
            return Ok(path.is_absolute().then_some(path));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }

    let mut kdialog = Command::new("kdialog");
    if save {
        kdialog
            .arg("--getsavefilename")
            .arg(default_name)
            .arg("*.json|JSON files")
            .arg("--title")
            .arg(title);
    } else {
        kdialog
            .arg("--getopenfilename")
            .arg(".")
            .arg("*.json|JSON files")
            .arg("--title")
            .arg(title);
    }
    if let Ok(output) = kdialog.stdin(Stdio::null()).output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let path = PathBuf::from(text);
            return Ok(path.is_absolute().then_some(path));
        }
        if output.status.code() == Some(1) {
            return Ok(None);
        }
    }

    Err("No desktop file chooser is available (xdg-desktop-portal, zenity, or kdialog)".into())
}

pub fn pick_export_path(title: &str) -> Result<Option<PathBuf>, String> {
    const DEFAULT_NAME: &str = "argus-settings.json";
    match pick_file_portal(true, title, DEFAULT_NAME) {
        Ok(selected) => Ok(selected),
        Err(_) => pick_file_cli(true, title, DEFAULT_NAME),
    }
}

pub fn pick_import_path(title: &str) -> Result<Option<PathBuf>, String> {
    match pick_file_portal(false, title, "") {
        Ok(selected) => Ok(selected),
        Err(_) => pick_file_cli(false, title, ""),
    }
}

/// Strips the Linux `/proc/self/exe` `" (deleted)"` suffix when the running binary was replaced on disk.
pub fn normalize_relaunch_exe(exe: &Path) -> PathBuf {
    let raw = exe.to_string_lossy();
    if let Some(stripped) = raw.strip_suffix(" (deleted)") {
        PathBuf::from(stripped)
    } else {
        exe.to_path_buf()
    }
}

/// Spawns a detached relauncher that waits for the current PID to exit and release its
/// single-instance lock before exec'ing `target_exe`.
pub fn schedule_relaunch_exe(target_exe: &Path) -> Result<(), String> {
    if !target_exe.is_absolute() {
        return Err("Relaunch executable path must be absolute".into());
    }
    let meta = fs::metadata(target_exe)
        .map_err(|e| format!("Failed to locate relaunch executable: {e}"))?;
    if !meta.file_type().is_file() {
        return Err("Relaunch executable is not a regular file".into());
    }
    if (meta.permissions().mode() & 0o111) == 0 {
        return Err("Relaunch executable is not marked executable".into());
    }
    let exe_str = target_exe
        .to_str()
        .ok_or_else(|| "Relaunch executable path is not valid UTF-8".to_owned())?;
    let current_pid = std::process::id().to_string();
    Command::new("/bin/sh")
        .args([
            "-c",
            "trap '' HUP; pid=\"$1\"; exe=\"$2\"; i=0; while kill -0 \"$pid\" 2>/dev/null && [ \"$i\" -lt 150 ]; do sleep 0.1; i=$((i + 1)); done; trap - HUP; exec \"$exe\"",
            "_",
            &current_pid,
            exe_str,
        ])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to schedule Argus restart: {e}"))?;
    Ok(())
}

/// Spawns a detached relauncher that waits for the current process to exit and release the
/// single-instance lock, then re-execs the current Argus binary.
pub fn schedule_relaunch() -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable: {e}"))?;
    let target = normalize_relaunch_exe(&exe);
    schedule_relaunch_exe(&target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components;
    use crate::rules::{ProcessPriority, ProcessRule};
    use crate::settings::{Language, ThemeMode};

    #[test]
    fn export_and_import_strip_and_preserve_machine_specific_fields() {
        let mut src_app = AppSettings::default();
        src_app.language = Language::En;
        src_app.theme = ThemeMode::Dark;
        src_app.kernel_sensors_enabled = false;
        src_app.saved_xfce_shortcut = Some("old-xfce".into());
        src_app.history.storage_dir = Some("/mnt/external/history".into());
        src_app.rules.push(ProcessRule {
            pattern: "ffmpeg".into(),
            priority: ProcessPriority::Low,
            efficiency_mode: true,
            enabled: true,
        });
        src_app.update.last_checked_at = Some(1_700_000_000);
        src_app.onboarding_completed = true;

        let mut src_comp = ComponentSettings::default();
        src_comp.position = [400, 300];
        src_comp.opacity = 85;
        src_comp.taskbar.display = "DP-1".into();
        src_comp.selected.insert(components::Metric {
            kind: "gpu.usage".into(),
            device: "card0".into(),
        });

        let bundle = build_export_bundle(&src_app, &src_comp);
        assert_eq!(bundle.app_settings.saved_xfce_shortcut, None);
        assert_eq!(bundle.app_settings.history.storage_dir, None);
        assert_eq!(bundle.app_settings.update.last_checked_at, None);
        assert!(!bundle.app_settings.onboarding_completed);
        let exported_comp = bundle.components.as_ref().unwrap();
        assert_eq!(exported_comp.taskbar.display, "");
        assert!(exported_comp.selected.iter().all(|m| m.device.is_empty()));

        // Import onto a machine with its own local settings.
        let mut local_app = AppSettings::default();
        local_app.kernel_sensors_enabled = false;
        local_app.saved_xfce_shortcut = Some("local-xfce".into());
        local_app.history.storage_dir = Some("/var/tmp/local-hist".into());
        local_app.update.last_seen_version = Some("0.0.3".into());
        local_app.onboarding_completed = true;

        let mut local_comp = ComponentSettings::default();
        local_comp.position = [99, 88];
        local_comp.taskbar.display = "HDMI-A-1".into();
        let local_gpu = components::Metric {
            kind: "gpu.usage".into(),
            device: "card1".into(),
        };
        local_comp.selected.insert(local_gpu.clone());
        local_comp.taskbar.selected.insert(local_gpu.clone());

        let (merged_app, merged_comp) =
            merge_imported_bundle(&local_app, &local_comp, bundle).unwrap();
        // Portable preferences imported:
        assert_eq!(merged_app.language, Language::En);
        assert_eq!(merged_app.theme, ThemeMode::Dark);
        assert_eq!(merged_app.rules.len(), 1);
        assert_eq!(merged_app.rules[0].pattern, "ffmpeg");
        assert_eq!(merged_comp.opacity, 85);
        // Machine-specific values preserved:
        assert!(!merged_app.kernel_sensors_enabled);
        assert_eq!(
            merged_app.saved_xfce_shortcut.as_deref(),
            Some("local-xfce")
        );
        assert_eq!(
            merged_app.history.storage_dir.as_deref(),
            Some("/var/tmp/local-hist")
        );
        assert_eq!(
            merged_app.update.last_seen_version.as_deref(),
            Some("0.0.3")
        );
        assert!(merged_app.onboarding_completed);
        assert_eq!(merged_comp.position, [99, 88]);
        assert_eq!(merged_comp.taskbar.display, "HDMI-A-1");
        assert!(merged_comp.selected.contains(&local_gpu));
        assert!(merged_comp.taskbar.selected.contains(&local_gpu));
    }

    #[test]
    fn write_and_read_export_file_validates_format() {
        let dir = std::env::temp_dir().join(format!("argus-config-io-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("export.json");

        let bundle = build_export_bundle(&AppSettings::default(), &ComponentSettings::default());
        write_export_file(&path, &bundle).unwrap();
        let read_back = read_import_file(&path).unwrap();
        assert_eq!(read_back.format, bundle.format);
        assert_eq!(read_back.schema_version, bundle.schema_version);
        assert_eq!(read_back.app_settings, bundle.app_settings);
        assert!(read_back.components.is_some());

        let bad_path = dir.join("bad.json");
        fs::write(
            &bad_path,
            br#"{"format":"other","schema_version":1,"exported_by_version":"1","app_settings":{}}"#,
        )
        .unwrap();
        assert!(read_import_file(&bad_path).is_err());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalize_relaunch_exe_and_validation_reject_invalid_targets() {
        assert_eq!(
            normalize_relaunch_exe(Path::new("/usr/bin/argus-linux (deleted)")),
            PathBuf::from("/usr/bin/argus-linux")
        );
        assert_eq!(
            normalize_relaunch_exe(Path::new("/usr/bin/argus-linux")),
            PathBuf::from("/usr/bin/argus-linux")
        );
        assert!(schedule_relaunch_exe(Path::new("relative/argus-linux")).is_err());
        assert!(schedule_relaunch_exe(Path::new("/nonexistent/argus-linux-test-bin")).is_err());
        assert!(schedule_relaunch_exe(&std::env::temp_dir()).is_err());

        let non_exec =
            std::env::temp_dir().join(format!("argus-relaunch-non-exec-{}", std::process::id()));
        fs::write(&non_exec, b"not executable").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(schedule_relaunch_exe(&non_exec).is_err());
        let _ = fs::remove_file(&non_exec);
    }
}
