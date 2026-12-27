use super::*;
use crate::history::{
    HardwareCounts, HistoryRecordConfig, HistoryStorageStats, RetentionEstimate, default_directory,
    estimate_daily_bytes, estimate_retention, format_earliest_time, open_directory, pick_directory,
    resolve_directory, scan_storage_stats,
};
use crate::settings::{
    ByteUnitStyle, HIDE_RELEASE_MEMORY_MINUTES_OPTIONS, HISTORY_MAX_PROCESSES_OPTIONS,
    HISTORY_RETENTION_DAYS_OPTIONS, HISTORY_RETENTION_MAX_MB_OPTIONS, HISTORY_ROLLUP_DAYS_OPTIONS,
    HistorySettings, MINIMIZED_REFRESH_SECONDS_OPTIONS, NetworkSpeedUnit,
    REFRESH_INTERVAL_MS_OPTIONS,
};
use std::path::{Path, PathBuf};

pub(super) fn format_every_seconds(ms: u64) -> String {
    tr("everySeconds").replace("{seconds}", &crate::units::format_interval_seconds(ms))
}

pub(super) fn format_release_memory_option(minutes: Option<u32>) -> String {
    match minutes {
        None => tr("releaseNever").to_owned(),
        Some(0) => tr("releaseImmediately").to_owned(),
        Some(m) => tr("releaseAfterMinutes").replace("{minutes}", &m.to_string()),
    }
}

pub(super) fn byte_unit_label(style: ByteUnitStyle) -> &'static str {
    match style {
        ByteUnitStyle::Traditional => tr("byteUnitTraditional"),
        ByteUnitStyle::Binary => tr("byteUnitBinary"),
        ByteUnitStyle::Decimal => tr("byteUnitDecimal"),
    }
}

pub(super) fn format_max_processes_option(limit: Option<usize>) -> String {
    match limit {
        Some(0) => tr("processesNone").to_owned(),
        Some(20) => tr("processesAboutCountDefault").replace("{count}", "20"),
        Some(n) => tr("processesAboutCount").replace("{count}", &n.to_string()),
        None => tr("processesAll").to_owned(),
    }
}

pub(super) fn format_retention_days_option(days: Option<u32>) -> String {
    match days {
        None => tr("retentionUnlimited").to_owned(),
        Some(365) => tr("retentionOneYear").to_owned(),
        Some(d) => tr("retentionDays").replace("{days}", &d.to_string()),
    }
}

pub(super) fn format_retention_space_option(mb: Option<u64>) -> String {
    match mb {
        None => tr("retentionUnlimited").to_owned(),
        Some(m) => crate::units::format_quota_mb(m),
    }
}

pub(super) fn format_rollup_option(days: Option<u32>) -> String {
    match days {
        None => tr("rollupNever").to_owned(),
        Some(d) => tr("rollupAfterDays").replace("{days}", &d.to_string()),
    }
}

fn history_inline_badge(text: &'static str, with_shield: bool) -> gpui::Div {
    let p = palette();
    let scale = ui_scale();
    horizontal()
        .flex_shrink_0()
        .px(spx(6.))
        .py(px(1.))
        .gap(spx(3.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(p.edge))
        .bg(rgb(p.card))
        .when(with_shield, |d| {
            d.child(glyph_colored("shield", 11. * scale, p.muted))
        })
        .child(
            div()
                .text_size(fpx(10.5))
                .line_height(fpx(14.))
                .text_color(rgb(p.muted))
                .child(text),
        )
}

#[allow(clippy::too_many_arguments)]
fn record_content_checkbox(
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    badge: Option<(&'static str, bool)>,
    checked: bool,
    disabled: bool,
    on_toggle: impl Fn(&mut Monitor, &gpui::ClickEvent, &mut Window, &mut Context<Monitor>) + 'static,
    cx: &mut Context<Monitor>,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    let scale = ui_scale();
    let box_el = horizontal()
        .mt(spx(2.))
        .flex_shrink_0()
        .justify_center()
        .size(spx(16.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(if checked { p.blue } else { p.edge_strong }))
        .bg(rgb(if checked { p.blue } else { p.input_bg }))
        .when(disabled, |d| d.opacity(0.45))
        .when(checked, |d| {
            d.child(glyph_colored("check", 11. * scale, p.on_accent))
        });

    div()
        .id(id)
        .flex()
        .items_start()
        .flex_1()
        .min_w_0()
        .gap(spx(8.))
        .py(spx(4.))
        .px(spx(4.))
        .rounded_md()
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(move |h| h.bg(rgb(p.surface_hover)))
                .on_click(cx.listener(on_toggle))
        })
        .child(box_el)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(spx(2.))
                .child(
                    horizontal()
                        .gap(spx(6.))
                        .flex_wrap()
                        .child(
                            div()
                                .text_size(fpx(12.5))
                                .text_color(rgb(if disabled { p.muted } else { p.ink }))
                                .child(title),
                        )
                        .when_some(badge, |d, (text, shield)| {
                            d.child(history_inline_badge(text, shield))
                        }),
                )
                .child(
                    div()
                        .text_size(fpx(11.5))
                        .text_color(rgb(p.muted))
                        .child(desc),
                ),
        )
}

impl Monitor {
    fn current_hardware_counts(&self) -> HardwareCounts {
        HardwareCounts {
            disks: self.sample.hw.disks.len().max(1),
            nics: self.sample.hw.nics.len().max(1),
            gpus: self.sample.hw.gpus.len(),
            batteries: usize::from(self.sample.hw.battery.is_some()),
        }
    }

    pub(in super::super) fn refresh_history_storage_stats(&mut self, cx: &mut Context<Self>) {
        let dir = self
            .history_store
            .dir()
            .map(Path::to_path_buf)
            .or_else(|| resolve_directory(self.app_settings.history.storage_dir.as_deref()));
        let Some(dir) = dir else {
            self.settings_ui.history_stats = Some(HistoryStorageStats::default());
            self.settings_ui.history_stats_loading = false;
            return;
        };
        self.settings_ui.history_stats_loading = true;
        self.settings_ui.history_stats_gen = self.settings_ui.history_stats_gen.wrapping_add(1);
        let stats_gen = self.settings_ui.history_stats_gen;
        cx.spawn(async move |view, cx| {
            let stats = cx
                .background_executor()
                .spawn(async move { scan_storage_stats(&dir) })
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.settings_ui.history_stats_gen != stats_gen {
                    return;
                }
                this.settings_ui.history_stats = Some(stats);
                this.settings_ui.history_stats_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_history_settings_update(
        &mut self,
        mutate: impl FnOnce(&mut HistorySettings),
        refresh_stats: bool,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.app_settings.clone();
        mutate(&mut next.history);
        if next.history == self.app_settings.history && self.settings_ui.error != Some("saveError")
        {
            return;
        }
        if self.save_app_settings(next) {
            let cfg = HistoryRecordConfig::from_settings(&self.app_settings.history);
            self.history_store.set_config(cfg);
            if refresh_stats {
                let view = cx.entity().downgrade();
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(250))
                        .await;
                    let _ = cx.update(|cx| {
                        if let Some(view) = view.upgrade() {
                            view.update(cx, |this, cx| this.refresh_history_storage_stats(cx));
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(super) fn apply_unit_settings(
        &mut self,
        byte_unit: ByteUnitStyle,
        network_speed_unit: NetworkSpeedUnit,
        cx: &mut Context<Self>,
    ) {
        if self.app_settings.byte_unit == byte_unit
            && self.app_settings.network_speed_unit == network_speed_unit
            && self.settings_ui.error != Some("saveError")
        {
            return;
        }
        let mut next = self.app_settings.clone();
        next.byte_unit = byte_unit;
        next.network_speed_unit = network_speed_unit;
        if self.save_app_settings(next) {
            crate::units::sync(byte_unit, network_speed_unit);
            self.update_overlay(cx);
            self.update_taskbar(cx);
        }
        cx.notify();
    }

    fn open_history_storage_dir(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = resolve_directory(self.app_settings.history.storage_dir.as_deref()) else {
            return;
        };
        self.settings_ui.history_notice = None;
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { open_directory(&dir) })
                .await;
            if let Err(err) = res {
                let _ = view.update(cx, |this, cx| {
                    this.settings_ui.history_notice =
                        Some((tr("storageOpenError").replace("{error}", &err), true));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn start_change_history_dir(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.history_busy {
            return;
        }
        let current = resolve_directory(self.app_settings.history.storage_dir.as_deref());
        let title = tr("storageChooseTitle").to_owned();
        self.settings_ui.history_busy = true;
        self.settings_ui.history_notice = None;
        cx.notify();
        // Run the blocking native folder chooser on a dedicated OS thread so GPUI's
        // bounded background worker pool stays responsive while the dialog is open.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(pick_directory(current.as_deref(), &title));
        });
        cx.spawn(async move |view, cx| {
            let picked = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Folder chooser closed unexpectedly".into());
                    }
                }
            };
            let _ = view.update(cx, |this, cx| match picked {
                Ok(Some(chosen)) => {
                    this.commit_history_storage_dir_change(Some(chosen), cx);
                }
                Ok(None) => {
                    this.settings_ui.history_busy = false;
                    cx.notify();
                }
                Err(err) => {
                    this.settings_ui.history_busy = false;
                    this.settings_ui.history_notice =
                        Some((tr("storageChangeError").replace("{error}", &err), true));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn reset_history_storage_dir(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.history_busy || self.app_settings.history.storage_dir.is_none() {
            return;
        }
        self.settings_ui.history_busy = true;
        self.settings_ui.history_notice = None;
        cx.notify();
        self.commit_history_storage_dir_change(None, cx);
    }

    fn commit_history_storage_dir_change(
        &mut self,
        custom_dir: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let default_dir = default_directory();
        let normalized_custom = custom_dir.filter(|p| default_dir.as_ref() != Some(p));
        let target_dir = normalized_custom.clone().or(default_dir);
        let current_dir = self
            .history_store
            .dir()
            .map(Path::to_path_buf)
            .or_else(|| resolve_directory(self.app_settings.history.storage_dir.as_deref()));
        if target_dir == current_dir {
            self.settings_ui.history_busy = false;
            cx.notify();
            return;
        }
        let Some(rx) = self.history_store.request_change_dir(target_dir.clone()) else {
            self.settings_ui.history_busy = false;
            cx.notify();
            return;
        };
        let custom_string = normalized_custom.map(|p| p.to_string_lossy().into_owned());
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    rx.recv()
                        .unwrap_or_else(|_| Err("History worker channel closed".into()))
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.history_busy = false;
                match result {
                    Ok(reloaded) => {
                        this.history_store.commit_changed_dir(target_dir, reloaded);
                        this.history_ui.release_caches();
                        let mut next = this.app_settings.clone();
                        next.history.storage_dir = custom_string;
                        this.save_app_settings(next);
                        this.settings_ui.history_notice = None;
                        this.refresh_history_storage_stats(cx);
                    }
                    Err(err) => {
                        this.settings_ui.history_notice =
                            Some((tr("storageChangeError").replace("{error}", &err), true));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn confirm_clear_history(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.history_busy {
            return;
        }
        self.settings_ui.clear_history_modal = false;
        self.settings_ui.history_busy = true;
        self.settings_ui.history_notice = None;
        self.history_ui.release_caches();
        let rx = self.history_store.request_clear();
        cx.notify();
        let Some(rx) = rx else {
            self.settings_ui.history_busy = false;
            self.refresh_history_storage_stats(cx);
            cx.notify();
            return;
        };
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    rx.recv()
                        .unwrap_or_else(|_| Err("History worker channel closed".into()))
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.settings_ui.history_busy = false;
                if let Err(err) = result {
                    this.settings_ui.history_notice =
                        Some((tr("clearHistoryError").replace("{error}", &err), true));
                }
                this.refresh_history_storage_stats(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn data_history_cards(
        &self,
        query: &str,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let p = palette();
        let scale = ui_scale();
        let s = &self.app_settings;
        let h = &s.history;
        let section_match = matches_query(query, &[tr("dataAndHistory")]);
        let mut cards: Vec<gpui::AnyElement> = Vec::new();

        if let Some((msg, is_err)) = &self.settings_ui.history_notice
            && (query.is_empty() || section_match)
        {
            cards.push(settings_notice_banner(msg.clone(), *is_err).into_any_element());
        }

        // 1. Refresh rate
        if section_match || matches_query(query, &[tr("refreshRate"), tr("refreshRateHelp")]) {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::RefreshIntervalMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-refresh-rate",
                format_every_seconds(self.interval_ms),
                open,
                116.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::RefreshIntervalMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::RefreshIntervalMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "stopwatch",
                    tr("refreshRate"),
                    Some(tr("refreshRateHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 2. Refresh interval when minimized
        if section_match
            || matches_query(
                query,
                &[
                    tr("minimizedRefreshInterval"),
                    tr("minimizedRefreshIntervalHelp"),
                ],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::MinimizedRefreshMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-minimized-refresh",
                format_every_seconds(s.minimized_refresh_seconds * 1000),
                open,
                116.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::MinimizedRefreshMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::MinimizedRefreshMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "minimize_arrows",
                    tr("minimizedRefreshInterval"),
                    Some(tr("minimizedRefreshIntervalHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 3. Release memory when hidden
        if section_match
            || matches_query(
                query,
                &[
                    tr("releaseMemoryWhenHidden"),
                    tr("releaseMemoryWhenHiddenHelp"),
                ],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::HideReleaseMemoryMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-release-memory",
                format_release_memory_option(s.hide_release_memory_minutes),
                open,
                116.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::HideReleaseMemoryMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::HideReleaseMemoryMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "memory",
                    tr("releaseMemoryWhenHidden"),
                    Some(tr("releaseMemoryWhenHiddenHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 4. Byte units
        if section_match
            || matches_query(
                query,
                &[
                    tr("byteUnits"),
                    tr("byteUnitsHelp"),
                    tr("byteUnitTraditional"),
                    tr("byteUnitBinary"),
                    tr("byteUnitDecimal"),
                ],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::ByteUnitMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-byte-unit",
                byte_unit_label(s.byte_unit),
                open,
                232.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::ByteUnitMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::ByteUnitMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "binary_bytes",
                    tr("byteUnits"),
                    Some(tr("byteUnitsHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 5. Network speed unit
        if section_match
            || matches_query(
                query,
                &[
                    tr("networkSpeedUnit"),
                    tr("networkSpeedUnitHelp"),
                    "MB/s",
                    "Mbps",
                ],
            )
        {
            let seg = segmented_control(
                "settings-net-speed-unit",
                s.network_speed_unit,
                vec![
                    (
                        NetworkSpeedUnit::BytesPerSecond,
                        None,
                        tr("networkUnitBytes"),
                    ),
                    (NetworkSpeedUnit::BitsPerSecond, None, tr("networkUnitBits")),
                ],
                cx,
                |this, unit, _, cx| {
                    this.commit_settings_number_input(cx);
                    this.close_settings_anchored_overlay();
                    this.apply_unit_settings(this.app_settings.byte_unit, unit, cx);
                },
            );
            cards.push(
                settings_card(
                    "arrows_up_down",
                    tr("networkSpeedUnit"),
                    Some(tr("networkSpeedUnitHelp").into()),
                    seg.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 6. Record history toggle
        if section_match || matches_query(query, &[tr("recordHistory"), tr("recordHistoryHelp")]) {
            let toggle = toggle_switch("settings-record-history", h.enabled).on_click(cx.listener(
                |this, _, _, cx| {
                    this.commit_settings_number_input(cx);
                    this.close_settings_anchored_overlay();
                    this.apply_history_settings_update(|hs| hs.enabled = !hs.enabled, false, cx);
                },
            ));
            cards.push(
                settings_card(
                    "history_clock",
                    tr("recordHistory"),
                    Some(tr("recordHistoryHelp").into()),
                    toggle.into_any_element(),
                )
                .into_any_element(),
            );
        }

        let daily_bytes = estimate_daily_bytes(h, self.current_hardware_counts());

        // 7. Recorded content card
        if section_match
            || matches_query(
                query,
                &[
                    tr("recordedContent"),
                    tr("recordedContentHelp"),
                    tr("recSystemReadings"),
                    tr("recProcessor"),
                    tr("recSensors"),
                    tr("recMemoryDetails"),
                    tr("recSystemCounts"),
                    tr("recPerDisk"),
                    tr("recPerNic"),
                    tr("recPerGpu"),
                    tr("recBatteryDetails"),
                    tr("recProcessDiskIo"),
                    tr("recProcessGpuCounts"),
                    tr("processesPerFrame"),
                ],
            )
        {
            let grid_row = |left: gpui::Stateful<gpui::Div>, right: gpui::Stateful<gpui::Div>| {
                horizontal()
                    .items_start()
                    .gap(spx(16.))
                    .child(left)
                    .child(right)
            };

            let r1 = grid_row(
                record_content_checkbox(
                    "rec-system-readings",
                    tr("recSystemReadings"),
                    tr("recSystemReadingsDesc"),
                    Some((tr("recAlwaysRecorded"), false)),
                    true,
                    true,
                    |_, _, _, _| {},
                    cx,
                ),
                record_content_checkbox(
                    "rec-processor",
                    tr("recProcessor"),
                    tr("recProcessorDesc"),
                    None,
                    h.processor_details,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.processor_details = !hs.processor_details,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
            );
            let r2 = grid_row(
                record_content_checkbox(
                    "rec-sensors",
                    tr("recSensors"),
                    tr("recSensorsDesc"),
                    Some((tr("recPrivilegedBadge"), true)),
                    h.sensors,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.sensors = !hs.sensors,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
                record_content_checkbox(
                    "rec-memory-details",
                    tr("recMemoryDetails"),
                    tr("recMemoryDetailsDesc"),
                    None,
                    h.memory_details,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.memory_details = !hs.memory_details,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
            );
            let r3 = grid_row(
                record_content_checkbox(
                    "rec-system-counts",
                    tr("recSystemCounts"),
                    tr("recSystemCountsDesc"),
                    None,
                    h.system_counts,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.system_counts = !hs.system_counts,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
                record_content_checkbox(
                    "rec-per-disk",
                    tr("recPerDisk"),
                    tr("recPerDiskDesc"),
                    None,
                    h.per_disk,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.per_disk = !hs.per_disk,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
            );
            let r4 = grid_row(
                record_content_checkbox(
                    "rec-per-nic",
                    tr("recPerNic"),
                    tr("recPerNicDesc"),
                    None,
                    h.per_nic,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.per_nic = !hs.per_nic,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
                record_content_checkbox(
                    "rec-per-gpu",
                    tr("recPerGpu"),
                    tr("recPerGpuDesc"),
                    None,
                    h.per_gpu,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.per_gpu = !hs.per_gpu,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
            );
            let r5 = grid_row(
                record_content_checkbox(
                    "rec-battery-details",
                    tr("recBatteryDetails"),
                    tr("recBatteryDetailsDesc"),
                    None,
                    h.battery_details,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.battery_details = !hs.battery_details,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
                record_content_checkbox(
                    "rec-process-disk-io",
                    tr("recProcessDiskIo"),
                    tr("recProcessDiskIoDesc"),
                    None,
                    h.process_disk_io,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.process_disk_io = !hs.process_disk_io,
                            false,
                            cx,
                        );
                    },
                    cx,
                ),
            );
            let r6 = horizontal()
                .items_start()
                .gap(spx(16.))
                .child(record_content_checkbox(
                    "rec-process-gpu-counts",
                    tr("recProcessGpuCounts"),
                    tr("recProcessGpuCountsDesc"),
                    None,
                    h.process_gpu_and_counts,
                    false,
                    |this, _, _, cx| {
                        this.close_settings_anchored_overlay();
                        this.apply_history_settings_update(
                            |hs| hs.process_gpu_and_counts = !hs.process_gpu_and_counts,
                            false,
                            cx,
                        );
                    },
                    cx,
                ))
                .child(div().flex_1().min_w_0());

            let proc_open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::HistoryMaxProcessesMenu { .. })
            );
            let proc_bounds = Rc::new(Cell::new(Bounds::default()));
            let proc_bounds_click = proc_bounds.clone();
            let proc_trigger = dropdown_trigger(
                "settings-history-max-procs",
                format_max_processes_option(h.max_processes_per_frame),
                proc_open,
                156.,
                "chevron_down",
                proc_bounds,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::HistoryMaxProcessesMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::HistoryMaxProcessesMenu {
                        bounds: proc_bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));

            let estimate_text = tr("dailyEstimate")
                .replace("{size}", &crate::units::format_bytes(daily_bytes as f64));

            let content_card = column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(10.))
                .when(!h.enabled, |d| d.opacity(0.65))
                .child(
                    horizontal()
                        .items_start()
                        .gap(spx(12.))
                        .child(
                            div()
                                .pt(spx(2.))
                                .child(glyph_colored("layers", 19. * scale, p.ink)),
                        )
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(4.))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .text_color(rgb(p.ink))
                                        .child(tr("recordedContent")),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(12.))
                                        .text_color(rgb(p.muted))
                                        .child(tr("recordedContentHelp")),
                                ),
                        ),
                )
                .child(
                    column()
                        .pl(spx(31.))
                        .gap(spx(6.))
                        .child(r1)
                        .child(r2)
                        .child(r3)
                        .child(r4)
                        .child(r5)
                        .child(r6),
                )
                .child(
                    horizontal()
                        .pl(spx(31.))
                        .pt(spx(6.))
                        .gap(spx(12.))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(3.))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .text_color(rgb(p.ink))
                                        .child(tr("processesPerFrame")),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(12.))
                                        .text_color(rgb(p.muted))
                                        .child(tr("processesPerFrameHelp")),
                                ),
                        )
                        .child(proc_trigger),
                )
                .child(
                    div()
                        .pl(spx(31.))
                        .pt(spx(2.))
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(estimate_text),
                );
            cards.push(content_card.into_any_element());
        }

        // 8. Retention limits
        if section_match
            || matches_query(
                query,
                &[
                    tr("retentionLimits"),
                    tr("retentionLimitsHelp"),
                    tr("retentionTimeLabel"),
                    tr("retentionSpaceLabel"),
                ],
            )
        {
            let days_open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::HistoryRetentionDaysMenu { .. })
            );
            let days_bounds = Rc::new(Cell::new(Bounds::default()));
            let days_bounds_click = days_bounds.clone();
            let days_trigger = dropdown_trigger(
                "settings-history-retention-days",
                format_retention_days_option(h.retention_days),
                days_open,
                92.,
                "chevron_down",
                days_bounds,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::HistoryRetentionDaysMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::HistoryRetentionDaysMenu {
                        bounds: days_bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));

            let space_open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::HistoryRetentionSpaceMenu { .. })
            );
            let space_bounds = Rc::new(Cell::new(Bounds::default()));
            let space_bounds_click = space_bounds.clone();
            let space_trigger = dropdown_trigger(
                "settings-history-retention-space",
                format_retention_space_option(h.retention_max_mb),
                space_open,
                104.,
                "chevron_down",
                space_bounds,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::HistoryRetentionSpaceMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::HistoryRetentionSpaceMenu {
                        bounds: space_bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));

            let retention_est = match estimate_retention(h, daily_bytes) {
                RetentionEstimate::TimeLimited {
                    days,
                    estimated_bytes,
                } => tr("retentionEstTimeLimited")
                    .replace("{days}", &days.to_string())
                    .replace(
                        "{size}",
                        &crate::units::format_bytes(estimated_bytes as f64),
                    ),
                RetentionEstimate::SpaceLimited { days, max_bytes } => {
                    tr("retentionEstSpaceLimited")
                        .replace("{days}", &days.to_string())
                        .replace("{size}", &crate::units::format_bytes(max_bytes as f64))
                }
                RetentionEstimate::Unlimited { daily_bytes } => tr("retentionEstUnlimited")
                    .replace("{size}", &crate::units::format_bytes(daily_bytes as f64)),
            };

            let retention_card = horizontal()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(12.))
                .child(glyph_colored("calendar", 19. * scale, p.ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(4.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("retentionLimits")),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr("retentionLimitsHelp")),
                        )
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(retention_est),
                        ),
                )
                .child(
                    horizontal()
                        .flex_shrink_0()
                        .gap(spx(8.))
                        .child(
                            div()
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr("retentionTimeLabel")),
                        )
                        .child(days_trigger)
                        .child(
                            div()
                                .ml(spx(4.))
                                .text_size(fpx(12.))
                                .text_color(rgb(p.muted))
                                .child(tr("retentionSpaceLabel")),
                        )
                        .child(space_trigger),
                );
            cards.push(retention_card.into_any_element());
        }

        // 9. Older records precision (rollup)
        if section_match
            || matches_query(
                query,
                &[tr("olderRecordsPrecision"), tr("olderRecordsPrecisionHelp")],
            )
        {
            let open = matches!(
                self.settings_ui.overlay,
                Some(SettingsOverlay::HistoryRollupMenu { .. })
            );
            let bounds_cell = Rc::new(Cell::new(Bounds::default()));
            let bounds_click = bounds_cell.clone();
            let trigger = dropdown_trigger(
                "settings-history-rollup",
                format_rollup_option(h.rollup_after_days),
                open,
                182.,
                "chevron_down",
                bounds_cell,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_settings_number_input(cx);
                this.blur_settings_search();
                if matches!(
                    this.settings_ui.overlay,
                    Some(SettingsOverlay::HistoryRollupMenu { .. })
                ) {
                    this.settings_ui.overlay = None;
                } else {
                    this.settings_ui.overlay = Some(SettingsOverlay::HistoryRollupMenu {
                        bounds: bounds_click.get(),
                        viewport: window.viewport_size(),
                    });
                }
                cx.notify();
            }));
            cards.push(
                settings_card(
                    "chart_line",
                    tr("olderRecordsPrecision"),
                    Some(tr("olderRecordsPrecisionHelp").into()),
                    trigger.into_any_element(),
                )
                .into_any_element(),
            );
        }

        // 10. Storage location
        if section_match
            || matches_query(
                query,
                &[
                    tr("storageLocation"),
                    tr("storageOpen"),
                    tr("storageChange"),
                ],
            )
        {
            let is_default = h.storage_dir.is_none();
            let resolved_path = resolve_directory(h.storage_dir.as_deref())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| "—".into());
            let busy = self.settings_ui.history_busy;

            let mut buttons =
                horizontal()
                    .flex_shrink_0()
                    .gap(spx(8.))
                    .child(
                        action_button(
                            "settings-history-open",
                            tr("storageOpen"),
                            busy,
                            Some("folder"),
                        )
                        .when(!busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.open_history_storage_dir(cx);
                            }))
                        }),
                    )
                    .child(
                        action_button("settings-history-change", tr("storageChange"), busy, None)
                            .when(!busy, |d| {
                                d.on_click(cx.listener(|this, _, _, cx| {
                                    this.start_change_history_dir(cx);
                                }))
                            }),
                    );
            if !is_default {
                buttons = buttons.child(
                    action_button(
                        "settings-history-reset-dir",
                        tr("restoreDefault"),
                        busy,
                        None,
                    )
                    .when(!busy, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.reset_history_storage_dir(cx);
                        }))
                    }),
                );
            }

            let location_card = horizontal()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(12.))
                .child(glyph_colored("folder", 19. * scale, p.ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(spx(4.))
                        .child(
                            div()
                                .text_size(fpx(13.))
                                .text_color(rgb(p.ink))
                                .child(tr("storageLocation")),
                        )
                        .child(
                            horizontal()
                                .min_w_0()
                                .gap(spx(6.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(theme::mono_font())
                                        .text_size(fpx(12.))
                                        .text_color(rgb(p.ink))
                                        .child(resolved_path),
                                )
                                .when(is_default, |d| {
                                    d.child(
                                        div()
                                            .flex_shrink_0()
                                            .text_size(fpx(12.))
                                            .text_color(rgb(p.muted))
                                            .child(tr("storageLocationDefaultTag")),
                                    )
                                }),
                        ),
                )
                .child(buttons);
            cards.push(location_card.into_any_element());
        }

        // 11. Saved history stats & clear
        if section_match || matches_query(query, &[tr("savedHistory"), tr("savedHistoryClear")]) {
            let stats = self.settings_ui.history_stats.clone();
            let loading = self.settings_ui.history_stats_loading && stats.is_none();
            let busy = self.settings_ui.history_busy;
            let total_bytes = stats.as_ref().map_or(0, |st| st.total_bytes);
            let sys_bytes = stats.as_ref().map_or(0, |st| st.system_bytes);
            let proc_bytes = stats.as_ref().map_or(0, |st| st.process_bytes);
            let obs_count = stats.as_ref().map_or(0, |st| st.observation_count);
            let obs_bytes = stats.as_ref().map_or(0, |st| st.observation_bytes);

            let summary = if busy {
                tr("savedHistoryClearing").to_owned()
            } else if loading {
                tr("savedHistoryScanning").to_owned()
            } else if total_bytes == 0 {
                tr("savedHistoryEmpty").to_owned()
            } else if let Some(earliest) = stats.as_ref().and_then(|st| st.earliest_ms) {
                tr("savedHistorySummary")
                    .replace("{size}", &crate::units::format_bytes(total_bytes as f64))
                    .replace("{time}", &format_earliest_time(earliest))
            } else {
                tr("savedHistorySizeOnly")
                    .replace("{size}", &crate::units::format_bytes(total_bytes as f64))
            };

            let can_clear = !busy && total_bytes > 0;
            let clear_btn = action_button(
                "settings-history-clear",
                tr("savedHistoryClear"),
                !can_clear,
                Some("trash"),
            )
            .when(can_clear, |d| {
                d.on_click(cx.listener(|this, _, _, cx| {
                    this.close_settings_anchored_overlay();
                    this.settings_ui.clear_history_modal = true;
                    cx.notify();
                }))
            });

            // Stacked usage bar (width proportional against total or quota cap, with clean floor)
            let bar_cap = h
                .retention_max_mb
                .map(|mb| mb.saturating_mul(1024 * 1024))
                .filter(|&cap| cap > 0)
                .map(|cap| cap.max(total_bytes))
                .unwrap_or_else(|| total_bytes.max(1));
            // When total usage is a tiny fraction of a large quota (e.g. 682 KB / 2 GB),
            // render the bar across a visible 50% fill split proportionally by breakdown
            // so the color breakdown remains legible (matching the reference screenshot).
            let display_ratio = if total_bytes == 0 {
                0.0_f32
            } else {
                let raw = (total_bytes as f64 / bar_cap as f64) as f32;
                raw.clamp(0.42, 1.0)
            };
            let (sys_frac, proc_frac, obs_frac) = if total_bytes == 0 {
                (0.0_f32, 0.0_f32, 0.0_f32)
            } else {
                let tot = total_bytes as f32;
                (
                    (sys_bytes as f32 / tot) * display_ratio,
                    (proc_bytes as f32 / tot) * display_ratio,
                    (obs_bytes as f32 / tot) * display_ratio,
                )
            };

            let swatch = |color: u32, text: String| {
                horizontal()
                    .gap(spx(6.))
                    .child(div().size(spx(8.)).rounded(px(2.)).bg(rgb(color)))
                    .child(
                        div()
                            .text_size(fpx(11.5))
                            .text_color(rgb(p.muted))
                            .child(text),
                    )
            };

            let saved_card = column()
                .bg(rgb(p.panel))
                .border_1()
                .border_color(rgb(p.edge))
                .rounded_lg()
                .p(spx(12.))
                .gap(spx(10.))
                .child(
                    horizontal()
                        .gap(spx(12.))
                        .child(glyph_colored("database", 19. * scale, p.ink))
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .gap(spx(4.))
                                .child(
                                    div()
                                        .text_size(fpx(13.))
                                        .text_color(rgb(p.ink))
                                        .child(tr("savedHistory")),
                                )
                                .child(
                                    div()
                                        .text_size(fpx(12.))
                                        .text_color(rgb(p.muted))
                                        .child(summary),
                                ),
                        )
                        .child(clear_btn),
                )
                .child(
                    column()
                        .pl(spx(31.))
                        .gap(spx(8.))
                        .child(
                            horizontal()
                                .w_full()
                                .h(spx(6.))
                                .rounded_full()
                                .overflow_hidden()
                                .bg(rgb(p.surface_muted))
                                .when(sys_frac > 0.0, |d| {
                                    d.child(
                                        div().h_full().w(gpui::relative(sys_frac)).bg(rgb(p.blue)),
                                    )
                                })
                                .when(proc_frac > 0.0, |d| {
                                    d.child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(proc_frac))
                                            .bg(rgb(p.colors[1])),
                                    )
                                })
                                .when(obs_frac > 0.0, |d| {
                                    d.child(
                                        div().h_full().w(gpui::relative(obs_frac)).bg(rgb(p.amber)),
                                    )
                                }),
                        )
                        .child(
                            horizontal()
                                .gap(spx(16.))
                                .flex_wrap()
                                .child(swatch(
                                    p.blue,
                                    tr("savedHistoryLegendSystem").replace(
                                        "{size}",
                                        &crate::units::format_bytes(sys_bytes as f64),
                                    ),
                                ))
                                .child(swatch(
                                    p.colors[1],
                                    tr("savedHistoryLegendProcess").replace(
                                        "{size}",
                                        &crate::units::format_bytes(proc_bytes as f64),
                                    ),
                                ))
                                .child(swatch(
                                    p.amber,
                                    tr("savedHistoryLegendWatch")
                                        .replace("{count}", &obs_count.to_string()),
                                )),
                        ),
                );
            cards.push(saved_card.into_any_element());
        }

        cards
    }

    pub(super) fn data_history_overlay(
        &self,
        overlay: &SettingsOverlay,
        viewport: gpui::Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        match *overlay {
            SettingsOverlay::RefreshIntervalMenu { bounds, .. } => {
                let current = self.interval_ms;
                let items = REFRESH_INTERVAL_MS_OPTIONS
                    .into_iter()
                    .map(|ms| {
                        (
                            ms,
                            SharedString::from(format_every_seconds(ms)),
                            current == ms,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-refresh-rate-menu",
                    bounds,
                    viewport,
                    128.,
                    None,
                    items,
                    cx,
                    |this, ms, _, cx| {
                        this.settings_ui.overlay = None;
                        this.set_refresh_interval_ms(ms, true, cx);
                    },
                ))
            }
            SettingsOverlay::MinimizedRefreshMenu { bounds, .. } => {
                let current = self.app_settings.minimized_refresh_seconds;
                let items = MINIMIZED_REFRESH_SECONDS_OPTIONS
                    .into_iter()
                    .map(|sec| {
                        (
                            sec,
                            SharedString::from(format_every_seconds(sec * 1000)),
                            current == sec,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-minimized-refresh-menu",
                    bounds,
                    viewport,
                    128.,
                    None,
                    items,
                    cx,
                    |this, sec, _, cx| {
                        this.settings_ui.overlay = None;
                        if this.app_settings.minimized_refresh_seconds != sec
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.minimized_refresh_seconds = sec;
                            this.save_app_settings(next);
                        }
                        cx.notify();
                    },
                ))
            }
            SettingsOverlay::HideReleaseMemoryMenu { bounds, .. } => {
                let current = self.app_settings.hide_release_memory_minutes;
                let items = HIDE_RELEASE_MEMORY_MINUTES_OPTIONS
                    .into_iter()
                    .map(|mins| {
                        (
                            mins,
                            SharedString::from(format_release_memory_option(mins)),
                            current == mins,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-release-memory-menu",
                    bounds,
                    viewport,
                    128.,
                    None,
                    items,
                    cx,
                    |this, mins, _, cx| {
                        this.settings_ui.overlay = None;
                        if this.app_settings.hide_release_memory_minutes != mins
                            || this.settings_ui.error == Some("saveError")
                        {
                            let mut next = this.app_settings.clone();
                            next.hide_release_memory_minutes = mins;
                            this.save_app_settings(next);
                        }
                        cx.notify();
                    },
                ))
            }
            SettingsOverlay::ByteUnitMenu { bounds, .. } => {
                let current = self.app_settings.byte_unit;
                let items = ByteUnitStyle::ALL
                    .into_iter()
                    .map(|style| {
                        (
                            style,
                            SharedString::from(byte_unit_label(style)),
                            current == style,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-byte-unit-menu",
                    bounds,
                    viewport,
                    240.,
                    None,
                    items,
                    cx,
                    |this, style, _, cx| {
                        this.settings_ui.overlay = None;
                        this.apply_unit_settings(style, this.app_settings.network_speed_unit, cx);
                    },
                ))
            }
            SettingsOverlay::HistoryMaxProcessesMenu { bounds, .. } => {
                let current = self.app_settings.history.max_processes_per_frame;
                let items = HISTORY_MAX_PROCESSES_OPTIONS
                    .into_iter()
                    .map(|opt| {
                        (
                            opt,
                            SharedString::from(format_max_processes_option(opt)),
                            current == opt,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-history-max-procs-menu",
                    bounds,
                    viewport,
                    168.,
                    None,
                    items,
                    cx,
                    |this, opt, _, cx| {
                        this.settings_ui.overlay = None;
                        this.apply_history_settings_update(
                            |hs| hs.max_processes_per_frame = opt,
                            false,
                            cx,
                        );
                    },
                ))
            }
            SettingsOverlay::HistoryRetentionDaysMenu { bounds, .. } => {
                let current = self.app_settings.history.retention_days;
                let items = HISTORY_RETENTION_DAYS_OPTIONS
                    .into_iter()
                    .map(|opt| {
                        (
                            opt,
                            SharedString::from(format_retention_days_option(opt)),
                            current == opt,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-history-retention-days-menu",
                    bounds,
                    viewport,
                    112.,
                    None,
                    items,
                    cx,
                    |this, opt, _, cx| {
                        this.settings_ui.overlay = None;
                        this.apply_history_settings_update(|hs| hs.retention_days = opt, true, cx);
                    },
                ))
            }
            SettingsOverlay::HistoryRetentionSpaceMenu { bounds, .. } => {
                let current = self.app_settings.history.retention_max_mb;
                let items = HISTORY_RETENTION_MAX_MB_OPTIONS
                    .into_iter()
                    .map(|opt| {
                        (
                            opt,
                            SharedString::from(format_retention_space_option(opt)),
                            current == opt,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-history-retention-space-menu",
                    bounds,
                    viewport,
                    118.,
                    None,
                    items,
                    cx,
                    |this, opt, _, cx| {
                        this.settings_ui.overlay = None;
                        this.apply_history_settings_update(
                            |hs| hs.retention_max_mb = opt,
                            true,
                            cx,
                        );
                    },
                ))
            }
            SettingsOverlay::HistoryRollupMenu { bounds, .. } => {
                let current = self.app_settings.history.rollup_after_days;
                let items = HISTORY_ROLLUP_DAYS_OPTIONS
                    .into_iter()
                    .map(|opt| {
                        (
                            opt,
                            SharedString::from(format_rollup_option(opt)),
                            current == opt,
                        )
                    })
                    .collect();
                Some(self.settings_dropdown_menu(
                    "settings-history-rollup-menu",
                    bounds,
                    viewport,
                    192.,
                    None,
                    items,
                    cx,
                    |this, opt, _, cx| {
                        this.settings_ui.overlay = None;
                        this.apply_history_settings_update(
                            |hs| hs.rollup_after_days = opt,
                            true,
                            cx,
                        );
                    },
                ))
            }
            _ => None,
        }
    }

    pub(super) fn clear_history_modal_overlay(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = palette();
        div()
            .id("settings-clear-history-backdrop")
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
                    this.settings_ui.clear_history_modal = false;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("settings-clear-history-modal")
                    .w(spx(420.))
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
                            .child(tr("clearHistoryModalTitle")),
                    )
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .text_color(rgb(p.muted))
                            .child(tr("clearHistoryModalDesc")),
                    )
                    .child(
                        horizontal()
                            .justify_end()
                            .gap(spx(8.))
                            .pt(spx(4.))
                            .child(
                                action_button(
                                    "settings-clear-history-cancel",
                                    tr("cancel"),
                                    false,
                                    None,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.settings_ui.clear_history_modal = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                div()
                                    .id("settings-clear-history-confirm")
                                    .px(spx(14.))
                                    .h(spx(30.))
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(rgb(p.red))
                                    .text_color(rgb(p.on_accent))
                                    .cursor_pointer()
                                    .hover(|h| h.opacity(0.9))
                                    .text_size(fpx(12.))
                                    .child(tr("clearHistoryConfirm"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_clear_history(cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}
