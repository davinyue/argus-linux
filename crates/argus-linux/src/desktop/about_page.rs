mod onboarding;

use super::settings_page::{self, ReleaseNotesModalState, UpdatePhase, action_button};
use super::surface::glyph_colored;
use super::theme::{fpx, mono_font, palette, spx, ui_scale};
use super::*;
use crate::about::{
    DISCUSSIONS_URL, DOWNLOAD_URL, DiagnosticsInput, GUIDE_URL, HOMEPAGE_URL, ISSUES_URL,
    LICENSE_TEXT, PRIVACY_URL, RELEASES_URL, REPO_URL, SystemEnvInfo, THIRD_PARTY_NOTICES_TEXT,
    build_diagnostics_report, license_lines, third_party_notice_lines, tr,
};
use crate::privileged::ServiceState;
use gpui::{ClipboardItem, FontWeight, MouseButton, SharedString, uniform_list};
use std::sync::{Arc, Mutex};

const GITHUB_OCTOCAT_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path fill="black" d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z"/></svg>"#;

const DOC_WRAP_MIN_CHARS: usize = 36;
const DOC_WRAP_MAX_CHARS: usize = 120;

type WrappedDocCache = Option<(AboutDocKind, usize, Arc<Vec<&'static str>>)>;
static WRAPPED_DOC_CACHE: Mutex<WrappedDocCache> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AboutDocKind {
    License,
    ThirdParty,
}

#[derive(Clone, Debug)]
pub(super) struct AboutDocModal {
    pub(super) kind: AboutDocKind,
    pub(super) scroll: gpui::UniformListScrollHandle,
}

impl AboutDocModal {
    fn new(kind: AboutDocKind) -> Self {
        Self {
            kind,
            scroll: gpui::UniformListScrollHandle::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct AboutUi {
    pub(super) scroll: gpui::ScrollHandle,
    pub(super) doc_modal: Option<AboutDocModal>,
    pub(super) onboarding: Option<onboarding::OnboardingModal>,
    pub(super) manual_check_pending: bool,
}

impl AboutUi {
    pub(super) fn has_modal(&self) -> bool {
        self.doc_modal.is_some() || self.onboarding.is_some()
    }

    pub(super) fn clear_transient(&mut self) {
        self.doc_modal = None;
        self.onboarding = None;
    }
}

fn github_octocat_svg(size: f32, color: u32) -> gpui::Svg {
    gpui::svg()
        .size(px(size))
        .data(GITHUB_OCTOCAT_SVG)
        .text_color(rgb(color))
}

/// Splits static legal document lines into display slices so fixed-height `uniform_list`
/// rows never overflow or vertically overlap.
fn wrap_static_lines(raw: &'static [&'static str], max_chars: usize) -> Vec<&'static str> {
    let mut out = Vec::with_capacity(raw.len());
    for &line in raw {
        if line.chars().count() <= max_chars {
            out.push(line);
            continue;
        }
        let mut rest = line;
        while !rest.is_empty() {
            if rest.chars().count() <= max_chars {
                out.push(rest);
                break;
            }
            let mut split_at = rest.len();
            let mut last_break = None;
            for (idx, (byte, ch)) in rest.char_indices().enumerate() {
                if idx >= max_chars {
                    split_at = last_break.unwrap_or(byte);
                    break;
                }
                if ch == ' ' || ch == ',' {
                    last_break = Some(byte + ch.len_utf8());
                }
            }
            if split_at == 0 {
                split_at = rest
                    .char_indices()
                    .nth(max_chars)
                    .map_or(rest.len(), |(b, _)| b);
            }
            let (head, tail) = rest.split_at(split_at);
            out.push(head.trim_end());
            rest = tail.trim_start();
        }
    }
    out
}

fn wrapped_doc_lines(kind: AboutDocKind, max_chars: usize) -> Arc<Vec<&'static str>> {
    let clamped = max_chars.clamp(DOC_WRAP_MIN_CHARS, DOC_WRAP_MAX_CHARS);
    if let Ok(cache) = WRAPPED_DOC_CACHE.lock()
        && let Some((cached_kind, cached_chars, ref lines)) = *cache
        && cached_kind == kind
        && cached_chars == clamped
    {
        return lines.clone();
    }
    let raw = match kind {
        AboutDocKind::License => license_lines(),
        AboutDocKind::ThirdParty => third_party_notice_lines(),
    };
    let wrapped = Arc::new(wrap_static_lines(raw, clamped));
    if let Ok(mut cache) = WRAPPED_DOC_CACHE.lock() {
        *cache = Some((kind, clamped, wrapped.clone()));
    }
    wrapped
}

fn doc_raw_line_count(kind: AboutDocKind) -> usize {
    match kind {
        AboutDocKind::License => license_lines().len(),
        AboutDocKind::ThirdParty => third_party_notice_lines().len(),
    }
}

fn doc_full_text(kind: AboutDocKind) -> &'static str {
    match kind {
        AboutDocKind::License => LICENSE_TEXT,
        AboutDocKind::ThirdParty => THIRD_PARTY_NOTICES_TEXT,
    }
}

fn inline_link(
    id: &'static str,
    icon: &'static str,
    label_key: &'static str,
    url: &'static str,
    cx: &mut Context<Monitor>,
) -> gpui::Stateful<gpui::Div> {
    let p = palette();
    let scale = ui_scale();
    horizontal()
        .id(id)
        .px(spx(6.))
        .py(spx(4.))
        .rounded_md()
        .gap(spx(5.))
        .items_center()
        .cursor_pointer()
        .hover(move |h| h.bg(rgb(p.surface_hover)))
        .text_size(fpx(12.))
        .text_color(rgb(p.ink))
        .child(glyph_colored(icon, 13. * scale, p.muted))
        .child(tr(label_key))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_about_url(url, cx);
        }))
}

fn support_card(
    icon: &'static str,
    title_key: &'static str,
    help_key: &'static str,
    button_el: gpui::AnyElement,
) -> gpui::Div {
    let p = palette();
    let scale = ui_scale();
    horizontal()
        .bg(rgb(p.panel))
        .border_1()
        .border_color(rgb(p.edge))
        .rounded_lg()
        .p(spx(14.))
        .gap(spx(12.))
        .items_center()
        .child(glyph_colored(icon, 19. * scale, p.ink))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(spx(3.))
                .child(
                    div()
                        .text_size(fpx(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(p.ink))
                        .child(tr(title_key)),
                )
                .child(
                    div()
                        .text_size(fpx(12.))
                        .text_color(rgb(p.muted))
                        .child(tr(help_key)),
                ),
        )
        .child(button_el)
}

impl Monitor {
    fn open_about_url(&mut self, url: &'static str, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::updater::open_external_url(url) })
                .await;
            if let Err(err) = res {
                crate::logging::warn("about", &format!("failed to open external URL: {err}"));
                let _ = view.update(cx, |this, cx| {
                    this.show_toast(tr("openLinkFailed").replace("{error}", &err), true, cx);
                });
            }
        })
        .detach();
    }

    fn copy_diagnostics_report(&mut self, cx: &mut Context<Self>) {
        let privileged_service_state = match self
            .settings_ui
            .permissions
            .as_ref()
            .map(|p| p.privileged.state)
        {
            Some(ServiceState::Connected) => "connected",
            Some(ServiceState::ConnectedReadOnly) => "connected_read_only",
            Some(ServiceState::NeedsUpdate) => "needs_update",
            Some(ServiceState::InstalledStopped) => "installed_stopped",
            Some(ServiceState::NotInstalled) => "not_installed",
            Some(ServiceState::Unavailable) => "unavailable",
            None => "unknown",
        };
        let input = DiagnosticsInput {
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            is_root: self.is_root,
            privileged_service_state: privileged_service_state.to_owned(),
            env: SystemEnvInfo::collect(),
            cpu_model: self.sample.hw.cpu.clone(),
            cpu_cores: self.sample.hw.cores,
            cpu_logical: self.sample.hw.logical,
            memory_total_kib: self.sample.capacity,
            gpu_names: self.sample.hw.gpus.iter().map(|g| g.name.clone()).collect(),
            tray_enabled: self.component_settings.tray,
            tray_active: self.tray.is_active(),
            keep_running: self.component_settings.keep_running,
            desktop_monitor_enabled: self.component_settings.desktop,
            taskbar_monitor_enabled: self.component_settings.taskbar.enabled,
            settings: self.app_settings.clone(),
        };
        let report = build_diagnostics_report(&input);
        cx.write_to_clipboard(ClipboardItem::new_string(report));
        crate::logging::info("about", "copied diagnostics summary to clipboard");
        self.show_toast(tr("diagnosticsCopied").to_owned(), false, cx);
    }

    fn open_log_folder_from_about(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async { crate::logging::open_log_dir() })
                .await;
            if let Err(err) = res {
                crate::logging::warn("about", &format!("failed to open log dir: {err}"));
                let _ = view.update(cx, |this, cx| {
                    this.show_toast(tr("openLogFolderFailed").replace("{error}", &err), true, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn about_page(&self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let p = palette();
        let scale = ui_scale();
        let update_state = &self.settings_ui.update_state;
        let update_busy = update_state.is_busy();

        let version_line = tr("versionChannel")
            .replace("{version}", env!("CARGO_PKG_VERSION"))
            .replace(
                "{channel}",
                settings_page::channel_label(self.app_settings.update.channel),
            );
        let privilege_line = if self.is_root {
            tr("runningAsRoot")
        } else if self
            .settings_ui
            .permissions
            .as_ref()
            .is_some_and(|perm| perm.privileged.state == ServiceState::Connected)
        {
            tr("runningAsStandardWithService")
        } else {
            tr("runningAsStandard")
        };

        let hero_btn = |id: &'static str,
                        label_text: &'static str,
                        icon: Option<&'static str>,
                        disabled: bool| {
            let fg = if disabled { p.disabled } else { p.ink };
            let mut btn = horizontal()
                .id(id)
                .min_w(spx(116.))
                .w_full()
                .min_h(spx(30.))
                .px(spx(12.))
                .py(spx(4.))
                .rounded_md()
                .bg(rgb(p.card))
                .border_1()
                .border_color(rgb(p.edge_strong))
                .justify_center()
                .items_center()
                .gap(spx(6.))
                .whitespace_nowrap()
                .text_size(fpx(12.))
                .text_color(rgb(fg));
            if disabled {
                btn = btn.opacity(0.6);
            } else {
                btn = btn
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(p.surface_hover)));
            }
            if let Some(icon_id) = icon {
                btn = btn.child(glyph_colored(icon_id, 13. * scale, fg));
            }
            btn.child(label_text)
        };

        let whats_new_btn = hero_btn("about-whats-new", tr("whatsNew"), None, false).on_click(
            cx.listener(|this, _, _, cx| {
                this.open_current_release_notes(cx);
            }),
        );

        let check_updates_btn = hero_btn(
            "about-check-updates",
            if update_state.phase == UpdatePhase::Checking {
                tr("checkingUpdates")
            } else {
                tr("checkUpdates")
            },
            Some("refresh"),
            update_busy,
        )
        .when(!update_busy, |d| {
            d.on_click(cx.listener(|this, _, _, cx| {
                this.about_ui.manual_check_pending = true;
                this.start_update_check(false, cx);
            }))
        });

        let quit_btn = hero_btn("about-quit", tr("quitArgus"), None, false).on_click(cx.listener(
            |this, _, _, cx| {
                this.quit_argus(cx);
            },
        ));

        let update_status_row = if update_state.available.is_some()
            || update_state.downloaded.is_some()
            || update_state.notice.is_some()
            || update_state.error.is_some()
            || matches!(
                update_state.phase,
                UpdatePhase::Downloading | UpdatePhase::Installing | UpdatePhase::Restarting
            ) {
            let (status_text, is_err): (String, bool) = match update_state.phase {
                UpdatePhase::Downloading => {
                    (crate::settings::tr("updateDownloading").to_owned(), false)
                }
                UpdatePhase::Installing => (
                    crate::settings::tr("updateInstallingHint").to_owned(),
                    false,
                ),
                UpdatePhase::Restarting => {
                    (crate::settings::tr("updateRestarting").to_owned(), false)
                }
                UpdatePhase::Idle | UpdatePhase::Checking => {
                    if let Some(ref err) = update_state.error {
                        (
                            crate::settings::tr("updateErrorDetail").replace("{error}", err),
                            true,
                        )
                    } else if let Some(ref notice) = update_state.notice {
                        (notice.clone(), false)
                    } else if let Some(ref dl) = update_state.downloaded
                        && (!dl.supports_auto_install || !dl.verified)
                    {
                        let msg = if dl.verified {
                            crate::settings::tr("updateDownloadedVerified")
                        } else {
                            crate::settings::tr("updateDownloadedSaved")
                        };
                        (msg.replace("{path}", &dl.path.to_string_lossy()), false)
                    } else if let Some(ref rel) = update_state.available {
                        (
                            crate::settings::tr("updateAvailableTitle")
                                .replace("{version}", &rel.version),
                            false,
                        )
                    } else {
                        (String::new(), false)
                    }
                }
            };

            let mut actions = horizontal().flex_shrink_0().gap(spx(8.)).items_center();
            if let Some(ref rel) = update_state.available {
                let auto_install = crate::updater::supports_deb_auto_install(rel);
                let matching_dl = update_state
                    .downloaded
                    .as_ref()
                    .filter(|dl| dl.version == rel.version);
                let manual_only_downloaded =
                    matching_dl.is_some_and(|dl| !dl.supports_auto_install || !dl.verified);

                if !manual_only_downloaded {
                    let rel_for_notes = rel.clone();
                    actions = actions.child(
                        action_button(
                            "about-update-view-notes",
                            crate::settings::tr("updateViewNewNotes"),
                            update_state.phase == UpdatePhase::Restarting,
                            None,
                        )
                        .when(
                            update_state.phase != UpdatePhase::Restarting,
                            |d| {
                                d.on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings_ui.release_notes_modal =
                                        Some(ReleaseNotesModalState::from_release(&rel_for_notes));
                                    cx.notify();
                                }))
                            },
                        ),
                    );
                }

                if let Some(dl) = matching_dl {
                    let open_path = dl.path.to_string_lossy().into_owned();
                    actions = actions.child(
                        action_button(
                            "about-update-open-dir",
                            crate::settings::tr("updateOpenDownloadDir"),
                            update_busy,
                            Some("folder"),
                        )
                        .when(!update_busy, |d| {
                            d.on_click(cx.listener(move |_, _, _, cx| {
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
                                            crate::logging::warn(
                                                "update",
                                                &format!("failed to open download folder: {err}"),
                                            );
                                            this.show_toast(
                                                crate::settings::tr("updateErrorDetail")
                                                    .replace("{error}", &err),
                                                true,
                                                cx,
                                            );
                                        });
                                    }
                                })
                                .detach();
                            }))
                        }),
                    );
                }

                if rel.asset.is_some() && !manual_only_downloaded {
                    let primary_label = match update_state.phase {
                        UpdatePhase::Downloading => crate::settings::tr("updateDownloading"),
                        UpdatePhase::Installing => crate::settings::tr("updateInstalling"),
                        UpdatePhase::Restarting => crate::settings::tr("updateRestarting"),
                        UpdatePhase::Idle | UpdatePhase::Checking => {
                            if auto_install {
                                crate::settings::tr("updateInstallNow")
                            } else {
                                crate::settings::tr("updateDownloadNow")
                            }
                        }
                    };
                    actions = actions.child(
                        action_button(
                            "about-update-download",
                            primary_label,
                            update_busy,
                            Some("download"),
                        )
                        .when(!update_busy, |d| {
                            d.on_click(cx.listener(|this, _, _, cx| {
                                this.start_update_action(cx);
                            }))
                        }),
                    );
                }
            } else if let Some(ref dl) = update_state.downloaded {
                let open_path = dl.path.to_string_lossy().into_owned();
                actions = actions.child(
                    action_button(
                        "about-update-open-dir",
                        crate::settings::tr("updateOpenDownloadDir"),
                        update_busy,
                        Some("folder"),
                    )
                    .when(!update_busy, |d| {
                        d.on_click(cx.listener(move |_, _, _, cx| {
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
                                        crate::logging::warn(
                                            "update",
                                            &format!("failed to open download folder: {err}"),
                                        );
                                        this.show_toast(
                                            crate::settings::tr("updateErrorDetail")
                                                .replace("{error}", &err),
                                            true,
                                            cx,
                                        );
                                    });
                                }
                            })
                            .detach();
                        }))
                    }),
                );
            }

            Some(
                horizontal()
                    .mt(spx(12.))
                    .pt(spx(12.))
                    .border_t_1()
                    .border_color(rgb(p.edge))
                    .gap(spx(10.))
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(fpx(12.))
                            .text_color(rgb(if is_err { p.red } else { p.muted }))
                            .child(status_text),
                    )
                    .child(actions),
            )
        } else {
            None
        };

        let hero_card = column()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p(spx(16.))
            .child(
                horizontal()
                    .gap(spx(16.))
                    .items_center()
                    .child(
                        gpui::img(self.about_logo.clone())
                            .size(spx(68.))
                            .rounded_xl()
                            .flex_shrink_0(),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(4.))
                            .child(
                                horizontal()
                                    .items_baseline()
                                    .gap(spx(8.))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .text_size(fpx(22.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(p.ink))
                                            .child("Argus"),
                                    )
                                    .child(
                                        div()
                                            .text_size(fpx(13.))
                                            .text_color(rgb(p.muted))
                                            .child(version_line),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(fpx(13.))
                                    .text_color(rgb(p.ink))
                                    .child(tr("tagline")),
                            )
                            .child(
                                div()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(privilege_line),
                            )
                            .child(
                                div()
                                    .text_size(fpx(11.5))
                                    .text_color(rgb(p.subtle))
                                    .child(tr("copyright")),
                            ),
                    )
                    .child(
                        column()
                            .flex_shrink_0()
                            .gap(spx(6.))
                            .child(whats_new_btn)
                            .child(check_updates_btn)
                            .child(quit_btn),
                    ),
            )
            .when_some(update_status_row, |d, row| d.child(row));

        let homepage_card = column()
            .flex_1()
            .min_w_0()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p(spx(14.))
            .gap(spx(12.))
            .child(
                horizontal()
                    .id("about-homepage-header")
                    .gap(spx(12.))
                    .items_center()
                    .rounded_md()
                    .p(spx(4.))
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                    .child(
                        gpui::img(self.about_logo.clone())
                            .size(spx(36.))
                            .rounded_lg()
                            .flex_shrink_0(),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(2.))
                            .child(
                                div()
                                    .text_size(fpx(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .truncate()
                                    .child(tr("homepageTitle")),
                            )
                            .child(
                                div()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.blue))
                                    .truncate()
                                    .child(tr("homepageSubtitle")),
                            ),
                    )
                    .child(glyph_colored("external_link", 14. * scale, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_about_url(HOMEPAGE_URL, cx);
                    })),
            )
            .child(
                horizontal()
                    .border_t_1()
                    .border_color(rgb(p.edge))
                    .pt(spx(10.))
                    .gap(spx(10.))
                    .flex_wrap()
                    .child(inline_link(
                        "about-link-download",
                        "download",
                        "linkDownload",
                        DOWNLOAD_URL,
                        cx,
                    ))
                    .child(inline_link(
                        "about-link-guide",
                        "scroll_text",
                        "linkGuide",
                        GUIDE_URL,
                        cx,
                    ))
                    .child(inline_link(
                        "about-link-privacy",
                        "shield",
                        "linkPrivacy",
                        PRIVACY_URL,
                        cx,
                    )),
            );

        let github_card = column()
            .flex_1()
            .min_w_0()
            .bg(rgb(p.panel))
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .p(spx(14.))
            .gap(spx(12.))
            .child(
                horizontal()
                    .id("about-github-header")
                    .gap(spx(12.))
                    .items_center()
                    .rounded_md()
                    .p(spx(4.))
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                    .child(
                        horizontal()
                            .size(spx(36.))
                            .rounded_lg()
                            .bg(rgb(p.card))
                            .border_1()
                            .border_color(rgb(p.edge))
                            .justify_center()
                            .items_center()
                            .flex_shrink_0()
                            .child(github_octocat_svg(20. * scale, p.ink)),
                    )
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap(spx(2.))
                            .child(
                                div()
                                    .text_size(fpx(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .truncate()
                                    .child(tr("githubTitle")),
                            )
                            .child(
                                div()
                                    .text_size(fpx(12.))
                                    .text_color(rgb(p.blue))
                                    .truncate()
                                    .child(tr("githubSubtitle")),
                            ),
                    )
                    .child(glyph_colored("external_link", 14. * scale, p.muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_about_url(REPO_URL, cx);
                    })),
            )
            .child(
                horizontal()
                    .border_t_1()
                    .border_color(rgb(p.edge))
                    .pt(spx(10.))
                    .gap(spx(10.))
                    .flex_wrap()
                    .child(inline_link(
                        "about-link-issues",
                        "alert",
                        "linkIssues",
                        ISSUES_URL,
                        cx,
                    ))
                    .child(inline_link(
                        "about-link-discussions",
                        "globe",
                        "linkDiscussions",
                        DISCUSSIONS_URL,
                        cx,
                    ))
                    .child(inline_link(
                        "about-link-releases",
                        "tag",
                        "linkReleases",
                        RELEASES_URL,
                        cx,
                    )),
            );

        let support_cards = column()
            .gap(spx(10.))
            .child(support_card(
                "note",
                "diagnosticsTitle",
                "diagnosticsHelp",
                action_button(
                    "about-copy-diagnostics",
                    tr("copyDiagnostics"),
                    false,
                    Some("copy"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.copy_diagnostics_report(cx);
                }))
                .into_any_element(),
            ))
            .child(support_card(
                "sparkles",
                "onboardingTitle",
                "onboardingHelp",
                action_button("about-open-onboarding", tr("openOnboarding"), false, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_onboarding_modal(cx);
                    }))
                    .into_any_element(),
            ))
            .child(support_card(
                "scroll_text",
                "licenseTitle",
                "licenseHelp",
                action_button("about-view-license", tr("viewLicense"), false, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about_ui.doc_modal = Some(AboutDocModal::new(AboutDocKind::License));
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .child(support_card(
                "layers",
                "thirdPartyTitle",
                "thirdPartyHelp",
                action_button("about-view-third-party", tr("viewThirdParty"), false, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.about_ui.doc_modal =
                            Some(AboutDocModal::new(AboutDocKind::ThirdParty));
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .child(support_card(
                "database",
                "logsTitle",
                "logsHelp",
                action_button("about-open-logs", tr("openLogFolder"), false, None)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_log_folder_from_about(cx);
                    }))
                    .into_any_element(),
            ));

        column()
            .id("about-page-scroll")
            .track_scroll(&self.about_ui.scroll)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .child(
                column()
                    .max_w(spx(840.))
                    .mx_auto()
                    .w_full()
                    .py(spx(10.))
                    .px(spx(6.))
                    .gap(spx(14.))
                    .child(hero_card)
                    .child(
                        horizontal()
                            .gap(spx(12.))
                            .items_stretch()
                            .child(homepage_card)
                            .child(github_card),
                    )
                    .child(
                        div()
                            .pt(spx(4.))
                            .text_size(fpx(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(p.ink))
                            .child(tr("sectionProjectSupport")),
                    )
                    .child(support_cards),
            )
    }

    pub(super) fn about_overlays(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let mut out = Vec::new();
        if let Some(modal) = self.about_ui.doc_modal.clone() {
            out.push(self.about_doc_modal_overlay(modal, window, cx));
        }
        if let Some(modal) = self.about_ui.onboarding.clone() {
            out.extend(self.onboarding_modal_overlays(modal, window, cx));
        }
        out
    }

    fn about_doc_modal_overlay(
        &self,
        modal: AboutDocModal,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = palette();
        let scale = ui_scale();
        let viewport = window.viewport_size();
        let max_h = (f32::from(viewport.height) - 48. * scale).max(260.);
        let modal_h = max_h.min(640. * scale);

        let title_key = match modal.kind {
            AboutDocKind::License => "licenseModalTitle",
            AboutDocKind::ThirdParty => "thirdPartyModalTitle",
        };
        let raw_count = doc_raw_line_count(modal.kind);
        let subtitle = tr("docLineCount").replace("{count}", &raw_count.to_string());
        let modal_w = (f32::from(viewport.width) - 40. * scale)
            .max(280.)
            .min(700. * scale);
        let inner_w = (modal_w - 48. * scale).max(200.);
        let char_w = (f32::from(fpx(12.)) * 0.64).max(6.);
        let max_chars = (inner_w / char_w).floor() as usize;
        let display_lines = wrapped_doc_lines(modal.kind, max_chars);
        let line_count = display_lines.len();
        let mono = mono_font();
        let ink = p.ink;

        let list = uniform_list("about-doc-lines", line_count, move |range, _, _| {
            range
                .map(|i| {
                    let text: SharedString = if display_lines[i].is_empty() {
                        " ".into()
                    } else {
                        display_lines[i].into()
                    };
                    div()
                        .w_full()
                        .h(fpx(20.))
                        .px(spx(20.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(fpx(12.))
                        .line_height(fpx(20.))
                        .text_color(rgb(ink))
                        .font_family(mono.clone())
                        .child(text)
                })
                .collect()
        })
        .track_scroll(&modal.scroll)
        .flex_1()
        .size_full();

        let full_text = doc_full_text(modal.kind);

        div()
            .id("about-doc-backdrop")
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
                    this.about_ui.doc_modal = None;
                    cx.notify();
                }),
            )
            .child(
                column()
                    .id("about-doc-modal")
                    .w(spx(700.))
                    .max_w_full()
                    .h(px(modal_h))
                    .mx(spx(20.))
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        horizontal()
                            .px(spx(20.))
                            .py(spx(14.))
                            .border_b_1()
                            .border_color(rgb(p.edge))
                            .justify_between()
                            .items_center()
                            .gap(spx(12.))
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(spx(2.))
                                    .child(
                                        div()
                                            .text_size(fpx(15.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(p.ink))
                                            .child(tr(title_key)),
                                    )
                                    .child(
                                        div()
                                            .text_size(fpx(11.5))
                                            .text_color(rgb(p.muted))
                                            .child(subtitle),
                                    ),
                            )
                            .child(
                                horizontal()
                                    .id("about-doc-x")
                                    .size(spx(28.))
                                    .rounded_md()
                                    .justify_center()
                                    .items_center()
                                    .cursor_pointer()
                                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                                    .child(glyph_colored("dismiss", 14. * scale, p.muted))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.about_ui.doc_modal = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .py(spx(8.))
                            .bg(rgb(p.panel))
                            .child(list),
                    )
                    .child(
                        horizontal()
                            .px(spx(20.))
                            .py(spx(12.))
                            .border_t_1()
                            .border_color(rgb(p.edge))
                            .justify_between()
                            .items_center()
                            .child(
                                action_button("about-doc-copy", tr("copyAll"), false, Some("copy"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            full_text.to_owned(),
                                        ));
                                        this.show_toast(
                                            tr("copiedToClipboard").to_owned(),
                                            false,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                action_button("about-doc-close", tr("close"), false, None)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.about_ui.doc_modal = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_legal_lines_preserve_all_lines_within_width() {
        let width = 84;
        let license = wrapped_doc_lines(AboutDocKind::License, width);
        assert!(license.len() >= license_lines().len());
        assert!(license.iter().all(|line| line.chars().count() <= width));

        let narrow_width = 48;
        let third_party = wrapped_doc_lines(AboutDocKind::ThirdParty, narrow_width);
        assert!(third_party.len() >= third_party_notice_lines().len());
        assert!(
            third_party
                .iter()
                .all(|line| line.chars().count() <= narrow_width)
        );
    }

    #[test]
    fn about_ui_modal_state_tracks_and_clears_transients() {
        let mut ui = AboutUi::default();
        assert!(!ui.has_modal());

        ui.doc_modal = Some(AboutDocModal::new(AboutDocKind::License));
        assert!(ui.has_modal());

        ui.onboarding = Some(onboarding::OnboardingModal::new());
        assert!(ui.has_modal());

        ui.clear_transient();
        assert!(!ui.has_modal());
        assert!(ui.doc_modal.is_none());
        assert!(ui.onboarding.is_none());
    }
}
