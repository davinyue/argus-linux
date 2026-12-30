use super::*;
use crate::config_io::{
    ConfigExportBundle, build_export_bundle, merge_imported_bundle, pick_export_path,
    pick_import_path, read_import_file, write_export_file,
};
use crate::rules::{ProcessPriority, ProcessRule, count_matching_processes};
use crate::updater::{
    AUTO_CHECK_INTERVAL_SECS, DownloadRoute, DownloadedRelease, GITHUB_REPO_URL,
    InstallUpdateOutcome, MirrorProxy, ReleaseInfo, ReleaseNotesDocument, UpdateChannel,
    UpdateCheckOutcome, check_for_updates, download_and_verify_release, fetch_version_release,
    format_check_time, install_downloaded_deb, now_unix_secs, open_external_url,
    parse_release_notes_markdown, send_desktop_notification, sha256_file_hex,
    supports_deb_auto_install, today_local_date,
};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(in super::super) struct ReleaseNotesModalState {
    pub(super) doc: ReleaseNotesDocument,
    pub(super) scroll: gpui::ScrollHandle,
    request_id: Option<u64>,
    fetch_failed: bool,
}

impl ReleaseNotesModalState {
    pub(in super::super) fn loading(request_id: u64) -> Self {
        Self::message("releaseNotesLoading", Some(request_id), false)
    }

    fn message(key: &str, request_id: Option<u64>, fetch_failed: bool) -> Self {
        let version = env!("CARGO_PKG_VERSION").to_owned();
        Self {
            doc: ReleaseNotesDocument {
                html_url: format!(
                    "{}/tag/linux-v{version}",
                    crate::updater::GITHUB_RELEASES_URL
                ),
                version,
                date: String::new(),
                summary: tr(key).to_owned(),
                features: Vec::new(),
                fixes: Vec::new(),
                commits: Vec::new(),
            },
            scroll: gpui::ScrollHandle::new(),
            request_id,
            fetch_failed,
        }
    }

    pub(in super::super) fn from_release(release: &ReleaseInfo) -> Self {
        let doc = if release.body.trim().is_empty() {
            ReleaseNotesDocument {
                version: release.version.clone(),
                date: release.published_date.clone(),
                summary: tr("releaseNotesEmptyRemote").to_owned(),
                features: Vec::new(),
                fixes: Vec::new(),
                commits: Vec::new(),
                html_url: release.html_url.clone(),
            }
        } else {
            parse_release_notes_markdown(
                &release.version,
                &release.published_date,
                &release.body,
                &release.html_url,
            )
        };
        Self {
            doc,
            scroll: gpui::ScrollHandle::new(),
            request_id: None,
            fetch_failed: false,
        }
    }
}

#[derive(Clone, Debug)]
pub(in super::super) struct ImportConfirmModalState {
    pub(super) file_name: String,
    pub(super) bundle: ConfigExportBundle,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in super::super) enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Downloading,
    Installing,
    Restarting,
}

#[derive(Clone, Debug)]
pub(in super::super) struct DownloadedPackage {
    pub(in super::super) version: String,
    pub(in super::super) path: PathBuf,
    pub(in super::super) sha256: String,
    pub(in super::super) verified: bool,
    pub(in super::super) supports_auto_install: bool,
}

#[derive(Clone, Debug, Default)]
pub(in super::super) struct UpdateRuntimeState {
    pub(in super::super) phase: UpdatePhase,
    request_id: u64,
    pub(in super::super) available: Option<ReleaseInfo>,
    notes_request_id: u64,
    pub(in super::super) downloaded: Option<DownloadedPackage>,
    pub(in super::super) notice: Option<String>,
    pub(in super::super) error: Option<String>,
    pub(in super::super) last_error_from_install: bool,
}

impl UpdateRuntimeState {
    pub(in super::super) fn is_busy(&self) -> bool {
        self.phase != UpdatePhase::Idle
    }

    pub(in super::super) fn is_installing_or_restarting(&self) -> bool {
        matches!(
            self.phase,
            UpdatePhase::Installing | UpdatePhase::Restarting
        )
    }

    fn next_request_id(&mut self) -> u64 {
        self.request_id = self.request_id.wrapping_add(1);
        self.request_id
    }

    pub(in super::super) fn clear_results(&mut self) {
        self.available = None;
        self.downloaded = None;
        self.notice = None;
        self.error = None;
        self.last_error_from_install = false;
    }

    /// Invalidates any in-flight check/download when switching update channels.
    pub(in super::super) fn reset_for_channel_change(&mut self) {
        if self.is_installing_or_restarting() {
            return;
        }
        self.next_request_id();
        self.phase = UpdatePhase::Idle;
        self.clear_results();
    }
}

fn should_keep_downloaded_for_release(
    dl: &DownloadedPackage,
    release: &ReleaseInfo,
    auto_install: bool,
) -> bool {
    let same_asset = release
        .asset
        .as_ref()
        .and_then(|a| std::path::Path::new(&a.name).file_name())
        == dl.path.file_name();
    dl.version == release.version
        && dl.supports_auto_install == auto_install
        && (dl.verified || release.checksums_url.is_none())
        && same_asset
}

pub(super) fn priority_label(priority: ProcessPriority) -> &'static str {
    match priority {
        ProcessPriority::Unchanged => tr("rulePriorityUnchanged"),
        ProcessPriority::Low => tr("rulePriorityLow"),
        ProcessPriority::BelowNormal => tr("rulePriorityBelowNormal"),
        ProcessPriority::Normal => tr("rulePriorityNormal"),
        ProcessPriority::AboveNormal => tr("rulePriorityAboveNormal"),
        ProcessPriority::High => tr("rulePriorityHigh"),
    }
}

pub(in super::super) fn channel_label(channel: UpdateChannel) -> &'static str {
    match channel {
        UpdateChannel::Stable => tr("updateChannelStable"),
        UpdateChannel::Beta => tr("updateChannelBeta"),
    }
}

pub(in super::super) fn route_label(route: DownloadRoute) -> &'static str {
    match route {
        DownloadRoute::Auto => tr("updateRouteAuto"),
        DownloadRoute::Direct => tr("updateRouteDirect"),
        DownloadRoute::ProxyFirst => tr("updateRouteProxyFirst"),
    }
}

impl Monitor {
    pub(in super::super) fn settings_add_process_rule(&mut self, cx: &mut Context<Self>) {
        let Some(pattern) = ProcessRule::normalize_pattern(&self.settings_ui.rule_draft) else {
            return;
        };
        if let Some(existing) = self
            .app_settings
            .rules
            .iter()
            .position(|r| r.pattern.eq_ignore_ascii_case(&pattern))
        {
            self.settings_ui.rule_draft.clear();
            self.settings_ui.rule_input_focused = false;
            self.blur_search();
            if !self.app_settings.rules[existing].enabled {
                let mut next = self.app_settings.clone();
                next.rules[existing].enabled = true;
                if self.save_app_settings(next) {
                    self.reapply_process_rules_now(cx);
                }
            }
            cx.notify();
            return;
        }
        let mut next = self.app_settings.clone();
        next.rules.push(ProcessRule::new(pattern));
        if self.save_app_settings(next) {
            self.settings_ui.rule_draft.clear();
            self.settings_ui.rule_input_focused = false;
            self.blur_search();
            self.reapply_process_rules_now(cx);
        }
        cx.notify();
    }

    pub(in super::super) fn open_or_add_rule_for_process(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pattern) = ProcessRule::normalize_pattern(&name) {
            let exists = self
                .app_settings
                .rules
                .iter()
                .any(|r| r.pattern.eq_ignore_ascii_case(&pattern));
            if !exists {
                let mut next = self.app_settings.clone();
                next.rules.push(ProcessRule::new(pattern.clone()));
                if self.save_app_settings(next) {
                    self.reapply_process_rules_now(cx);
                    self.show_toast(tr("ruleAddedToast").replace("{name}", &pattern), false, cx);
                }
            }
        }
        self.switch_page(Page::Settings, cx);
        self.settings_ui.search_query.clear();
        self.settings_ui.section = 5;
        self.settings_ui.pending_scroll_section = Some(5);
        let view = cx.entity().downgrade();
        window.on_next_frame(move |_window, cx| {
            if let Some(view) = view.upgrade() {
                view.update(cx, |this, cx| {
                    if let Some(target) = this.settings_ui.pending_scroll_section.take() {
                        this.settings_ui.scroll.scroll_to_top_of_item(target);
                        cx.notify();
                    }
                });
            }
        });
        cx.notify();
    }

    fn reapply_process_rules_now(&mut self, cx: &mut Context<Self>) {
        self.rule_engine.bump_revision();
        let rows = self.sample.clone();
        self.dispatch_process_rules(&rows.rows, cx);
    }

    pub(super) fn update_process_rule(
        &mut self,
        index: usize,
        mutate: impl FnOnce(&mut ProcessRule),
        cx: &mut Context<Self>,
    ) {
        if index >= self.app_settings.rules.len() {
            return;
        }
        let mut next = self.app_settings.clone();
        mutate(&mut next.rules[index]);
        if self.save_app_settings(next) {
            self.reapply_process_rules_now(cx);
        }
        cx.notify();
    }

    fn remove_process_rule(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.app_settings.rules.len() {
            return;
        }
        let mut next = self.app_settings.clone();
        next.rules.remove(index);
        if self.save_app_settings(next) {
            self.reapply_process_rules_now(cx);
        }
        cx.notify();
    }

    pub(in super::super) fn run_startup_update_and_star_checks(&mut self, cx: &mut Context<Self>) {
        if should_open_first_launch_onboarding(&self.app_settings) {
            self.open_onboarding_modal(cx);
            return;
        }

        let cur_ver = env!("CARGO_PKG_VERSION");
        let mut next = self.app_settings.clone();
        let mut settings_changed = false;

        match self.app_settings.update.last_seen_version.as_deref() {
            Some(prev) if prev != cur_ver => {
                next.update.last_seen_version = Some(cur_ver.to_owned());
                settings_changed = true;
                if self.app_settings.update.show_release_notes {
                    self.open_current_release_notes(cx);
                } else {
                    self.show_toast(
                        tr("updatedToVersionToast").replace("{version}", cur_ver),
                        false,
                        cx,
                    );
                }
            }
            None => {
                next.update.last_seen_version = Some(cur_ver.to_owned());
                settings_changed = true;
            }
            _ => {}
        }

        if self.app_settings.update.star_reminder {
            let today = today_local_date();
            if self.app_settings.update.last_star_prompt_date.as_deref() != Some(today.as_str()) {
                self.star_banner_visible = true;
                next.update.last_star_prompt_date = Some(today);
                settings_changed = true;
            }
        }

        if settings_changed {
            self.save_app_settings(next);
        }

        if self.app_settings.update.auto_check {
            let now_secs = now_unix_secs();
            let due = self
                .app_settings
                .update
                .last_checked_at
                .is_none_or(|last| now_secs.saturating_sub(last) >= AUTO_CHECK_INTERVAL_SECS);
            if due {
                self.start_update_check(true, cx);
            }
        }
    }

    pub(in super::super) fn open_current_release_notes(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.settings_ui.update_state;
        state.notes_request_id = state.notes_request_id.wrapping_add(1);
        let request_id = state.notes_request_id;
        self.settings_ui.release_notes_modal = Some(ReleaseNotesModalState::loading(request_id));
        let route = self.app_settings.update.download_route;
        let mirror = self.app_settings.update.mirror;
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(fetch_version_release(
                env!("CARGO_PKG_VERSION"),
                route,
                mirror,
            ));
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(result) => break result,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Release notes worker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                if this
                    .settings_ui
                    .release_notes_modal
                    .as_ref()
                    .and_then(|m| m.request_id)
                    != Some(request_id)
                {
                    return;
                }
                let modal = match result {
                    Ok(release) => ReleaseNotesModalState::from_release(&release),
                    Err(error) => {
                        crate::logging::warn(
                            "updater",
                            &format!("release notes fetch failed: {error}"),
                        );
                        ReleaseNotesModalState::message("releaseNotesFetchFailed", None, true)
                    }
                };
                this.settings_ui.release_notes_modal = Some(modal);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in super::super) fn start_update_check(&mut self, silent: bool, cx: &mut Context<Self>) {
        if self.settings_ui.update_state.is_busy() {
            return;
        }
        let req_id = self.settings_ui.update_state.next_request_id();
        self.settings_ui.update_state.phase = UpdatePhase::Checking;
        if !silent {
            self.settings_ui.update_state.notice = None;
            self.settings_ui.update_state.error = None;
            self.settings_ui.update_state.last_error_from_install = false;
        }
        let channel = self.app_settings.update.channel;
        let route = self.app_settings.update.download_route;
        let mirror = self.app_settings.update.mirror;
        let cur_ver = env!("CARGO_PKG_VERSION").to_owned();
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check_for_updates(&cur_ver, channel, route, mirror));
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Update check worker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                if this.settings_ui.update_state.request_id != req_id
                    || this.app_settings.update.channel != channel
                {
                    this.about_ui.manual_check_pending = false;
                    return;
                }
                this.settings_ui.update_state.phase = UpdatePhase::Idle;
                let from_about = this.about_ui.manual_check_pending;
                this.about_ui.manual_check_pending = false;
                match result {
                    Ok(UpdateCheckOutcome::UpToDate {
                        checked_at,
                        source,
                        current_release: _,
                    }) => {
                        this.settings_ui.update_state.clear_results();
                        let mut next = this.app_settings.clone();
                        next.update.last_checked_at = Some(checked_at);
                        next.update.last_checked_source = Some(source.clone());
                        this.save_app_settings(next);
                        crate::logging::info("updater", &format!("up to date (source={source})"));
                        if from_about {
                            this.show_toast(tr("updateUpToDate").to_owned(), false, cx);
                        }
                    }
                    Ok(UpdateCheckOutcome::Available {
                        checked_at,
                        source,
                        release,
                    }) => {
                        let ver = release.version.clone();
                        let auto_install = supports_deb_auto_install(&release);
                        let keep_downloaded = this
                            .settings_ui
                            .update_state
                            .downloaded
                            .as_ref()
                            .is_some_and(|dl| {
                                should_keep_downloaded_for_release(dl, &release, auto_install)
                            });
                        if !keep_downloaded {
                            this.settings_ui.update_state.downloaded = None;
                        }
                        this.settings_ui.update_state.available = Some(release);
                        this.settings_ui.update_state.notice = None;
                        this.settings_ui.update_state.error = None;
                        this.settings_ui.update_state.last_error_from_install = false;
                        let mut next = this.app_settings.clone();
                        next.update.last_checked_at = Some(checked_at);
                        next.update.last_checked_source = Some(source.clone());
                        this.save_app_settings(next);
                        crate::logging::info(
                            "updater",
                            &format!("update available version={ver} source={source}"),
                        );

                        let in_background =
                            !this.window_open || this.window_minimized || !this.window_active;
                        if this.app_settings.update.notify_new_version && in_background {
                            send_desktop_notification(
                                &tr("updateNotifyTitle").replace("{version}", &ver),
                                tr("updateNotifyBody"),
                            );
                        } else if !silent || this.window_open {
                            this.show_toast(
                                tr("updateAvailableToast").replace("{version}", &ver),
                                false,
                                cx,
                            );
                        }
                    }
                    Err(err) => {
                        crate::logging::warn("updater", &format!("update check failed: {err}"));
                        if from_about {
                            this.show_toast(
                                tr("updateErrorDetail").replace("{error}", &err),
                                true,
                                cx,
                            );
                        }
                        if !silent {
                            this.settings_ui.update_state.notice = None;
                            this.settings_ui.update_state.error = Some(err);
                            this.settings_ui.update_state.last_error_from_install = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in super::super) fn start_update_action(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.update_state.is_busy() {
            return;
        }
        let Some(release) = self.settings_ui.update_state.available.clone() else {
            return;
        };
        let channel = self.app_settings.update.channel;
        let req_id = self.settings_ui.update_state.next_request_id();
        let auto_install = supports_deb_auto_install(&release);
        let cached = self
            .settings_ui
            .update_state
            .downloaded
            .clone()
            .filter(|dl| {
                auto_install
                    && dl.verified
                    && should_keep_downloaded_for_release(dl, &release, auto_install)
            });

        self.settings_ui.update_state.notice = None;
        self.settings_ui.update_state.error = None;
        self.settings_ui.update_state.last_error_from_install = false;

        if let Some(cached) = cached {
            self.settings_ui.update_state.phase = UpdatePhase::Installing;
            cx.notify();

            let path = cached.path.clone();
            let expected = cached.sha256.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let valid = sha256_file_hex(&path)
                    .is_ok_and(|actual| actual.eq_ignore_ascii_case(&expected));
                let _ = tx.send(valid);
            });
            cx.spawn(async move |view, cx| {
                let valid = loop {
                    match rx.try_recv() {
                        Ok(res) => break res,
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(50))
                                .await;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => break false,
                    }
                };
                let _ = view.update(cx, |this, cx| {
                    if this.settings_ui.update_state.request_id != req_id
                        || this.app_settings.update.channel != channel
                    {
                        return;
                    }
                    if valid {
                        this.run_deb_install(req_id, cached.path, cached.sha256, cx);
                    } else {
                        this.settings_ui.update_state.downloaded = None;
                        this.run_update_download(req_id, channel, release, auto_install, cx);
                    }
                });
            })
            .detach();
            return;
        }

        self.run_update_download(req_id, channel, release, auto_install, cx);
    }

    fn run_update_download(
        &mut self,
        req_id: u64,
        channel: UpdateChannel,
        release: ReleaseInfo,
        auto_install: bool,
        cx: &mut Context<Self>,
    ) {
        self.settings_ui.update_state.phase = UpdatePhase::Downloading;
        self.settings_ui.update_state.notice = None;
        self.settings_ui.update_state.error = None;
        self.settings_ui.update_state.last_error_from_install = false;
        let route = self.app_settings.update.download_route;
        let mirror = self.app_settings.update.mirror;
        cx.notify();

        let version = release.version.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(download_and_verify_release(&release, route, mirror));
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(100))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Update download worker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                if this.settings_ui.update_state.request_id != req_id
                    || this.app_settings.update.channel != channel
                {
                    return;
                }
                match result {
                    Ok(DownloadedRelease {
                        path,
                        sha256,
                        verified,
                    }) => {
                        this.settings_ui.update_state.downloaded = Some(DownloadedPackage {
                            version,
                            path: path.clone(),
                            sha256: sha256.clone(),
                            verified,
                            supports_auto_install: auto_install,
                        });
                        if !auto_install {
                            this.settings_ui.update_state.phase = UpdatePhase::Idle;
                            this.settings_ui.update_state.error = None;
                            cx.notify();
                        } else if !verified {
                            this.settings_ui.update_state.phase = UpdatePhase::Idle;
                            this.settings_ui.update_state.error =
                                Some(tr("updateInstallNoChecksum").to_owned());
                            this.settings_ui.update_state.last_error_from_install = true;
                            cx.notify();
                        } else {
                            this.run_deb_install(req_id, path, sha256, cx);
                        }
                    }
                    Err(err) => {
                        crate::logging::warn("updater", &format!("update download failed: {err}"));
                        this.settings_ui.update_state.phase = UpdatePhase::Idle;
                        this.settings_ui.update_state.error = Some(err);
                        this.settings_ui.update_state.last_error_from_install = false;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn run_deb_install(
        &mut self,
        req_id: u64,
        path: PathBuf,
        sha256: String,
        cx: &mut Context<Self>,
    ) {
        self.settings_ui.update_state.phase = UpdatePhase::Installing;
        self.settings_ui.update_state.notice = None;
        self.settings_ui.update_state.error = None;
        self.settings_ui.update_state.last_error_from_install = false;
        cx.notify();

        let install_path = path.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(install_downloaded_deb(&install_path, &sha256));
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(100))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Update installer worker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                if this.settings_ui.update_state.request_id != req_id {
                    return;
                }
                match result {
                    Ok(InstallUpdateOutcome::Installed { relaunch_exe }) => {
                        let _ = std::fs::remove_file(&path);
                        this.settings_ui.update_state.downloaded = None;
                        this.settings_ui.update_state.phase = UpdatePhase::Restarting;
                        this.settings_ui.update_state.notice = None;
                        this.settings_ui.update_state.error = None;
                        this.settings_ui.update_state.last_error_from_install = false;
                        cx.notify();

                        if let Err(err) = this.relaunch_after_update(&relaunch_exe, cx) {
                            crate::logging::warn(
                                "updater",
                                &format!("update installed but relaunch failed: {err}"),
                            );
                            this.settings_ui.update_state.phase = UpdatePhase::Idle;
                            this.settings_ui.update_state.available = None;
                            this.settings_ui.update_state.notice =
                                Some(tr("updateInstallManualRestart").to_owned());
                            this.show_toast(tr("updateInstallManualRestart").to_owned(), false, cx);
                            cx.notify();
                        }
                    }
                    Ok(InstallUpdateOutcome::Cancelled) => {
                        crate::logging::info(
                            "updater",
                            "update installation authorization cancelled",
                        );
                        this.settings_ui.update_state.phase = UpdatePhase::Idle;
                        this.settings_ui.update_state.error = None;
                        this.settings_ui.update_state.last_error_from_install = false;
                        this.settings_ui.update_state.notice =
                            Some(tr("updateInstallCancelled").to_owned());
                        cx.notify();
                    }
                    Err(err) => {
                        crate::logging::warn(
                            "updater",
                            &format!("update installation failed: {err}"),
                        );
                        this.settings_ui.update_state.phase = UpdatePhase::Idle;
                        this.settings_ui.update_state.notice = None;
                        this.settings_ui.update_state.error = Some(err);
                        this.settings_ui.update_state.last_error_from_install = true;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn start_export_config(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.config_io_busy {
            return;
        }
        self.settings_ui.config_io_busy = true;
        self.settings_ui.config_io_notice = None;
        let bundle = build_export_bundle(&self.app_settings, &self.component_settings);
        let title = tr("exportConfigDialogTitle").to_owned();
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = pick_export_path(&title).and_then(|opt| match opt {
                Some(path) => write_export_file(&path, &bundle).map(|()| Some(path)),
                None => Ok(None),
            });
            let _ = tx.send(res);
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("File picker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.config_io_busy = false;
                match result {
                    Ok(Some(path)) => {
                        this.settings_ui.config_io_notice = Some((
                            tr("exportConfigSuccess").replace("{path}", &path.to_string_lossy()),
                            false,
                        ));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        this.settings_ui.config_io_notice =
                            Some((tr("exportConfigFailed").replace("{error}", &err), true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_import_config(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.config_io_busy {
            return;
        }
        self.settings_ui.config_io_busy = true;
        self.settings_ui.config_io_notice = None;
        let title = tr("importConfigDialogTitle").to_owned();
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = pick_import_path(&title).and_then(|opt| match opt {
                Some(path) => {
                    let name = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.to_string_lossy().into_owned());
                    read_import_file(&path).map(|bundle| Some((name, bundle)))
                }
                None => Ok(None),
            });
            let _ = tx.send(res);
        });
        cx.spawn(async move |view, cx| {
            let result = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("File picker terminated".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.config_io_busy = false;
                match result {
                    Ok(Some((file_name, bundle))) => {
                        this.settings_ui.import_confirm_modal =
                            Some(ImportConfirmModalState { file_name, bundle });
                    }
                    Ok(None) => {}
                    Err(err) => {
                        this.settings_ui.config_io_notice =
                            Some((tr("importConfigFailed").replace("{error}", &err), true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_import_config(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.settings_ui.import_confirm_modal.take() else {
            return;
        };
        let (next_app, next_comp) =
            match merge_imported_bundle(&self.app_settings, &self.component_settings, modal.bundle)
            {
                Ok(pair) => pair,
                Err(err) => {
                    self.settings_ui.config_io_notice =
                        Some((tr("importConfigFailed").replace("{error}", &err), true));
                    cx.notify();
                    return;
                }
            };

        if !self.save_app_settings(next_app) {
            cx.notify();
            return;
        }
        if let Err(err) = next_comp.save() {
            self.settings_ui.config_io_notice = Some((
                tr("importConfigFailed").replace("{error}", &err.to_string()),
                true,
            ));
            cx.notify();
            return;
        }
        self.component_settings = next_comp;
        crate::i18n::set_language(self.app_settings.language);
        crate::units::sync(
            self.app_settings.byte_unit,
            self.app_settings.network_speed_unit,
        );
        self.history_store
            .set_config(crate::history::HistoryRecordConfig::from_settings(
                &self.app_settings.history,
            ));
        self.reload_locale(cx);
        self.reapply_process_rules_now(cx);
        self.relaunch_after_config_import(cx);
    }

    pub(super) fn rules_cards(&self, query: &str, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let section_match = matches_query(query, &[tr("rules")]);
        let mut cards: Vec<gpui::AnyElement> = Vec::new();

        let matches_card = section_match
            || matches_query(
                query,
                &[
                    tr("rulesAutoPriorityTitle"),
                    tr("rulesAutoPriorityHelp"),
                    tr("ruleEfficiencyMode"),
                    tr("ruleAdd"),
                ],
            )
            || self
                .app_settings
                .rules
                .iter()
                .any(|r| matches_query(query, &[&r.pattern]));

        if !matches_card {
            return cards;
        }

        let input_focused = self.text_target() == Some(text_input::Target::SettingsRuleName);
        let input_caret = self.search_caret.is_visible() && input_focused;
        let can_add = ProcessRule::normalize_pattern(&self.settings_ui.rule_draft).is_some();

        let input_box = horizontal()
            .id("settings-rule-name-input")
            .relative()
            .w(spx(196.))
            .h(spx(32.))
            .px(spx(10.))
            .rounded_md()
            .border_1()
            .border_color(rgb(if input_focused { p.blue } else { p.edge_strong }))
            .bg(rgb(p.input_bg))
            .cursor_text()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(fpx(12.))
                    .child(
                        horizontal()
                            .min_w_0()
                            .overflow_hidden()
                            .when(
                                !self.settings_ui.rule_draft.is_empty() || input_focused,
                                |d| {
                                    d.child(
                                        self.input_text(&self.settings_ui.rule_draft, input_caret),
                                    )
                                },
                            )
                            .when(self.settings_ui.rule_draft.is_empty(), |d| {
                                d.child(
                                    div()
                                        .text_color(rgb(p.placeholder))
                                        .truncate()
                                        .child(tr("rulePlaceholder")),
                                )
                            }),
                    )
                    .when(input_focused, |d| {
                        d.child(self.text_input_surface(cx, text_input::Target::SettingsRuleName))
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.commit_settings_number_input(cx);
                    this.close_settings_anchored_overlay();
                    this.settings_ui.rule_input_focused = true;
                    this.focus_search(cx);
                    this.focus.clone().focus(window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.settings_ui.rule_input_focused {
                    let was_rule_target =
                        this.text_target() == Some(text_input::Target::SettingsRuleName);
                    this.settings_ui.rule_input_focused = false;
                    if was_rule_target {
                        this.blur_search();
                    }
                    cx.notify();
                }
            }));

        let add_btn =
            action_button("settings-rule-add", tr("ruleAdd"), !can_add, None).when(can_add, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.settings_add_process_rule(cx);
                }))
            });

        let mut main_card = column()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p(spx(12.))
            .gap(spx(10.))
            .child(
                horizontal()
                    .gap(spx(12.))
                    .child(glyph_colored("bolt", 19. * scale, p.ink))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(4.))
                            .child(
                                div()
                                    .text_size(fpx(13.))
                                    .text_color(rgb(p.ink))
                                    .child(tr("rulesAutoPriorityTitle")),
                            )
                            .child(
                                div()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(tr("rulesAutoPriorityHelp")),
                            ),
                    )
                    .child(
                        horizontal()
                            .flex_shrink_0()
                            .gap(spx(8.))
                            .child(input_box)
                            .child(add_btn),
                    ),
            );

        if self.rule_engine.last_permission_denied > 0 {
            main_card = main_card.child(
                div()
                    .pl(spx(31.))
                    .child(settings_notice_banner(tr("rulePermissionHint"), false)),
            );
        }

        if !self.app_settings.rules.is_empty() {
            let mut list = column()
                .pl(spx(31.))
                .pt(spx(4.))
                .border_t_1()
                .border_color(rgb(p.edge))
                .gap(spx(8.));

            for (idx, rule) in self.app_settings.rules.iter().enumerate() {
                let matched = count_matching_processes(&self.sample.rows, rule);
                let match_text = if matched > 0 {
                    tr("ruleMatchedRunning").replace("{count}", &matched.to_string())
                } else {
                    tr("ruleNotRunning").to_owned()
                };
                let prio_open = matches!(
                    self.settings_ui.overlay,
                    Some(SettingsOverlay::RulePriorityMenu { index, .. }) if index == idx
                );
                let prio_bounds = Rc::new(Cell::new(Bounds::default()));
                let prio_bounds_click = prio_bounds.clone();
                let prio_disabled = rule.efficiency_mode;

                let prio_trigger = dropdown_trigger(
                    ("settings-rule-prio", idx),
                    if rule.efficiency_mode {
                        tr("rulePriorityEfficiencyFixed")
                    } else {
                        priority_label(rule.priority)
                    },
                    prio_open,
                    118.,
                    "chevron_down",
                    prio_bounds,
                )
                .when(prio_disabled, |d| d.opacity(0.55))
                .when(!prio_disabled, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        this.commit_settings_number_input(cx);
                        this.blur_settings_search();
                        if matches!(
                            this.settings_ui.overlay,
                            Some(SettingsOverlay::RulePriorityMenu { index, .. }) if index == idx
                        ) {
                            this.settings_ui.overlay = None;
                        } else {
                            this.settings_ui.overlay = Some(SettingsOverlay::RulePriorityMenu {
                                index: idx,
                                bounds: prio_bounds_click.get(),
                                viewport: window.viewport_size(),
                            });
                        }
                        cx.notify();
                    }))
                });

                let eff_on = rule.efficiency_mode;
                let eff_btn = horizontal()
                    .id(("settings-rule-eff", idx))
                    .flex_shrink_0()
                    .h(spx(30.))
                    .px(spx(10.))
                    .gap(spx(6.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if eff_on { p.green_edge } else { p.edge_strong }))
                    .bg(rgb(if eff_on { p.green_bg } else { p.card }))
                    .text_size(fpx(12.))
                    .text_color(rgb(if eff_on { p.green_text } else { p.ink }))
                    .cursor_pointer()
                    .when(!eff_on, |d| d.hover(move |h| h.bg(rgb(p.surface_hover))))
                    .when(eff_on, |d| {
                        d.child(glyph_colored("check", 12. * scale, p.green_text))
                    })
                    .child(tr("ruleEfficiencyMode"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.update_process_rule(
                            idx,
                            |r| r.efficiency_mode = !r.efficiency_mode,
                            cx,
                        );
                    }));

                let enable_toggle = toggle_switch(("settings-rule-enable", idx), rule.enabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.update_process_rule(idx, |r| r.enabled = !r.enabled, cx);
                    }));

                let delete_btn = horizontal()
                    .id(("settings-rule-del", idx))
                    .flex_shrink_0()
                    .justify_center()
                    .size(spx(30.))
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(p.edge))
                    .bg(rgb(p.card))
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.red_bg)).border_color(rgb(p.red_edge)))
                    .child(glyph_colored("trash", 14. * scale, p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.remove_process_rule(idx, cx);
                    }));

                list = list.child(
                    horizontal()
                        .gap(spx(10.))
                        .p(spx(8.))
                        .rounded_md()
                        .bg(rgb(p.card))
                        .border_1()
                        .border_color(rgb(p.edge))
                        .when(!rule.enabled, |d| d.opacity(0.6))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(2.))
                                .child(
                                    div()
                                        .font_family(theme::mono_font())
                                        .text_size(fpx(12.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(p.ink))
                                        .truncate()
                                        .child(rule.pattern.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(11.))
                                        .text_color(rgb(if matched > 0 {
                                            p.green_text
                                        } else {
                                            p.muted
                                        }))
                                        .child(match_text),
                                ),
                        )
                        .child(prio_trigger)
                        .child(eff_btn)
                        .child(enable_toggle)
                        .child(delete_btn),
                );
            }
            main_card = main_card.child(list);
        }

        cards.push(main_card.into_any_element());
        cards
    }

    pub(super) fn update_cards(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let u = &self.app_settings.update;
        let st = &self.settings_ui.update_state;
        let section_match = matches_query(query, &[tr("updates")]);
        let mut cards: Vec<gpui::AnyElement> = Vec::new();

        // 1. Update status card
        if section_match
            || matches_query(
                query,
                &[
                    tr("updateUpToDate"),
                    tr("updateCheckNow"),
                    tr("updateCurrentVersionLine"),
                ],
            )
        {
            let title_text: String = match st.phase {
                UpdatePhase::Checking => tr("updateChecking").to_owned(),
                UpdatePhase::Downloading => tr("updateDownloading").to_owned(),
                UpdatePhase::Installing => tr("updateInstalling").to_owned(),
                UpdatePhase::Restarting => tr("updateRestarting").to_owned(),
                UpdatePhase::Idle => {
                    if let Some(ref rel) = st.available {
                        if let Some(ref dl) = st.downloaded
                            && !dl.supports_auto_install
                        {
                            tr("updateDownloadedTitle").replace("{version}", &rel.version)
                        } else if st.error.is_some() && st.last_error_from_install {
                            tr("updateInstallFailedTitle").to_owned()
                        } else {
                            tr("updateAvailableTitle").replace("{version}", &rel.version)
                        }
                    } else if st.error.is_some() {
                        tr("updateCheckFailedTitle").to_owned()
                    } else {
                        tr("updateUpToDate").to_owned()
                    }
                }
            };

            let line1 = tr("updateCurrentVersionLine")
                .replace("{version}", env!("CARGO_PKG_VERSION"))
                .replace("{channel}", channel_label(u.channel));

            let line2: String = if st.phase == UpdatePhase::Installing {
                tr("updateInstallingHint").to_owned()
            } else if st.phase == UpdatePhase::Restarting {
                tr("updateRestarting").to_owned()
            } else if let Some(ref err) = st.error {
                tr("updateErrorDetail").replace("{error}", err)
            } else if let Some(ref notice) = st.notice {
                notice.clone()
            } else if let Some(ref dl) = st.downloaded {
                if dl.verified {
                    tr("updateDownloadedVerified").replace("{path}", &dl.path.to_string_lossy())
                } else {
                    tr("updateDownloadedSaved").replace("{path}", &dl.path.to_string_lossy())
                }
            } else if let Some(checked_at) = u.last_checked_at {
                let source = u.last_checked_source.as_deref().unwrap_or("GitHub");
                tr("updateLastChecked")
                    .replace("{time}", &format_check_time(checked_at))
                    .replace("{source}", source)
            } else {
                tr("updateNeverChecked").to_owned()
            };

            let busy = st.is_busy();
            let mut right_btns = horizontal().flex_shrink_0().gap(spx(8.));

            if let Some(ref rel) = st.available {
                let auto_install = supports_deb_auto_install(rel);
                let matching_dl = st
                    .downloaded
                    .as_ref()
                    .filter(|dl| dl.version == rel.version);
                let manual_only_downloaded =
                    matching_dl.is_some_and(|dl| !dl.supports_auto_install || !dl.verified);

                if !manual_only_downloaded {
                    let rel_for_notes = rel.clone();
                    right_btns = right_btns.child(
                        action_button(
                            "settings-update-view-new-notes",
                            tr("updateViewNewNotes"),
                            st.phase == UpdatePhase::Restarting,
                            None,
                        )
                        .when(st.phase != UpdatePhase::Restarting, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                this.close_settings_anchored_overlay();
                                this.settings_ui.release_notes_modal =
                                    Some(ReleaseNotesModalState::from_release(&rel_for_notes));
                                cx.notify();
                            }))
                        }),
                    );
                }

                if let Some(dl) = matching_dl {
                    let open_path = dl.path.to_string_lossy().into_owned();
                    right_btns = right_btns.child(
                        action_button(
                            "settings-update-open-downloaded",
                            tr("updateOpenDownloadDir"),
                            busy,
                            Some("folder"),
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                let target = open_path.clone();
                                cx.spawn(async move |view, cx| {
                                    let res = cx
                                        .background_executor()
                                        .spawn(async move {
                                            crate::services::open_file_location(&target)
                                        })
                                        .await;
                                    if let Err(err) = res {
                                        let _ = view.update(cx, |this, cx| {
                                            this.show_toast(
                                                tr("updateErrorDetail").replace("{error}", &err),
                                                true,
                                                cx,
                                            );
                                        });
                                    }
                                })
                                .detach();
                                let _ = this;
                            }))
                        }),
                    );
                }

                if rel.asset.is_some() && !manual_only_downloaded {
                    let primary_label = match st.phase {
                        UpdatePhase::Downloading => tr("updateDownloading"),
                        UpdatePhase::Installing => tr("updateInstalling"),
                        UpdatePhase::Restarting => tr("updateRestarting"),
                        UpdatePhase::Idle | UpdatePhase::Checking => {
                            if auto_install {
                                tr("updateInstallNow")
                            } else {
                                tr("updateDownloadNow")
                            }
                        }
                    };
                    right_btns = right_btns.child(
                        action_button(
                            "settings-update-download",
                            primary_label,
                            busy,
                            Some("download"),
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_update_action(cx);
                            }))
                        }),
                    );
                }
            } else if let Some(ref dl) = st.downloaded {
                let open_path = dl.path.to_string_lossy().into_owned();
                right_btns = right_btns.child(
                    action_button(
                        "settings-update-open-downloaded",
                        tr("updateOpenDownloadDir"),
                        busy,
                        Some("folder"),
                    )
                    .when(!busy, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            let target = open_path.clone();
                            cx.spawn(async move |view, cx| {
                                let res = cx
                                    .background_executor()
                                    .spawn(
                                        async move { crate::services::open_file_location(&target) },
                                    )
                                    .await;
                                if let Err(err) = res {
                                    let _ = view.update(cx, |this, cx| {
                                        this.show_toast(
                                            tr("updateErrorDetail").replace("{error}", &err),
                                            true,
                                            cx,
                                        );
                                    });
                                }
                            })
                            .detach();
                            let _ = this;
                        }))
                    }),
                );
            }

            right_btns = right_btns.child(
                action_button(
                    "settings-update-check",
                    if st.phase == UpdatePhase::Checking {
                        tr("updateChecking")
                    } else {
                        tr("updateCheckNow")
                    },
                    busy,
                    None,
                )
                .when(!busy, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| {
                        this.start_update_check(false, cx);
                    }))
                }),
            );

            let status_card = horizontal()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(12.))
                .child(glyph_colored("download", 19. * scale, p.ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(3.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(title_text),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(line1),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(if st.error.is_some() { p.red } else { p.muted }))
                                .child(line2),
                        ),
                )
                .child(right_btns);
            cards.push(status_card.into_any_element());
        }

        // 2. Auto check updates
        if section_match
            || matches_query(query, &[tr("autoCheckUpdates"), tr("autoCheckUpdatesHelp")])
        {
            let toggle = toggle_switch("settings-update-auto-check", u.auto_check).on_click(
                cx.listener(|this, _, _, cx| {
                    this.close_settings_anchored_overlay();
                    let mut next = this.app_settings.clone();
                    next.update.auto_check = !next.update.auto_check;
                    this.save_app_settings(next);
                    cx.notify();
                }),
            );
            cards.push(
                settings_card(
                    "stopwatch",
                    tr("autoCheckUpdates"),
                    Some(tr("autoCheckUpdatesHelp").into()),
                    toggle.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 3. Notify on new version
        if section_match
            || matches_query(query, &[tr("notifyNewVersion"), tr("notifyNewVersionHelp")])
        {
            let toggle = toggle_switch("settings-update-notify", u.notify_new_version).on_click(
                cx.listener(|this, _, _, cx| {
                    this.close_settings_anchored_overlay();
                    let mut next = this.app_settings.clone();
                    next.update.notify_new_version = !next.update.notify_new_version;
                    this.save_app_settings(next);
                    cx.notify();
                }),
            );
            cards.push(
                settings_card(
                    "bell",
                    tr("notifyNewVersion"),
                    Some(tr("notifyNewVersionHelp").into()),
                    toggle.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 4. Show release notes after update
        if section_match
            || matches_query(
                query,
                &[
                    tr("showReleaseNotes"),
                    tr("showReleaseNotesHelp"),
                    tr("viewCurrentReleaseNotes"),
                ],
            )
        {
            let right = horizontal()
                .flex_shrink_0()
                .gap(spx(10.))
                .child(
                    action_button(
                        "settings-view-release-notes",
                        tr("viewCurrentReleaseNotes"),
                        false,
                        None,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.open_current_release_notes(cx);
                    })),
                )
                .child(
                    toggle_switch("settings-update-show-notes", u.show_release_notes).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.close_settings_anchored_overlay();
                            let mut next = this.app_settings.clone();
                            next.update.show_release_notes = !next.update.show_release_notes;
                            this.save_app_settings(next);
                            cx.notify();
                        }),
                    ),
                );
            cards.push(
                settings_card(
                    "scroll_text",
                    tr("showReleaseNotes"),
                    Some(tr("showReleaseNotesHelp").into()),
                    right.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 5. Update channel
        if section_match
            || matches_query(
                query,
                &[
                    tr("updateChannel"),
                    tr("updateChannelHelp"),
                    tr("updateChannelStable"),
                    tr("updateChannelBeta"),
                ],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::UpdateChannelMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let channel_locked = st.is_installing_or_restarting();
            let trigger = dropdown_trigger(
                "settings-update-channel",
                channel_label(u.channel),
                open,
                104.,
                "chevron_down",
                bounds_cell,
            )
            .when(channel_locked, |d| d.opacity(0.55))
            .when(!channel_locked, |d| {
                d.on_click(cx.listener(move |this, _, window, cx| {
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    if matches!(
                        this.settings_ui.overlay,
                        Some(SettingsOverlay::UpdateChannelMenu { .. })
                    ) {
                        this.settings_ui.overlay = None;
                    } else {
                        this.settings_ui.overlay = Some(SettingsOverlay::UpdateChannelMenu {
                            bounds: bounds_click.get(),
                            viewport: window.viewport_size(),
                        });
                    }
                    cx.notify();
                }))
            });
            cards.push(
                settings_card(
                    "sparkles",
                    tr("updateChannel"),
                    Some(tr("updateChannelHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 6. Download route
        if section_match
            || matches_query(
                query,
                &[
                    tr("downloadRoute"),
                    tr("downloadRouteHelp"),
                    tr("updateRouteAuto"),
                    tr("updateRouteDirect"),
                    tr("updateRouteProxyFirst"),
                ],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::DownloadRouteMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-download-route",
                route_label(u.download_route),
                open,
                238.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::DownloadRouteMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::DownloadRouteMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "globe",
                    tr("downloadRoute"),
                    Some(tr("downloadRouteHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 7. Acceleration proxy
        if section_match
            || matches_query(
                query,
                &[tr("accelerationProxy"), tr("accelerationProxyHelp")],
            )
        {
            let disabled = u.download_route == DownloadRoute::Direct;
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::MirrorProxyMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-mirror-proxy",
                u.mirror.host(),
                open,
                148.,
                "chevron_down",
                bounds_cell,
            )
            .when(disabled, |d| d.opacity(0.55))
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |this, _, window, cx| {
                    this.commit_settings_number_input(cx);
                    this.blur_settings_search();
                    if matches!(
                        this.settings_ui.overlay,
                        Some(SettingsOverlay::MirrorProxyMenu { .. })
                    ) {
                        this.settings_ui.overlay = None;
                    } else {
                        this.settings_ui.overlay = Some(SettingsOverlay::MirrorProxyMenu {
                            bounds: bounds_click.get(),
                            viewport: window.viewport_size(),
                        });
                    }
                    cx.notify();
                }))
            });
            cards.push(
                settings_card(
                    "arrows_up_down",
                    tr("accelerationProxy"),
                    Some(tr("accelerationProxyHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 8. Star reminder
        if section_match || matches_query(query, &[tr("starReminder"), tr("starReminderHelp")]) {
            let toggle = toggle_switch("settings-star-reminder", u.star_reminder).on_click(
                cx.listener(|this, _, _, cx| {
                    this.close_settings_anchored_overlay();
                    let mut next = this.app_settings.clone();
                    next.update.star_reminder = !next.update.star_reminder;
                    if !next.update.star_reminder {
                        this.star_banner_visible = false;
                    }
                    this.save_app_settings(next);
                    cx.notify();
                }),
            );
            cards.push(
                settings_card(
                    "star",
                    tr("starReminder"),
                    Some(tr("starReminderHelp").into()),
                    toggle.into_any_element(),
                )
                .into_any_element(),
            );
        }

        cards
    }

    pub(super) fn import_export_cards(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let section_match = matches_query(query, &[tr("importAndExport")]);
        let mut cards: Vec<gpui::AnyElement> = Vec::new();

        if let Some((msg, is_err)) = &self.settings_ui.config_io_notice
            && (query.is_empty() || section_match)
        {
            cards.push(settings_notice_banner(msg.clone(), *is_err).into_any_element());
        }

        if section_match
            || matches_query(
                query,
                &[
                    tr("configFile"),
                    tr("configFileHelp"),
                    tr("configFileExclusions"),
                    tr("exportConfig"),
                    tr("importConfig"),
                ],
            )
        {
            let busy = self.settings_ui.config_io_busy;
            let right_btns = horizontal()
                .flex_shrink_0()
                .gap(spx(8.))
                .child(
                    action_button(
                        "settings-config-export",
                        tr("exportConfig"),
                        busy,
                        Some("download"),
                    )
                    .when(!busy, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.close_settings_anchored_overlay();
                            this.start_export_config(cx);
                        }))
                    }),
                )
                .child(
                    action_button(
                        "settings-config-import",
                        tr("importConfig"),
                        busy,
                        Some("upload"),
                    )
                    .when(!busy, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.close_settings_anchored_overlay();
                            this.start_import_config(cx);
                        }))
                    }),
                );

            let card = horizontal()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(12.))
                .child(glyph_colored("archive_box", 19. * scale, p.ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(4.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("configFile")),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr("configFileHelp")),
                        )
                        .child(
                            div()
                                .text_size(fpx(11.5))
                                .text_color(rgb(p.subtle))
                                .child(tr("configFileExclusions")),
                        ),
                )
                .child(right_btns);
            cards.push(card.into_any_element());
        }

        cards
    }

    pub(super) fn rules_update_overlay(
        &self,
        overlay: &SettingsOverlay,
        viewport: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        match *overlay {
            SettingsOverlay::RulePriorityMenu { index, bounds, .. } => {
                let current = self
                    .app_settings
                    .rules
                    .get(index)
                    .map(|r| r.priority)
                    .unwrap_or(ProcessPriority::Unchanged);
                let items = ProcessPriority::ALL
                    .into_iter()
                    .map(|prio| {
                        (
                            prio,
                            SharedString::from(priority_label(prio)),
                            current == prio,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-rule-prio-menu",
                    bounds,
                    viewport,
                    136.,
                    None,
                    items,
                    cx,
                    move |this, prio, _, cx| {
                        this.settings_ui.overlay = None;
                        this.update_process_rule(index, |r| r.priority = prio, cx);
                    },
                ))
            }
            SettingsOverlay::UpdateChannelMenu { bounds, .. } => {
                let current = self.app_settings.update.channel;
                let items = UpdateChannel::ALL
                    .into_iter()
                    .map(|ch| (ch, SharedString::from(channel_label(ch)), current == ch))
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-update-channel-menu",
                    bounds,
                    viewport,
                    112.,
                    None,
                    items,
                    cx,
                    |this, ch, _, cx| {
                        this.settings_ui.overlay = None;
                        if this.settings_ui.update_state.is_installing_or_restarting() {
                            cx.notify();
                            return;
                        }
                        if this.app_settings.update.channel != ch
                            || this.settings_ui.error == Some("saveError")
                        {
                            let channel_changed = this.app_settings.update.channel != ch;
                            let mut next = this.app_settings.clone();
                            next.update.channel = ch;
                            if this.save_app_settings(next) && channel_changed {
                                this.settings_ui.update_state.reset_for_channel_change();
                            }
                        }
                        cx.notify();
                    },
                ))
            }
            SettingsOverlay::DownloadRouteMenu { bounds, .. } => {
                let current = self.app_settings.update.download_route;
                let items = DownloadRoute::ALL
                    .into_iter()
                    .map(|r| (r, SharedString::from(route_label(r)), current == r))
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-download-route-menu",
                    bounds,
                    viewport,
                    244.,
                    None,
                    items,
                    cx,
                    |this, route, _, cx| {
                        this.settings_ui.overlay = None;
                        if this.app_settings.update.download_route != route
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.update.download_route = route;
                            this.save_app_settings(next);
                        }
                        cx.notify();
                    },
                ))
            }
            SettingsOverlay::MirrorProxyMenu { bounds, .. } => {
                let current = self.app_settings.update.mirror;
                let items = MirrorProxy::ALL
                    .into_iter()
                    .map(|m| (m, SharedString::from(m.host()), current == m))
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-mirror-proxy-menu",
                    bounds,
                    viewport,
                    156.,
                    None,
                    items,
                    cx,
                    |this, mirror, _, cx| {
                        this.settings_ui.overlay = None;
                        if this.app_settings.update.mirror != mirror
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.update.mirror = mirror;
                            this.save_app_settings(next);
                        }
                        cx.notify();
                    },
                ))
            }
            _ => None,
        }
    }

    pub(in super::super) fn release_notes_modal_overlay(
        &self,
        modal: ReleaseNotesModalState,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let scale = ui_scale();
        let viewport = window.viewport_size();
        let max_h = (f32::from(viewport.height) - 48. * scale).max(260.);
        let modal_h = max_h.min(640. * scale);
        let doc = &modal.doc;

        let mut body_col = column()
            .id("settings-release-notes-scroll")
            .track_scroll(&modal.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(spx(22.))
            .py(spx(14.))
            .gap(spx(16.));

        if !doc.summary.is_empty() {
            body_col = body_col.child(
                div()
                    .text_size(fpx(13.))
                    .line_height(fpx(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(p.ink))
                    .child(doc.summary.clone()),
            );
        }

        if !doc.features.is_empty() {
            let mut feat_sec = column().gap(spx(10.)).child(
                horizontal()
                    .gap(spx(6.))
                    .px(spx(10.))
                    .py(spx(3.))
                    .rounded_full()
                    .bg(rgb(p.green_bg))
                    .self_start()
                    .child(div().size(spx(6.)).rounded_full().bg(rgb(p.green)))
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.green_text))
                            .child(format!(
                                "{}  {}",
                                tr("releaseNotesFeatures"),
                                doc.features.len()
                            )),
                    ),
            );

            for (chunk_idx, chunk) in doc.features.chunks(2).enumerate() {
                let mut row = horizontal().items_stretch().gap(spx(10.));
                for (col_idx, card) in chunk.iter().enumerate() {
                    let feat_idx = chunk_idx * 2 + col_idx;
                    let has_header = !card.title.is_empty() || card.commit_url.is_some();
                    let commit_url = card.commit_url.clone();
                    let commit_hash = card.commit_hash.clone();
                    row = row.child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .p(spx(12.))
                            .gap(spx(6.))
                            .rounded_lg()
                            .bg(rgb(p.panel))
                            .border_1()
                            .border_color(rgb(p.edge))
                            .when(has_header, |d| {
                                d.child(
                                    horizontal()
                                        .items_start()
                                        .justify_between()
                                        .gap(spx(8.))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(fpx(13.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(p.ink))
                                                .child(card.title.clone()),
                                        )
                                        .when_some(commit_url, |h, url| {
                                            h.child(
                                                div()
                                                    .id(("release-note-feature-commit", feat_idx))
                                                    .flex_shrink_0()
                                                    .cursor_pointer()
                                                    .text_size(fpx(11.5))
                                                    .text_color(rgb(p.blue))
                                                    .child(commit_hash)
                                                    .on_click(cx.listener(move |_, _, _, _| {
                                                        let _ = open_external_url(&url);
                                                    })),
                                            )
                                        }),
                                )
                            })
                            .child(
                                div()
                                    .text_size(fpx(12.))
                                    .line_height(fpx(18.))
                                    .text_color(rgb(p.muted))
                                    .child(card.body.clone()),
                            ),
                    );
                }
                if chunk.len() == 1 {
                    row = row.child(div().flex_1().min_w_0());
                }
                feat_sec = feat_sec.child(row);
            }
            body_col = body_col.child(feat_sec);
        }

        if !doc.fixes.is_empty() {
            let mut fix_sec = column().gap(spx(10.)).child(
                horizontal()
                    .gap(spx(6.))
                    .px(spx(10.))
                    .py(spx(3.))
                    .rounded_full()
                    .bg(rgb(p.badge_info_bg))
                    .self_start()
                    .child(div().size(spx(6.)).rounded_full().bg(rgb(p.blue)))
                    .child(
                        div()
                            .text_size(fpx(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.badge_info_fg))
                            .child(format!("{}  {}", tr("releaseNotesFixes"), doc.fixes.len())),
                    ),
            );

            for (fix_idx, item) in doc.fixes.iter().enumerate() {
                let commit_url = item.commit_url.clone();
                let commit_hash = item.commit_hash.clone();
                fix_sec = fix_sec.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(spx(8.))
                        .child(
                            div()
                                .mt(spx(7.))
                                .flex_shrink_0()
                                .size(spx(5.))
                                .rounded_full()
                                .bg(rgb(p.blue)),
                        )
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(2.))
                                .when(!item.title.is_empty(), |d| {
                                    d.child(
                                        div()
                                            .text_size(fpx(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(p.ink))
                                            .child(item.title.clone()),
                                    )
                                })
                                .child(
                                    div()
                                        .text_size(fpx(12.))
                                        .line_height(fpx(18.))
                                        .text_color(rgb(p.muted))
                                        .child(item.body.clone()),
                                ),
                        )
                        .when_some(commit_url, |row, url| {
                            row.child(
                                div()
                                    .id(("release-note-fix-commit", fix_idx))
                                    .flex_shrink_0()
                                    .cursor_pointer()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.blue))
                                    .child(commit_hash)
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        let _ = open_external_url(&url);
                                    })),
                            )
                        }),
                );
            }
            body_col = body_col.child(fix_sec);
        }

        if !doc.commits.is_empty() {
            let mut commits = column().gap(spx(8.)).child(
                div()
                    .text_size(fpx(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(p.ink))
                    .child(format!(
                        "{}  {}",
                        tr("releaseNotesCommits"),
                        doc.commits.len()
                    )),
            );
            for (index, commit) in doc.commits.iter().enumerate() {
                let mut row = horizontal().items_start().gap(spx(8.)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(fpx(12.))
                        .line_height(fpx(18.))
                        .text_color(rgb(p.ink))
                        .child(commit.subject.clone()),
                );
                if let Some(url) = commit.url.clone() {
                    row = row.child(
                        div()
                            .id(("release-note-commit", index))
                            .flex_shrink_0()
                            .cursor_pointer()
                            .text_size(fpx(12.))
                            .text_color(rgb(p.blue))
                            .child(commit.hash.clone())
                            .on_click(cx.listener(move |_, _, _, _| {
                                let _ = open_external_url(&url);
                            })),
                    );
                }
                commits = commits.child(row);
            }
            body_col = body_col.child(commits);
        }

        let github_url = doc.html_url.clone();
        let header_title = tr("releaseNotesModalTitle").replace("{version}", &doc.version);
        let header_date = if doc.date.is_empty() {
            String::new()
        } else {
            tr("releaseNotesPublishedOn").replace("{date}", &doc.date)
        };

        div()
            .id("settings-release-notes-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(p.modal_scrim_rgba))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_ui.release_notes_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("settings-release-notes-modal")
                    .w(spx(640.))
                    .h(px(modal_h))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        horizontal()
                            .px(spx(22.))
                            .pt(spx(18.))
                            .pb(spx(12.))
                            .gap(spx(12.))
                            .border_b_1()
                            .border_color(rgb(p.edge))
                            .child(gpui::img(self.logo.clone()).size(spx(34.)).rounded_md())
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(spx(2.))
                                    .child(
                                        div()
                                            .text_size(fpx(16.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(p.ink))
                                            .child(header_title),
                                    )
                                    .when(!header_date.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(fpx(11.5))
                                                .text_color(rgb(p.muted))
                                                .child(header_date),
                                        )
                                    }),
                            ),
                    )
                    .child(body_col)
                    .child(
                        horizontal()
                            .px(spx(22.))
                            .py(spx(12.))
                            .border_t_1()
                            .border_color(rgb(p.edge))
                            .justify_between()
                            .child(
                                horizontal()
                                    .id("settings-release-notes-github")
                                    .gap(spx(6.))
                                    .px(spx(8.))
                                    .py(spx(5.))
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                                    .text_size(fpx(12.5))
                                    .text_color(rgb(p.ink))
                                    .child(glyph_colored("external_link", 14. * scale, p.muted))
                                    .child(tr("releaseNotesViewOnGitHub"))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        let _ = open_external_url(&github_url);
                                    })),
                            )
                            .when(modal.fetch_failed, |d| {
                                d.child(
                                    div()
                                        .id("settings-release-notes-retry")
                                        .px(spx(8.))
                                        .py(spx(5.))
                                        .rounded_md()
                                        .cursor_pointer()
                                        .hover(move |h| h.bg(rgb(p.surface_hover)))
                                        .text_size(fpx(12.5))
                                        .text_color(rgb(p.ink))
                                        .child(crate::i18n::get_str(LocaleFile::Common, "retry"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_current_release_notes(cx);
                                        })),
                                )
                            })
                            .child(
                                div()
                                    .id("settings-release-notes-close")
                                    .px(spx(18.))
                                    .h(spx(32.))
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(rgb(p.blue))
                                    .text_color(rgb(p.on_accent))
                                    .cursor_pointer()
                                    .hover(|h| h.opacity(0.9))
                                    .text_size(fpx(12.5))
                                    .child(tr("close"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings_ui.release_notes_modal = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn import_confirm_modal_overlay(
        &self,
        modal: ImportConfirmModalState,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let desc = tr("importConfirmModalDesc")
            .replace("{file}", &modal.file_name)
            .replace("{version}", &modal.bundle.exported_by_version);
        div()
            .id("settings-import-confirm-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(p.modal_scrim_rgba))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_ui.import_confirm_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("settings-import-confirm-modal")
                    .w(spx(430.))
                    .p(spx(18.))
                    .gap(spx(12.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .text_size(fpx(15.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("importConfirmModalTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .line_height(fpx(18.))
                            .text_color(rgb(p.muted))
                            .child(desc),
                    )
                    .child(
                        horizontal()
                            .justify_end()
                            .gap(spx(8.))
                            .pt(spx(4.))
                            .child(
                                action_button(
                                    "settings-import-confirm-cancel",
                                    tr("cancel"),
                                    false,
                                    None,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.settings_ui.import_confirm_modal = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .id("settings-import-confirm-ok")
                                    .px(spx(14.))
                                    .h(spx(30.))
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(rgb(p.blue))
                                    .text_color(rgb(p.on_accent))
                                    .cursor_pointer()
                                    .hover(|h| h.opacity(0.9))
                                    .text_size(fpx(12.))
                                    .child(tr("importConfirmAction"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_import_config(cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(in super::super) fn star_reminder_banner(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let scale = ui_scale();
        column()
            .id("star-reminder-banner")
            .absolute()
            .right(spx(16.))
            .bottom(spx(40.))
            .w(spx(316.))
            .p(spx(12.))
            .gap(spx(8.))
            .rounded_lg()
            .bg(rgb(p.card))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .shadow_md()
            .occlude()
            .child(
                horizontal()
                    .gap(spx(8.))
                    .child(glyph_colored("star", 16. * scale, p.amber))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(fpx(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(p.ink))
                            .child(tr("starPromptTitle")),
                    )
                    .child(
                        div()
                            .id("star-reminder-dismiss")
                            .p(spx(2.))
                            .rounded_sm()
                            .cursor_pointer()
                            .hover(move |h| h.bg(rgb(p.surface_hover)))
                            .child(glyph_colored("dismiss", 12. * scale, p.muted))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_banner_visible = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .text_size(fpx(11.5))
                    .text_color(rgb(p.muted))
                    .child(tr("starPromptBody")),
            )
            .child(
                horizontal()
                    .justify_end()
                    .gap(spx(8.))
                    .child(
                        action_button("star-reminder-later", tr("starPromptDismiss"), false, None)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.star_banner_visible = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        horizontal()
                            .id("star-reminder-open")
                            .h(spx(30.))
                            .px(spx(12.))
                            .gap(spx(6.))
                            .rounded_md()
                            .bg(rgb(p.blue))
                            .text_color(rgb(p.on_accent))
                            .text_size(fpx(12.))
                            .cursor_pointer()
                            .hover(|h| h.opacity(0.9))
                            .child(glyph_colored("external_link", 12. * scale, p.on_accent))
                            .child(tr("starPromptOpenGitHub"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let _ = open_external_url(GITHUB_REPO_URL);
                                this.star_banner_visible = false;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

pub(in super::super) fn should_open_first_launch_onboarding(settings: &AppSettings) -> bool {
    !settings.onboarding_completed && settings.update.last_seen_version.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_launch_onboarding_only_triggers_for_fresh_installs() {
        let fresh = AppSettings::default();
        assert!(should_open_first_launch_onboarding(&fresh));

        let mut completed = AppSettings::default();
        completed.onboarding_completed = true;
        assert!(!should_open_first_launch_onboarding(&completed));

        let mut upgrading = AppSettings::default();
        upgrading.update.last_seen_version = Some("0.0.2".into());
        assert!(!should_open_first_launch_onboarding(&upgrading));
    }

    #[test]
    fn channel_change_invalidates_inflight_check_and_download_requests() {
        let mut st = UpdateRuntimeState::default();
        let req1 = st.next_request_id();
        st.phase = UpdatePhase::Downloading;
        st.notice = Some("pending".into());
        st.reset_for_channel_change();
        assert_ne!(st.request_id, req1);
        assert_eq!(st.phase, UpdatePhase::Idle);
        assert!(st.notice.is_none());

        // Installing/restarting cannot be cancelled by a channel switch.
        let req2 = st.next_request_id();
        st.phase = UpdatePhase::Installing;
        st.reset_for_channel_change();
        assert_eq!(st.request_id, req2);
        assert_eq!(st.phase, UpdatePhase::Installing);
    }

    #[test]
    fn downloaded_cache_invalidation_detects_added_checksums_and_replaced_assets() {
        let release_deb = ReleaseInfo {
            tag: "linux-v0.0.6".into(),
            version: "0.0.6".into(),
            published_date: String::new(),
            html_url: crate::updater::GITHUB_RELEASES_URL.into(),
            body: String::new(),
            prerelease: false,
            asset: Some(crate::updater::ReleaseAsset {
                name: "argus-linux_0.0.6_amd64.deb".into(),
                download_url: "https://github.com/davinyue/argus-linux/releases/download/linux-v0.0.6/argus-linux_0.0.6_amd64.deb".into(),
                size: 1234,
            }),
            checksums_url: Some(
                "https://github.com/davinyue/argus-linux/releases/download/linux-v0.0.6/SHA256SUMS.txt"
                    .into(),
            ),
        };

        let verified_dl = DownloadedPackage {
            version: "0.0.6".into(),
            path: PathBuf::from("/tmp/argus-linux_0.0.6_amd64.deb"),
            sha256: "a".repeat(64),
            verified: true,
            supports_auto_install: true,
        };
        assert!(should_keep_downloaded_for_release(
            &verified_dl,
            &release_deb,
            true
        ));

        // Previously unverified download must be invalidated once checksums appear on the release.
        let mut unverified_dl = verified_dl.clone();
        unverified_dl.verified = false;
        assert!(!should_keep_downloaded_for_release(
            &unverified_dl,
            &release_deb,
            true
        ));

        // Previously downloaded tarball must be invalidated if a .deb is now available.
        let tar_dl = DownloadedPackage {
            version: "0.0.6".into(),
            path: PathBuf::from("/tmp/argus-linux-0.0.6-linux-x86_64.tar.gz"),
            sha256: "a".repeat(64),
            verified: true,
            supports_auto_install: false,
        };
        assert!(!should_keep_downloaded_for_release(
            &tar_dl,
            &release_deb,
            true
        ));
    }
}
