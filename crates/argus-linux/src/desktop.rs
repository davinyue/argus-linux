use crate::{
    chart::chart,
    connections::{
        CloseConnectionError, ConnectionCollector, ConnectionItem, ConnectionSnapshot,
        EndProcessError, EndProcessTarget,
    },
    i18n::LocaleFile,
    icons,
    process_view::{GroupedEntry, View},
    sample::{ProcessBadges, Row, Sample},
    services::{
        ActionError, ServiceAction, ServiceCollector, ServiceKey, ServiceScope, ServiceSnapshot,
        StartType, StartTypeChoice,
    },
    startup::{StartupCollector, StartupItem, StartupSnapshot},
};
use gpui::{
    App, Application, Bounds, ClipboardItem, Context, Entity, FocusHandle, FontWeight, Image,
    ImageFormat, KeyDownEvent, KeyUpEvent, Modifiers, ModifiersChangedEvent, MouseButton, Pixels,
    Point, QuitMode, ScrollStrategy, Size, UniformListScrollHandle, Window, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
    uniform_list,
};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Processes,
    Performance,
    Services,
    Startup,
    Connections,
    History,
    Components,
    Settings,
    About,
}

impl Page {
    const ALL: [Self; 9] = [
        Self::Processes,
        Self::Performance,
        Self::Services,
        Self::Startup,
        Self::Connections,
        Self::History,
        Self::Components,
        Self::Settings,
        Self::About,
    ];
}

impl From<crate::settings::DefaultPage> for Page {
    fn from(page: crate::settings::DefaultPage) -> Self {
        match page {
            crate::settings::DefaultPage::Processes => Self::Processes,
            crate::settings::DefaultPage::Performance => Self::Performance,
            crate::settings::DefaultPage::Services => Self::Services,
            crate::settings::DefaultPage::Startup => Self::Startup,
            crate::settings::DefaultPage::Connections => Self::Connections,
            crate::settings::DefaultPage::History => Self::History,
            crate::settings::DefaultPage::Components => Self::Components,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Device {
    Cpu,
    Memory,
    Disk(Option<String>),
    Network(Option<String>),
    Gpu(Option<String>),
    Npu(String),
}

#[derive(Clone, Debug, Default)]
pub(super) struct RunTaskModalState {
    pub(super) draft: String,
    pub(super) error: Option<String>,
    pub(super) busy: bool,
}

struct Monitor {
    memory_setup: crate::memory_setup::Setup,
    rapl_setup: crate::rapl::Setup,
    hex: bool,
    refreshing: bool,
    read_at: String,
    health: std::collections::BTreeMap<String, crate::smart::Health>,
    memory_hover: Option<usize>,
    memory_all_slots: bool,
    memory_crc_open: Option<(usize, usize)>,
    memory_scroll: gpui::ScrollHandle,
    cpu_ui: cpu_page::CpuPage,
    menu: bool,
    held: bool,
    scrollbar_held: std::rc::Rc<std::cell::Cell<bool>>,
    positions: std::collections::HashMap<(u32, u64), usize>,
    view: View,
    focus: FocusHandle,
    search: bool,
    search_caret: SearchCaret,
    text_input: text_input::TextState,
    input_layout: std::rc::Rc<std::cell::RefCell<text_input::InputLayout>>,
    scroll: UniformListScrollHandle,
    icons: Arc<icons::Icons>,
    icon_cache: Entity<icon_cache::LruIconCache>,
    empty: String,
    sample: Arc<Sample>,
    history: Vec<[Option<f64>; 6]>,
    history_store: crate::history::History,
    history_ui: history_page::HistoryUi,
    disks: std::collections::BTreeMap<String, (String, Vec<crate::disk::Point>)>,
    nics: std::collections::BTreeMap<String, (u32, Vec<crate::network::Point>)>,
    network_hover: Option<usize>,
    network_scroll: gpui::ScrollHandle,
    network_expanded: std::collections::HashSet<String>,
    network_copied: Option<String>,
    disk_details: bool,
    revealed_disk: Option<(String, String)>,
    disk_scroll: gpui::ScrollHandle,
    device: Device,
    panel: bool,
    tips: bool,
    cpu_details: bool,
    memory_details: bool,
    gpus: std::collections::BTreeMap<String, Vec<crate::gpu::Point>>,
    gpu_details: bool,
    gpu_ui: gpu_page::GpuPage,
    npus: Option<crate::npu::Snapshot>,
    npu_generation: u64,
    npu_scroll: gpui::ScrollHandle,
    interval_ms: u64,
    config: &'static serde_json::Value,
    selected: Option<(u32, u64)>,
    trace: Vec<[Option<f64>; 2]>,
    sort: usize,
    descending: bool,
    paused: bool,
    logo: Arc<Image>,
    about_logo: Arc<Image>,
    about_ui: about_page::AboutUi,
    shell: &'static serde_json::Value,
    common: &'static serde_json::Value,
    perf: &'static serde_json::Value,
    parent: String,
    page: Page,
    is_root: bool,
    columns: &'static serde_json::Value,
    services_l10n: &'static serde_json::Value,
    startup_l10n: &'static serde_json::Value,
    connections_l10n: &'static serde_json::Value,
    actions_l10n: &'static serde_json::Value,
    processes_l10n: &'static serde_json::Value,
    services_ui: services_page::ServicesUi,
    service_collector: Arc<Mutex<ServiceCollector>>,
    startup_ui: startup_page::StartupUi,
    startup_collector: Arc<Mutex<StartupCollector>>,
    connections_ui: connections_page::ConnectionsUi,
    connection_collector: Arc<Mutex<ConnectionCollector>>,
    tray: crate::tray::TrayHandle,
    global_hotkey: crate::global_hotkey::GlobalHotkeyManager,
    held_modifiers: Modifiers,
    ctrl_pause_held: bool,
    pending_sample: Option<Arc<Sample>>,
    run_task_modal: Option<RunTaskModalState>,
    app_settings: crate::settings::AppSettings,
    settings_ui: settings_page::SettingsUi,
    nav_expanded: bool,
    window_dark: bool,
    window_active: bool,
    leak_tracker: crate::leak::LeakTracker,
    rule_engine: crate::rules::RuleEngine,
    star_banner_visible: bool,
    update_startup_checked: bool,
    process_context_menu: Option<ProcessContextMenu>,
    component_settings: crate::components::Settings,
    components_ui: components_page::ComponentsUi,
    pub(super) threshold_tracker: crate::thresholds::ThresholdTracker,
    overlay: Option<WindowHandle<components_page::Overlay>>,
    overlay_generation: u64,
    overlay_fallback: bool,
    overlay_signature: String,
    overlay_position_pending: bool,
    overlay_area: Option<(Option<gpui::DisplayId>, gpui::Bounds<gpui::Pixels>)>,
    taskbar: Option<WindowHandle<components_page::Taskbar>>,
    taskbar_popup: Option<WindowHandle<components_page::TaskbarPopup>>,
    taskbar_generation: u64,
    taskbar_popup_generation: u64,
    taskbar_surface_key: String,
    taskbar_opening: bool,
    taskbar_hover: components_page::TaskbarHoverState,
    taskbar_recent: std::collections::VecDeque<
        std::collections::BTreeMap<crate::components::Metric, crate::components::Reading>,
    >,
    pub(super) taskbar_fallback_panel_height: Option<u32>,
    component_history:
        std::collections::VecDeque<std::collections::BTreeMap<crate::components::Metric, f64>>,
    window_open: bool,
    window_minimized: bool,
    hidden_since: Option<Instant>,
    background_trim_pending: Option<Instant>,
    memory_released_while_hidden: bool,
    sample_wake_gen: u64,
    window_size: Size<gpui::Pixels>,
}

fn startup_toggle_error_message(
    name: &str,
    err: &ActionError,
    startup_l10n: &serde_json::Value,
    common_l10n: &serde_json::Value,
) -> String {
    match err {
        ActionError::AccessDenied(_) => {
            label(&startup_l10n["error"]["toggleAccessDenied"]).replace("{name}", name)
        }
        ActionError::AuthCancelled => {
            label(&startup_l10n["error"]["toggleAuthCancelled"]).replace("{name}", name)
        }
        ActionError::NotFound => {
            label(&startup_l10n["error"]["toggleNotFound"]).replace("{name}", name)
        }
        ActionError::InvalidUnit => {
            label(&startup_l10n["error"]["toggleInvalid"]).replace("{name}", name)
        }
        ActionError::Failed(detail) => {
            let fallback = label(&common_l10n["errors"]["actionFailed"]);
            let reason = if detail.is_empty() {
                fallback.as_str()
            } else {
                detail.as_str()
            };
            label(&startup_l10n["error"]["toggleFailed"])
                .replace("{name}", name)
                .replace("{reason}", reason)
        }
    }
}

fn startup_delete_error_message(
    item: &StartupItem,
    err: &ActionError,
    startup_l10n: &serde_json::Value,
    common_l10n: &serde_json::Value,
) -> String {
    let name = &item.name;
    match err {
        ActionError::AccessDenied(detail) => {
            if !item.deletable || detail == "该启动项仅支持禁用" {
                label(&startup_l10n["error"]["deleteDisableOnly"]).replace("{name}", name)
            } else {
                label(&startup_l10n["error"]["deleteAccessDenied"]).replace("{name}", name)
            }
        }
        ActionError::AuthCancelled => {
            label(&startup_l10n["error"]["deleteAuthCancelled"]).replace("{name}", name)
        }
        ActionError::NotFound => {
            label(&startup_l10n["error"]["deleteNotFound"]).replace("{name}", name)
        }
        ActionError::InvalidUnit => {
            label(&startup_l10n["error"]["deleteInvalid"]).replace("{name}", name)
        }
        ActionError::Failed(detail) => {
            let fallback = label(&common_l10n["errors"]["actionFailed"]);
            let reason = if detail.is_empty() {
                fallback.as_str()
            } else {
                detail.as_str()
            };
            label(&startup_l10n["error"]["deleteFailed"])
                .replace("{name}", name)
                .replace("{reason}", reason)
        }
    }
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n:.1}%"))
}

impl Monitor {
    fn refresh_health(&mut self, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }
        self.refreshing = true;
        let disks = self
            .sample
            .hw
            .disks
            .iter()
            .map(|(id, d)| {
                (
                    id.clone(),
                    d.sequence.clone(),
                    d.bus == "NVMe",
                    d.model.clone(),
                )
            })
            .collect();
        cx.notify();
        cx.spawn(async move |view, cx| {
            let (health, time) = cx
                .background_executor()
                .spawn(async move {
                    let health = crate::smart::collect(disks);
                    let time = std::process::Command::new("/usr/bin/date")
                        .arg("+%T")
                        .output()
                        .ok()
                        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
                        .unwrap_or_default();
                    (health, time)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.health = health;
                this.read_at = time;
                this.refreshing = false;
                cx.notify();
            });
        })
        .detach();
    }
    fn new(
        tray: crate::tray::TrayHandle,
        app_settings: crate::settings::AppSettings,
        global_hotkey: crate::global_hotkey::GlobalHotkeyManager,
        cx: &mut Context<Self>,
    ) -> Self {
        tray.refresh_locale();
        theme::sync(
            app_settings.theme == crate::settings::ThemeMode::Dark,
            app_settings.ui_scale,
            app_settings.font_size,
            app_settings.ui_font.as_deref(),
            app_settings.mono_font.as_deref(),
        );
        crate::settings::sync_kernel_sensors_enabled(app_settings.kernel_sensors_enabled);
        crate::units::sync(app_settings.byte_unit, app_settings.network_speed_unit);
        let initial_interval_ms = app_settings.refresh_interval_ms;
        let history_store = crate::history::History::new_with_settings(&app_settings.history);
        let shell = crate::i18n::value(LocaleFile::Shell);
        let common = crate::i18n::value(LocaleFile::Common);
        let sample = Arc::new(Sample::default());
        let mut previous = sample.clone();
        cx.spawn(async move |view, cx| {
            loop {
                let Ok(delay) = view.update(cx, |this, cx| {
                    if !this.window_open {
                        return 2;
                    }
                    if this.sample.hw.disks.is_empty() {
                        return 1;
                    }
                    if !this.paused {
                        this.refresh_health(cx);
                    }
                    60
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(Duration::from_secs(delay))
                    .await;
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let icons = cx
                .background_executor()
                .spawn(async { icons::installed() })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.icons = Arc::new(icons);
                if this.window_open {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.spawn(async move |view, cx| {
            let mut last_process_sample: Option<u64> = None;
            let mut npu_session = crate::npu::Session::default();
            loop {
                let old = previous.clone();
                let now = crate::history::now();
                let include_processes = last_process_sample
                    .is_none_or(|t| now < t || now - t >= crate::history::PROCESS_PERIOD);
                let Ok((history_cfg, trim_interval, npu_active, npu_paused, generation)) = view
                    .update(cx, |this, _| {
                        let taskbar_only = !this.window_open
                            && !this.component_settings.desktop
                            && this.component_settings.taskbar.enabled
                            && this.taskbar_popup.is_none();
                        let interval = Duration::from_secs(if taskbar_only { 15 } else { 300 });
                        (
                            this.history_store.config().clone(),
                            interval,
                            this.npu_session_active(),
                            this.is_refresh_paused(),
                            this.npu_generation,
                        )
                    })
                else {
                    break;
                };
                let (result, next_npu_session, npu_snapshot) = cx
                    .background_executor()
                    .spawn(async move {
                        let npu_snapshot = npu_session.sample(npu_active, npu_paused, generation);
                        let out = Sample::read(&old).map(|sample| {
                            let record = crate::history::Record::from_sample_with_config(
                                &sample,
                                now,
                                include_processes,
                                &history_cfg,
                            );
                            (sample, record)
                        });
                        crate::memory_tuning::trim_throttled(trim_interval);
                        (out, npu_session, npu_snapshot)
                    })
                    .await;
                npu_session = next_npu_session;
                if let Ok((current, record)) = result {
                    previous = Arc::new(current);
                    let Ok(recorded) = view.update(cx, |this, cx| {
                        if this.paused {
                            return false;
                        }
                        let s = previous.clone();
                        let leak_rows: Vec<crate::leak::LeakRow> = s
                            .rows
                            .iter()
                            .map(|r| crate::leak::LeakRow {
                                pid: r.pid,
                                start: r.start,
                                parent: r.parent,
                                fds: r.fds,
                                is_zombie: r.state == 'Z',
                            })
                            .collect();
                        this.leak_tracker.update(&leak_rows);
                        this.dispatch_process_rules(&s.rows, cx);
                        this.history_store.record(record);
                        let mem_pct = (s.capacity > 0)
                            .then(|| s.memory_kib as f64 * 100. / s.capacity as f64);
                        this.tray.update_tooltip(s.cpu, mem_pct);

                        let display_paused = this.ctrl_pause_held
                            && matches!(this.page, Page::Processes | Page::Performance);
                        if display_paused {
                            let frozen = std::mem::replace(&mut this.sample, s.clone());
                            this.record_components();
                            this.update_overlay(cx);
                            this.update_taskbar(cx);
                            this.sample = frozen;
                            this.pending_sample = Some(s);
                            return true;
                        }

                        this.pending_sample = None;
                        if let Some(npu_snapshot) = npu_snapshot
                            && this.npu_sampling_enabled()
                            && this.npu_generation == generation
                        {
                            this.npus = Some(npu_snapshot);
                        }
                        this.apply_main_display_sample(s);
                        this.record_components();
                        this.update_overlay(cx);
                        this.update_taskbar(cx);
                        if this.window_open {
                            cx.notify();
                        }
                        true
                    }) else {
                        break;
                    };
                    if recorded && include_processes {
                        last_process_sample = Some(now);
                    }
                } else {
                    eprintln!("Failed to sample procfs");
                    if view.upgrade().is_none() {
                        break;
                    }
                }
                let Ok((delay_ms, start_gen)) = view.update(cx, |this, cx| {
                    this.check_hidden_memory_release(cx);
                    (this.effective_sample_interval_ms(), this.sample_wake_gen)
                }) else {
                    break;
                };
                let deadline = Instant::now() + Duration::from_millis(delay_ms);
                loop {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    let slice = remaining.min(Duration::from_millis(500));
                    cx.background_executor().timer(slice).await;
                    let Ok(wake_early) = view.update(cx, |this, cx| {
                        this.check_hidden_memory_release(cx);
                        this.sample_wake_gen != start_gen
                            || this.effective_sample_interval_ms() < delay_ms
                    }) else {
                        return;
                    };
                    if wake_early {
                        break;
                    }
                }
            }
        })
        .detach();
        let processes_l10n = crate::i18n::value(LocaleFile::Processes);
        let services_l10n = crate::i18n::value(LocaleFile::Services);
        let startup_l10n = crate::i18n::value(LocaleFile::Startup);
        let connections_l10n = crate::i18n::value(LocaleFile::Connections);
        let actions_l10n = crate::i18n::value(LocaleFile::Actions);
        let empty = label(&processes_l10n["noMatch"]);
        let columns = &processes_l10n["column"];
        let perf = crate::i18n::value(LocaleFile::Performance);
        let config = crate::i18n::value(LocaleFile::Details);
        let parent = label(&config["parent"]);
        let service_collector = Arc::new(Mutex::new(ServiceCollector::new()));
        let svc_collector = service_collector.clone();
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(poll_seq) = view.update(cx, |this, _| {
                    if this.window_open
                        && this.page == Page::Services
                        && !this.paused
                        && !this.services_ui.busy
                        && this.services_ui.refresh_in_flight == 0
                        && this
                            .services_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
                    {
                        this.services_ui.refresh_in_flight += 1;
                        Some(this.services_ui.refresh_seq)
                    } else {
                        None
                    }
                }) else {
                    break;
                };
                let Some(seq) = poll_seq else {
                    continue;
                };
                let c = svc_collector.clone();
                let snap = cx
                    .background_executor()
                    .spawn(
                        async move { c.lock().map(|mut g| g.collect(false)).unwrap_or_default() },
                    )
                    .await;
                if view
                    .update(cx, |this, cx| {
                        this.services_ui.refresh_in_flight =
                            this.services_ui.refresh_in_flight.saturating_sub(1);
                        if !this.window_open
                            || this.page != Page::Services
                            || this.services_ui.refresh_seq != seq
                            || this.paused
                            || this.services_ui.busy
                        {
                            return;
                        }
                        this.apply_service_snapshot(snap, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let services_ui = services_page::ServicesUi::new();
        let startup_collector = Arc::new(Mutex::new(StartupCollector::new()));
        let st_collector = startup_collector.clone();
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(poll_seq) = view.update(cx, |this, _| {
                    if this.window_open
                        && this.page == Page::Startup
                        && !this.paused
                        && this.startup_ui.context_menu.is_none()
                        && this.startup_ui.delete_modal.is_none()
                        && this.startup_ui.note_modal.is_none()
                        && !this.startup_ui.filter_menu_open
                        && !this.startup_ui.busy
                        && this.startup_ui.refresh_in_flight == 0
                        && this
                            .startup_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
                    {
                        this.startup_ui.refresh_in_flight += 1;
                        Some(this.startup_ui.refresh_seq)
                    } else {
                        None
                    }
                }) else {
                    break;
                };
                let Some(seq) = poll_seq else {
                    continue;
                };
                let c = st_collector.clone();
                let snap = cx
                    .background_executor()
                    .spawn(async move { c.lock().map(|mut g| g.collect(true)).unwrap_or_default() })
                    .await;
                if view
                    .update(cx, |this, cx| {
                        this.startup_ui.refresh_in_flight =
                            this.startup_ui.refresh_in_flight.saturating_sub(1);
                        if !this.window_open
                            || this.page != Page::Startup
                            || this.startup_ui.refresh_seq != seq
                            || this.paused
                            || this.startup_ui.busy
                            || this.startup_ui.context_menu.is_some()
                            || this.startup_ui.delete_modal.is_some()
                            || this.startup_ui.note_modal.is_some()
                            || this.startup_ui.filter_menu_open
                        {
                            return;
                        }
                        this.apply_startup_snapshot(snap, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let startup_ui = startup_page::StartupUi::new();
        let connection_collector = Arc::new(Mutex::new(ConnectionCollector::new()));
        let conn_collector = connection_collector.clone();
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let Ok(poll_seq) = view.update(cx, |this, _| {
                    if this.window_open
                        && this.page == Page::Connections
                        && !this.paused
                        && !this.connections_ui.busy
                        && !this.connections_ui.has_overlay()
                        && this.connections_ui.refresh_in_flight == 0
                        && this
                            .connections_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
                    {
                        this.connections_ui.refresh_in_flight += 1;
                        Some(this.connections_ui.refresh_seq)
                    } else {
                        None
                    }
                }) else {
                    break;
                };
                let Some(seq) = poll_seq else {
                    continue;
                };
                let c = conn_collector.clone();
                let snap = cx
                    .background_executor()
                    .spawn(async move { c.lock().map(|mut g| g.collect()).unwrap_or_default() })
                    .await;
                if view
                    .update(cx, |this, cx| {
                        this.connections_ui.refresh_in_flight =
                            this.connections_ui.refresh_in_flight.saturating_sub(1);
                        if !this.window_open
                            || this.page != Page::Connections
                            || this.connections_ui.refresh_seq != seq
                            || this.paused
                            || this.connections_ui.busy
                            || this.connections_ui.has_overlay()
                        {
                            return;
                        }
                        this.apply_connection_snapshot(snap, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let connections_ui = connections_page::ConnectionsUi::new();
        if app_settings.kernel_sensors_enabled {
            cx.spawn(async move |view, cx| {
                let rapl_setup = cx
                    .background_executor()
                    .spawn(async {
                        if crate::settings::kernel_sensors_enabled() {
                            crate::rapl::detect()
                        } else {
                            crate::rapl::Setup::Hidden
                        }
                    })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    if this.rapl_setup == crate::rapl::Setup::Hidden
                        && this.sample.hw.telemetry.power[0].is_none()
                        && this.app_settings.kernel_sensors_enabled
                    {
                        this.rapl_setup = rapl_setup;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        let icon_cache = icon_cache::LruIconCache::new(cx);
        Self {
            memory_setup: crate::memory_setup::detect(),
            rapl_setup: crate::rapl::Setup::Hidden,
            view: View {
                apps: true,
                ..View::default()
            },
            menu: false,
            health: Default::default(),
            hex: false,
            refreshing: false,
            read_at: String::new(),
            memory_hover: None,
            memory_all_slots: false,
            memory_crc_open: None,
            memory_scroll: Default::default(),
            cpu_ui: Default::default(),
            held: false,
            scrollbar_held: std::rc::Rc::new(std::cell::Cell::new(false)),
            positions: Default::default(),
            focus: cx.focus_handle(),
            search: false,
            search_caret: SearchCaret::default(),
            text_input: Default::default(),
            input_layout: Default::default(),
            scroll: UniformListScrollHandle::new(),
            icons: Arc::default(),
            icon_cache,
            empty,
            sample,
            page: Page::from(app_settings.default_page),
            is_root: crate::services::is_root(),
            history: Vec::new(),
            history_store,
            history_ui: Default::default(),
            disks: Default::default(),
            nics: Default::default(),
            network_hover: None,
            network_scroll: Default::default(),
            network_expanded: Default::default(),
            network_copied: None,
            disk_details: false,
            revealed_disk: None,
            disk_scroll: Default::default(),
            device: Device::Cpu,
            panel: true,
            tips: true,
            cpu_details: false,
            memory_details: false,
            gpus: Default::default(),
            gpu_details: false,
            gpu_ui: Default::default(),
            npus: None,
            npu_generation: 0,
            npu_scroll: Default::default(),
            interval_ms: initial_interval_ms,
            config,
            columns,
            services_l10n,
            startup_l10n,
            connections_l10n,
            actions_l10n,
            processes_l10n,
            services_ui,
            service_collector,
            startup_ui,
            startup_collector,
            connections_ui,
            connection_collector,
            sort: 3,
            descending: true,
            selected: None,
            trace: Vec::new(),
            paused: false,
            logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../../resources/icons/32x32.png").to_vec(),
            )),
            about_logo: Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!("../../../resources/icons/256x256.png").to_vec(),
            )),
            about_ui: about_page::AboutUi::default(),
            shell,
            common,
            perf,
            parent,
            tray,
            global_hotkey,
            held_modifiers: Modifiers::default(),
            ctrl_pause_held: false,
            pending_sample: None,
            run_task_modal: None,
            app_settings,
            settings_ui: settings_page::SettingsUi::new(),
            nav_expanded: false,
            window_dark: false,
            window_active: true,
            leak_tracker: crate::leak::LeakTracker::default(),
            rule_engine: crate::rules::RuleEngine::default(),
            star_banner_visible: false,
            update_startup_checked: false,
            process_context_menu: None,
            component_settings: crate::components::Settings::load(),
            components_ui: Default::default(),
            threshold_tracker: Default::default(),
            overlay: None,
            overlay_generation: 0,
            overlay_fallback: false,
            overlay_signature: String::new(),
            overlay_position_pending: true,
            overlay_area: None,
            taskbar: None,
            taskbar_popup: None,
            taskbar_generation: 0,
            taskbar_popup_generation: 0,
            taskbar_surface_key: String::new(),
            taskbar_opening: false,
            taskbar_hover: Default::default(),
            taskbar_recent: Default::default(),
            taskbar_fallback_panel_height: None,
            component_history: Default::default(),
            window_open: false,
            window_minimized: false,
            hidden_since: None,
            background_trim_pending: Some(Instant::now()),
            memory_released_while_hidden: false,
            sample_wake_gen: 0,
            window_size: size(px(1000.), px(678.)),
        }
    }

    pub(super) fn effective_sample_interval_ms(&self) -> u64 {
        if self.component_settings.desktop || self.component_settings.taskbar.enabled {
            1000
        } else if !self.window_open {
            self.component_settings
                .background_seconds
                .saturating_mul(1000)
                .max(500)
        } else if self.window_minimized {
            self.app_settings
                .minimized_refresh_seconds
                .saturating_mul(1000)
                .max(500)
        } else {
            self.interval_ms.max(500)
        }
    }

    pub(super) fn set_refresh_interval_ms(
        &mut self,
        ms: u64,
        persist: bool,
        cx: &mut Context<Self>,
    ) {
        if !crate::settings::REFRESH_INTERVAL_MS_OPTIONS.contains(&ms) {
            return;
        }
        let changed = self.interval_ms != ms;
        if changed {
            self.interval_ms = ms;
            self.sample_wake_gen = self.sample_wake_gen.wrapping_add(1);
            self.history.clear();
            self.cpu_ui.clear();
            self.disks.clear();
            self.nics.clear();
            self.gpus.clear();
            self.clear_npu_monitor();
            self.network_hover = None;
            self.gpu_ui.clear_transient();
            self.trace.clear();
        }
        if persist && self.app_settings.refresh_interval_ms != ms {
            let mut next = self.app_settings.clone();
            next.refresh_interval_ms = ms;
            self.save_app_settings(next);
        }
        if changed || persist {
            cx.notify();
        }
    }

    pub(super) fn dispatch_process_rules(&mut self, rows: &[Row], cx: &mut Context<Self>) {
        let targets = self
            .rule_engine
            .collect_pending(rows, &self.app_settings.rules);
        if targets.is_empty() {
            return;
        }
        let rev = self.rule_engine.revision();
        cx.spawn(async move |view, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { crate::rules::apply_rule_targets(&targets) })
                .await;
            if outcome.permission_denied > 0 {
                let _ = view.update(cx, |this, cx| {
                    if this.rule_engine.revision() == rev {
                        this.rule_engine.last_permission_denied = this
                            .rule_engine
                            .last_permission_denied
                            .saturating_add(outcome.permission_denied);
                        if this.page == Page::Settings {
                            cx.notify();
                        }
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn quit_argus(&mut self, cx: &mut Context<Self>) {
        crate::logging::info("app", "user requested quit from about page");
        self.global_hotkey.shutdown();
        self.tray.shutdown();
        cx.quit();
    }

    pub(super) fn relaunch_after_config_import(&mut self, cx: &mut Context<Self>) {
        match crate::config_io::schedule_relaunch() {
            Ok(()) => {
                self.global_hotkey.shutdown();
                self.tray.shutdown();
                cx.quit();
            }
            Err(_) => {
                self.show_toast(
                    crate::settings::tr("importAppliedLive").to_owned(),
                    false,
                    cx,
                );
            }
        }
    }

    pub(super) fn relaunch_after_update(
        &mut self,
        target_exe: &std::path::Path,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        crate::logging::info(
            "updater",
            &format!(
                "relaunching Argus after update via {}",
                target_exe.display()
            ),
        );
        crate::config_io::schedule_relaunch_exe(target_exe)?;
        self.global_hotkey.shutdown();
        self.tray.shutdown();
        cx.quit();
        Ok(())
    }

    fn on_window_shown(&mut self, cx: &mut Context<Self>) {
        self.window_open = true;
        self.window_active = true;
        self.window_minimized = false;
        self.hidden_since = None;
        self.background_trim_pending = None;
        self.memory_released_while_hidden = false;
        self.sample_wake_gen = self.sample_wake_gen.wrapping_add(1);
        if !self.update_startup_checked {
            self.update_startup_checked = true;
            self.run_startup_update_and_star_checks(cx);
        }
        if self.health.is_empty() && !self.sample.hw.disks.is_empty() && !self.paused {
            self.refresh_health(cx);
        }
        match self.page {
            Page::Services
                if !self.services_ui.snapshot.loaded
                    || (self.services_ui.refresh_in_flight == 0
                        && self
                            .services_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))) =>
            {
                self.refresh_services(!self.services_ui.snapshot.loaded, cx);
            }
            Page::Startup if self.settings_ui.startup_dirty => {
                self.settings_ui.startup_dirty = false;
                self.refresh_startup(true, cx);
            }
            Page::Startup
                if !self.startup_ui.snapshot.loaded
                    || (self.startup_ui.refresh_in_flight == 0
                        && self
                            .startup_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))) =>
            {
                self.refresh_startup(false, cx);
            }
            Page::Settings => {
                self.refresh_settings_autostart();
                self.refresh_permissions_status(cx);
                self.refresh_history_storage_stats(cx);
            }
            Page::About => {
                if self.settings_ui.permissions.is_none() && !self.settings_ui.permissions_loading {
                    self.refresh_permissions_status(cx);
                }
            }
            Page::Connections
                if !self.connections_ui.snapshot.loaded
                    || (self.connections_ui.refresh_in_flight == 0
                        && self
                            .connections_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))) =>
            {
                self.refresh_connections(false, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn order_held(&self) -> bool {
        (self.app_settings.pause_sort_on_hover && self.held) || self.scrollbar_held.get()
    }

    pub(super) fn reload_locale(&mut self, cx: &mut Context<Self>) {
        self.shell = crate::i18n::value(LocaleFile::Shell);
        self.common = crate::i18n::value(LocaleFile::Common);
        self.perf = crate::i18n::value(LocaleFile::Performance);
        self.config = crate::i18n::value(LocaleFile::Details);
        self.processes_l10n = crate::i18n::value(LocaleFile::Processes);
        self.columns = &self.processes_l10n["column"];
        self.services_l10n = crate::i18n::value(LocaleFile::Services);
        self.startup_l10n = crate::i18n::value(LocaleFile::Startup);
        self.connections_l10n = crate::i18n::value(LocaleFile::Connections);
        self.actions_l10n = crate::i18n::value(LocaleFile::Actions);
        self.empty = label(&self.processes_l10n["noMatch"]);
        self.parent = label(&self.config["parent"]);
        self.history_ui.reload_locale();
        self.tray.refresh_locale();
        self.update_overlay(cx);
        self.update_taskbar(cx);
        cx.notify();
    }

    pub(super) fn is_refresh_paused(&self) -> bool {
        self.paused
            || (self.ctrl_pause_held && matches!(self.page, Page::Processes | Page::Performance))
    }

    fn npu_session_active(&self) -> bool {
        self.window_open && !self.window_minimized && self.page == Page::Performance
    }

    fn npu_sampling_enabled(&self) -> bool {
        self.npu_session_active() && !self.is_refresh_paused()
    }

    fn clear_npu_monitor(&mut self) {
        self.npus = None;
        self.npu_scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.npu_generation = self.npu_generation.wrapping_add(1);
    }

    fn apply_main_display_sample(&mut self, s: Arc<Sample>) {
        self.sample = s.clone();
        let mem_pct = (s.capacity > 0).then(|| s.memory_kib as f64 * 100. / s.capacity as f64);
        let sum = |i: usize| Some(s.rates[i]? + s.rates[i + 1]?);
        self.cpu_ui.record(&s.hw);
        if matches!(
            self.rapl_setup,
            crate::rapl::Setup::Offer | crate::rapl::Setup::Failed
        ) && s.hw.telemetry.power[0].is_some()
        {
            self.rapl_setup = crate::rapl::Setup::Hidden;
        }
        self.history
            .push([s.cpu, mem_pct, sum(0), sum(2), s.hw.busy, s.kernel]);
        self.disks.retain(|id, _| s.hw.disks.contains_key(id));
        for (key, disk) in &s.hw.disks {
            let (seq, v) = self.disks.entry(key.clone()).or_default();
            if *seq != disk.sequence {
                v.clear();
                seq.clone_from(&disk.sequence);
            }
            v.push(disk.point);
            if v.len() > 60 {
                v.remove(0);
            }
        }
        self.nics
            .retain(|name, _| s.hw.nics.iter().any(|n| n.name == *name));
        for nic in &s.hw.nics {
            let (ifindex, v) = self.nics.entry(nic.name.clone()).or_default();
            if *ifindex != nic.ifindex {
                v.clear();
                *ifindex = nic.ifindex;
            }
            v.push(nic.point);
            if v.len() > 60 {
                v.remove(0);
            }
        }
        self.gpus
            .retain(|id, _| s.hw.gpus.iter().any(|g| g.id == *id));
        for gpu in &s.hw.gpus {
            let v = self.gpus.entry(gpu.id.clone()).or_default();
            v.push(gpu.point.clone());
            if v.len() > 60 {
                v.remove(0);
            }
        }
        if self.history.len() > 60 {
            self.history.remove(0);
        }
        let current = s
            .rows
            .iter()
            .find(|r| Some((r.pid, r.start)) == self.selected);
        if let Some(r) = current {
            self.trace.push([r.cpu, r.rss_kib.map(|v| v as f64)]);
            if self.trace.len() > 60 {
                self.trace.remove(0);
            }
        }
    }

    fn release_ctrl_pause(&mut self) -> bool {
        if !self.ctrl_pause_held {
            return false;
        }
        self.ctrl_pause_held = false;
        if let Some(pending) = self.pending_sample.take() {
            self.apply_main_display_sample(pending);
        }
        true
    }

    fn on_window_deactivated(&mut self, cx: &mut Context<Self>) {
        self.window_active = false;
        let mut changed = false;
        if self.held_modifiers != Modifiers::default() {
            self.held_modifiers = Modifiers::default();
            changed = true;
        }
        if self.release_ctrl_pause() {
            changed = true;
        }
        if self.settings_ui.hotkey_recording.take().is_some() {
            self.global_hotkey.set_suspended(false);
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn release_hidden_memory_caches(&mut self, cx: &mut Context<Self>) {
        self.services_ui.release_caches();
        self.startup_ui.release_caches();
        self.connections_ui.release_caches();
        self.history_ui.release_caches();
        self.settings_ui.release_caches();
        self.components_ui.release_caches();
        self.icons.clear_cache();
        if let Ok(mut collector) = self.service_collector.try_lock() {
            collector.clear_caches();
        }
        if let Ok(mut collector) = self.startup_collector.try_lock() {
            collector.clear_caches();
        }
        let keep = if self.component_settings.taskbar.enabled {
            16
        } else {
            0
        };
        self.icon_cache
            .update(cx, |cache, cx| cache.trim_to(keep, cx));
        crate::memory_tuning::trim_now();
        self.memory_released_while_hidden = true;
    }

    fn check_hidden_memory_release(&mut self, cx: &mut Context<Self>) {
        if self.window_open && !self.window_minimized {
            return;
        }
        // Wait for the renderer to drop the old surface. Coalesce rapid popup closes
        // and return unused heap pages off the UI thread without evicting live caches.
        if !self.window_open
            && self.taskbar_popup.is_none()
            && self
                .background_trim_pending
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.background_trim_pending = None;
            cx.background_executor()
                .spawn(async {
                    crate::memory_tuning::trim_now();
                })
                .detach();
        }
        if self.memory_released_while_hidden {
            return;
        }
        let Some(minutes) = self.app_settings.hide_release_memory_minutes else {
            return;
        };
        let Some(since) = self.hidden_since else {
            return;
        };
        if since.elapsed() >= Duration::from_secs(u64::from(minutes).saturating_mul(60)) {
            self.release_hidden_memory_caches(cx);
        }
    }

    fn on_window_minimized(&mut self, cx: &mut Context<Self>) {
        if !self.window_open || self.window_minimized {
            return;
        }
        self.window_minimized = true;
        self.clear_npu_monitor();
        if self.hidden_since.is_none() {
            self.hidden_since = Some(Instant::now());
            self.memory_released_while_hidden = false;
        }
        if self.app_settings.hide_release_memory_minutes == Some(0) {
            self.release_hidden_memory_caches(cx);
        }
    }

    fn on_window_restored(&mut self, cx: &mut Context<Self>) {
        if !self.window_minimized {
            return;
        }
        self.window_minimized = false;
        self.hidden_since = None;
        self.background_trim_pending = None;
        self.memory_released_while_hidden = false;
        self.sample_wake_gen = self.sample_wake_gen.wrapping_add(1);
        cx.notify();
    }

    fn on_window_hidden(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Settings {
            self.commit_settings_number_input(cx);
        }
        self.window_open = false;
        self.clear_npu_monitor();
        self.background_trim_pending = Some(Instant::now());
        self.window_active = false;
        self.window_minimized = false;
        if self.hidden_since.is_none() {
            self.hidden_since = Some(Instant::now());
            self.memory_released_while_hidden = false;
        }
        self.held_modifiers = Modifiers::default();
        self.release_ctrl_pause();
        self.pending_sample = None;
        self.run_task_modal = None;
        self.global_hotkey.set_suspended(false);
        self.blur_search();
        self.held = false;
        self.scrollbar_held.set(false);
        self.menu = false;
        self.process_context_menu = None;
        self.cpu_ui.menu = None;
        self.gpu_ui.clear_transient();
        self.services_ui.clear_transient();
        self.startup_ui.clear_transient();
        self.connections_ui.clear_transient();
        self.components_ui.clear_transient();
        self.settings_ui.clear_transient();
        self.about_ui.clear_transient();
        if self.app_settings.hide_release_memory_minutes == Some(0) {
            self.release_hidden_memory_caches(cx);
        }
    }

    pub(super) fn remember_window_size(&mut self, window: &Window) {
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }
        let viewport = window.viewport_size();
        let w = f32::from(viewport.width);
        let h = f32::from(viewport.height);
        if w.is_finite() && h.is_finite() && w >= 100.0 && h >= 100.0 {
            self.window_size = viewport;
        }
    }
}

mod about_page;
mod components_page;
mod connections_page;
mod cpu_details;
mod cpu_page;
mod disk_health;
mod disk_page;
mod gpu_page;
mod history_page;
mod icon_cache;
mod memory_page;
mod network_page;
mod performance;
mod services_page;
mod settings_page;
mod startup_page;
mod surface;
mod text_input;
mod theme;
const SEARCH_CARET_BLINK: Duration = Duration::from_millis(530);

#[derive(Clone, Debug)]
pub(super) struct ProcessContextMenu {
    pub pid: u32,
    pub start: u64,
    pub name: String,
    pub uid: u32,
    pub group_targets: Vec<EndProcessTarget>,
    pub position: Point<Pixels>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SearchCaret {
    active: bool,
    visible: bool,
    generation: u64,
}

impl SearchCaret {
    fn focus(&mut self) -> u64 {
        self.active = true;
        self.visible = true;
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn keep_lit(&mut self) -> Option<u64> {
        if !self.active {
            return None;
        }
        self.visible = true;
        self.generation = self.generation.wrapping_add(1);
        Some(self.generation)
    }

    fn blur(&mut self) -> bool {
        let changed = self.active || self.visible;
        self.active = false;
        self.visible = false;
        if changed {
            self.generation = self.generation.wrapping_add(1);
        }
        changed
    }

    fn tick(&mut self, generation: u64) -> bool {
        if !self.active || self.generation != generation {
            return false;
        }
        self.visible = !self.visible;
        true
    }

    pub(super) fn is_visible(self) -> bool {
        self.active && self.visible
    }
}

fn rate(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), crate::units::format_byte_rate)
}
fn number(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), |v| v.to_string())
}
fn memory(row: &Row) -> String {
    row.rss_kib
        .map_or_else(|| "—".into(), crate::units::format_kib_mb)
}
fn horizontal() -> gpui::Div {
    div().flex().items_center()
}
fn column() -> gpui::Div {
    div().flex().flex_col()
}
fn label(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or("—").to_owned()
}
mod columns;
use columns::cell;
fn order(rows: &[Row], sort: usize, descending: bool) -> Vec<usize> {
    let mut indices: Vec<_> = (0..rows.len()).collect();
    indices.sort_unstable_by(|&i, &j| {
        let (a, b) = (&rows[i], &rows[j]);
        let cmp = match sort {
            0 => a.name.cmp(&b.name),
            1 => a.pid.cmp(&b.pid),
            2 => a.threads.cmp(&b.threads),
            5..=7 => a.io[sort - 5]
                .partial_cmp(&b.io[sort - 5])
                .unwrap_or(std::cmp::Ordering::Equal),
            8 => a
                .gpu
                .partial_cmp(&b.gpu)
                .unwrap_or(std::cmp::Ordering::Equal),
            10 => a.fds.cmp(&b.fds),
            3 => a
                .cpu
                .partial_cmp(&b.cpu)
                .unwrap_or(std::cmp::Ordering::Equal),
            _ => a.rss_kib.cmp(&b.rss_kib),
        };
        (if descending { cmp.reverse() } else { cmp }).then(a.pid.cmp(&b.pid))
    });
    indices
}

fn process_pill(text: String, bg: u32, fg: u32, border: Option<u32>) -> gpui::Div {
    let mut pill = div()
        .flex_shrink_0()
        .rounded_full()
        .px(theme::spx(5.))
        .py(px(1.))
        .bg(rgb(bg))
        .text_size(theme::fpx(10.5))
        .line_height(theme::fpx(13.))
        .text_color(rgb(fg))
        .child(text);
    if let Some(edge) = border {
        pill = pill.border_1().border_color(rgb(edge));
    }
    pill
}

fn leak_pill(
    id: (&'static str, usize),
    label_text: String,
    tip_text: String,
    p: theme::Palette,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .rounded_full()
        .px(theme::spx(5.))
        .py(px(1.))
        .border_1()
        .border_color(rgb(p.amber_edge))
        .bg(rgb(p.badge_warn_bg))
        .text_size(theme::fpx(10.5))
        .line_height(theme::fpx(13.))
        .text_color(rgb(p.badge_warn_fg))
        .tooltip(move |_, cx| {
            cx.new(|_| services_page::ServiceTip(tip_text.clone()))
                .into()
        })
        .child(label_text)
}

fn process_user_display(row: &Row) -> String {
    if row.user.is_empty() {
        row.uid.map_or_else(|| "unknown".into(), |u| u.to_string())
    } else {
        row.user.clone()
    }
}

fn row_matches_process_query(row: &Row, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || row.name.to_lowercase().contains(&query)
        || row.executable.to_lowercase().contains(&query)
        || row.service.to_lowercase().contains(&query)
        || row.pid.to_string().contains(&query)
}

fn has_hidden_system_process_match(
    rows: &[Row],
    hide_system: bool,
    hide_rules: &crate::settings::ProcessHideRules,
    query: &str,
) -> bool {
    hide_system
        && rows.iter().any(|r| {
            hide_rules.should_hide(&r.name, &r.executable, r.is_system)
                && row_matches_process_query(r, query)
        })
}

fn filter_process_indices(
    view: &View,
    rows: &[Row],
    hide_rules: &crate::settings::ProcessHideRules,
    mut sorted: Vec<usize>,
) -> Vec<usize> {
    let key = |i: usize| (rows[i].pid, rows[i].start);
    sorted.sort_by_key(|&i| !view.favorites.contains(&key(i)));
    if view.hide_idle && view.query.is_empty() {
        sorted.retain(|&i| rows[i].rss_kib.is_some());
    }
    if view.hide_system {
        sorted.retain(|&i| {
            let r = &rows[i];
            !hide_rules.should_hide(&r.name, &r.executable, r.is_system)
        });
    }
    sorted
}

#[cfg(test)]
fn resolve_selected_visible_process_target(
    selected_id: (u32, u64),
    view: &View,
    rows: &[Row],
    hide_rules: &crate::settings::ProcessHideRules,
    sorted: Vec<usize>,
    group_by_user: bool,
) -> Option<(String, EndProcessTarget)> {
    let sorted = filter_process_indices(view, rows, hide_rules, sorted);
    let entries = view.entries_grouped(rows, sorted, group_by_user);
    entries.into_iter().find_map(|e| match e {
        GroupedEntry::Process(entry) => {
            let r = &rows[entry.index];
            ((r.pid, r.start) == selected_id).then(|| {
                (
                    r.name.clone(),
                    EndProcessTarget {
                        pid: r.pid,
                        start_time: r.start,
                        name: r.name.clone(),
                        uid: r.uid.unwrap_or(u32::MAX),
                    },
                )
            })
        }
        GroupedEntry::UserHeader { .. } => None,
    })
}

impl Monitor {
    fn group_by_user_active(&self) -> bool {
        match self.app_settings.group_by_user {
            crate::settings::GroupByUserMode::Always => true,
            crate::settings::GroupByUserMode::Never => false,
            crate::settings::GroupByUserMode::Auto => self.sample.logged_in_users > 1,
        }
    }

    fn visible_process_entries(&self) -> Vec<GroupedEntry> {
        let rows = &self.sample.rows;
        let mut sorted = order(rows, self.sort, self.descending);
        if self.order_held() && !self.positions.is_empty() {
            sorted.sort_by_key(|&i| {
                self.positions
                    .get(&(rows[i].pid, rows[i].start))
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
        let sorted =
            filter_process_indices(&self.view, rows, &self.app_settings.hide_rules, sorted);
        self.view
            .entries_grouped(rows, sorted, self.group_by_user_active())
    }

    fn selected_visible_process_end_targets(
        &self,
        include_expanded_group: bool,
    ) -> Option<(String, Vec<EndProcessTarget>)> {
        let selected_id = self.selected?;
        let rows = &self.sample.rows;
        let mut sorted = order(rows, self.sort, self.descending);
        if self.order_held() && !self.positions.is_empty() {
            sorted.sort_by_key(|&i| {
                self.positions
                    .get(&(rows[i].pid, rows[i].start))
                    .copied()
                    .unwrap_or(usize::MAX)
            });
        }
        let sorted =
            filter_process_indices(&self.view, rows, &self.app_settings.hide_rules, sorted);
        let group_by_user = self.group_by_user_active();
        let entries = self
            .view
            .entries_grouped(rows, sorted.clone(), group_by_user);

        let selected_entry = entries.iter().find_map(|e| match e {
            GroupedEntry::Process(entry) => {
                let r = &rows[entry.index];
                ((r.pid, r.start) == selected_id).then_some((entry, r))
            }
            GroupedEntry::UserHeader { .. } => None,
        })?;

        let (entry, r) = selected_entry;
        let apps_group = self.view.apps
            && self.view.query.trim().is_empty()
            && entry.branch
            && (include_expanded_group || !self.view.expanded.contains(&r.name));
        if apps_group {
            let user_key = if group_by_user {
                process_user_display(r)
            } else {
                String::new()
            };
            let targets: Vec<EndProcessTarget> = sorted
                .into_iter()
                .filter_map(|idx| {
                    let row = &rows[idx];
                    let same_user = !group_by_user || process_user_display(row) == user_key;
                    (same_user && row.name == r.name).then(|| EndProcessTarget {
                        pid: row.pid,
                        start_time: row.start,
                        name: row.name.clone(),
                        uid: row.uid.unwrap_or(u32::MAX),
                    })
                })
                .collect();
            if !targets.is_empty() {
                return Some((r.name.clone(), targets));
            }
        }

        Some((
            r.name.clone(),
            vec![EndProcessTarget {
                pid: r.pid,
                start_time: r.start,
                name: r.name.clone(),
                uid: r.uid.unwrap_or(u32::MAX),
            }],
        ))
    }

    fn copy_selected_process(&mut self, details: bool, cx: &mut Context<Self>) {
        let Some(selected_id) = self.selected else {
            return;
        };
        let entries = self.visible_process_entries();
        let rows = &self.sample.rows;
        let Some(r) = entries.into_iter().find_map(|e| match e {
            GroupedEntry::Process(entry) => {
                let r = &rows[entry.index];
                ((r.pid, r.start) == selected_id).then_some(r)
            }
            GroupedEntry::UserHeader { .. } => None,
        }) else {
            return;
        };

        if !details {
            cx.write_to_clipboard(ClipboardItem::new_string(r.name.clone()));
            let what = label(&self.actions_l10n["copyWhat"]["name"]);
            let msg = label(&self.actions_l10n["copied"]).replace("{what}", &what);
            self.show_toast(msg, false, cx);
            return;
        }

        let details_text = format_process_details(
            r,
            &self.columns,
            &self.common,
            &self.shell,
            &self.services_l10n,
            &self.startup_l10n,
            &crate::i18n::value(LocaleFile::History),
        );
        cx.write_to_clipboard(ClipboardItem::new_string(details_text));
        self.show_toast(crate::settings::tr("copiedDetails").to_owned(), false, cx);
    }

    fn move_process_selection(
        &mut self,
        delta: isize,
        jump_end: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let entries = self.visible_process_entries();
        let rows = &self.sample.rows;
        let process_positions: Vec<(usize, (u32, u64))> = entries
            .iter()
            .enumerate()
            .filter_map(|(pos, e)| match e {
                GroupedEntry::Process(entry) => {
                    let r = &rows[entry.index];
                    Some((pos, (r.pid, r.start)))
                }
                GroupedEntry::UserHeader { .. } => None,
            })
            .collect();
        if process_positions.is_empty() {
            return;
        }
        let len = process_positions.len();
        let cur = self
            .selected
            .and_then(|sel| process_positions.iter().position(|&(_, id)| id == sel));
        let next = match jump_end {
            Some(false) => 0,
            Some(true) => len - 1,
            None => match cur {
                Some(idx) => (idx as isize + delta).clamp(0, (len - 1) as isize) as usize,
                None => {
                    if delta < 0 {
                        len - 1
                    } else {
                        0
                    }
                }
            },
        };
        let (entry_idx, id) = process_positions[next];
        if self.selected != Some(id) {
            self.trace.clear();
            self.selected = Some(id);
        }
        self.scroll
            .scroll_to_item(entry_idx, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn handle_process_left_right(&mut self, expand: bool, cx: &mut Context<Self>) {
        if !self.view.query.trim().is_empty() {
            return;
        }
        let Some(selected_id) = self.selected else {
            return;
        };
        let entries = self.visible_process_entries();
        let rows = &self.sample.rows;
        let Some((pos, entry)) = entries.iter().enumerate().find_map(|(pos, e)| match e {
            GroupedEntry::Process(entry) => {
                let r = &rows[entry.index];
                ((r.pid, r.start) == selected_id).then_some((pos, entry))
            }
            GroupedEntry::UserHeader { .. } => None,
        }) else {
            return;
        };
        let r = &rows[entry.index];

        if self.view.apps {
            if entry.branch {
                if expand {
                    if !self.view.expanded.contains(&r.name) {
                        self.view.expanded.insert(r.name.clone());
                        cx.notify();
                    } else if pos + 1 < entries.len()
                        && let GroupedEntry::Process(child) = &entries[pos + 1]
                        && child.depth > entry.depth
                    {
                        let cr = &rows[child.index];
                        self.trace.clear();
                        self.selected = Some((cr.pid, cr.start));
                        self.scroll.scroll_to_item(pos + 1, ScrollStrategy::Nearest);
                        cx.notify();
                    }
                } else if self.view.expanded.remove(&r.name) {
                    cx.notify();
                }
            } else if !expand && entry.depth > 0 {
                if let Some((parent_pos, parent_id)) = entries[..pos]
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(i, e)| match e {
                        GroupedEntry::Process(pe) if pe.depth == 0 => {
                            let pr = &rows[pe.index];
                            Some((i, (pr.pid, pr.start)))
                        }
                        _ => None,
                    })
                {
                    self.trace.clear();
                    self.selected = Some(parent_id);
                    self.scroll
                        .scroll_to_item(parent_pos, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            return;
        }

        if self.view.tree {
            let id = (r.pid, r.start);
            if expand {
                if entry.branch && self.view.collapsed.remove(&id) {
                    cx.notify();
                } else if pos + 1 < entries.len()
                    && let GroupedEntry::Process(child) = &entries[pos + 1]
                    && child.depth > entry.depth
                {
                    let cr = &rows[child.index];
                    self.trace.clear();
                    self.selected = Some((cr.pid, cr.start));
                    self.scroll.scroll_to_item(pos + 1, ScrollStrategy::Nearest);
                    cx.notify();
                }
            } else if entry.branch && !self.view.collapsed.contains(&id) {
                self.view.collapsed.insert(id);
                cx.notify();
            } else if entry.depth > 0
                && let Some((parent_pos, parent_id)) = entries[..pos]
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(i, e)| match e {
                        GroupedEntry::Process(pe) if pe.depth < entry.depth => {
                            let pr = &rows[pe.index];
                            Some((i, (pr.pid, pr.start)))
                        }
                        _ => None,
                    })
            {
                self.trace.clear();
                self.selected = Some(parent_id);
                self.scroll
                    .scroll_to_item(parent_pos, ScrollStrategy::Nearest);
                cx.notify();
            }
        }
    }

    fn table(
        &mut self,
        cx: &mut Context<Self>,
        wide: bool,
        width: f32,
    ) -> (gpui::Div, Option<crate::process_view::Identity>) {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let s = self.sample.clone();
        let mut sorted = order(&s.rows, self.sort, self.descending);
        let key = |i: usize| (s.rows[i].pid, s.rows[i].start);
        if self.order_held() && !self.positions.is_empty() {
            sorted.sort_by_key(|&i| self.positions.get(&key(i)).copied().unwrap_or(usize::MAX));
        } else if s.cpu.is_some() {
            self.positions = sorted
                .iter()
                .enumerate()
                .map(|(pos, &i)| (key(i), pos))
                .collect();
        }
        let sorted =
            filter_process_indices(&self.view, &s.rows, &self.app_settings.hide_rules, sorted);
        let total = sorted.len();
        let group_by_user = self.group_by_user_active();
        let mut group_targets_by_name: std::collections::HashMap<
            (String, String),
            Vec<EndProcessTarget>,
        > = std::collections::HashMap::new();
        if self.view.apps && self.view.query.trim().is_empty() {
            for &i in &sorted {
                let r = &s.rows[i];
                let user_key = if group_by_user {
                    process_user_display(r)
                } else {
                    String::new()
                };
                group_targets_by_name
                    .entry((user_key, r.name.clone()))
                    .or_default()
                    .push(EndProcessTarget {
                        pid: r.pid,
                        start_time: r.start,
                        name: r.name.clone(),
                        uid: r.uid.unwrap_or(u32::MAX),
                    });
            }
        }
        let entries = self.view.entries_grouped(&s.rows, sorted, group_by_user);
        let chosen = entries.iter().find_map(|e| match e {
            GroupedEntry::Process(entry) => {
                let r = &s.rows[entry.index];
                (Some((r.pid, r.start)) == self.selected).then_some(r)
            }
            GroupedEntry::UserHeader { .. } => None,
        });
        let selected = chosen.map(|r| (r.pid, r.start));
        let visible_process_count = if self.view.query.trim().is_empty() {
            total
        } else {
            entries
                .iter()
                .filter(|e| matches!(e, GroupedEntry::Process(_)))
                .count()
        };
        let threads = label(&self.shell["status"]["threads"]);
        let mem = label(&self.common["resource"]["memory"]);
        let panel_w = 346. * scale;
        let ids = columns::visible(width - 42. * scale - if wide { panel_w } else { 0. });
        let head = self.headings(&ids, visible_process_count, cx);
        let mut content = horizontal()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(rgb(p.edge))
            .rounded_lg()
            .overflow_hidden()
            .bg(gpui::rgba(p.card_subtle_rgba));
        let mut detail = column()
            .id("details")
            .overflow_y_scroll()
            .w(px(panel_w))
            .flex_shrink_0()
            .border_l_1()
            .border_color(rgb(p.edge))
            .h_full()
            .bg(rgb(p.panel))
            .rounded_lg()
            .p_4()
            .gap_3();
        if let Some(r) = chosen {
            let busy = self.connections_ui.busy;
            let target_name = r.name.clone();
            let target = EndProcessTarget {
                pid: r.pid,
                start_time: r.start,
                name: r.name.clone(),
                uid: r.uid.unwrap_or(u32::MAX),
            };
            detail = detail
                .child(
                    div()
                        .text_size(theme::fpx(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(rgb(p.ink))
                        .child(r.name.clone()),
                )
                .child(
                    horizontal()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_color(rgb(p.muted))
                                .child(format!("PID  {}", r.pid)),
                        )
                        .child(
                            horizontal()
                                .id("detail-end-process")
                                .justify_center()
                                .gap(theme::spx(5.))
                                .px(theme::spx(10.))
                                .py(theme::spx(4.))
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(p.red_edge))
                                .bg(rgb(p.red_bg))
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(if busy { p.disabled } else { p.red }))
                                .child(surface::glyph_colored(
                                    "end_circle",
                                    13. * scale,
                                    if busy { p.disabled } else { p.red },
                                ))
                                .child(label(&self.common["endProcess"]))
                                .when(!busy, |d| {
                                    d.cursor_pointer().hover(|h| h.opacity(0.88)).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.request_end_process(
                                                target_name.clone(),
                                                vec![target.clone()],
                                                cx,
                                            );
                                        }),
                                    )
                                }),
                        ),
                )
                .when(!r.executable.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(theme::fpx(11.5))
                            .text_color(rgb(p.muted))
                            .font_family(theme::mono_font())
                            .truncate()
                            .child(r.executable.clone()),
                    )
                });
            for (key, value, color) in [
                ("CPU".to_string(), percent(r.cpu), p.colors[0]),
                (mem, memory(r), p.colors[1]),
                ("GPU".to_string(), percent(r.gpu), p.colors[4]),
                (threads, number(r.threads), p.ink),
                (self.parent.clone(), number(r.parent), p.ink),
            ] {
                detail = detail.child(
                    horizontal()
                        .justify_between()
                        .border_t_1()
                        .border_color(rgb(p.edge))
                        .pt_3()
                        .child(div().text_color(rgb(p.muted)).child(key))
                        .child(div().text_color(rgb(color)).child(value)),
                );
                if color == p.colors[0] || color == p.colors[1] {
                    let index = usize::from(color == p.colors[1]);
                    let samples: Vec<_> = self.trace.iter().map(|v| v[index]).collect();
                    let limit = samples.iter().flatten().copied().fold(1., f64::max) * 1.1;
                    detail = detail.child(
                        div()
                            .h(theme::spx(72.))
                            .flex_shrink_0()
                            .child(chart(samples, color, limit, true)),
                    );
                }
            }
            if let Some(parent_row) = s.rows.iter().find(|row| Some(row.pid as u64) == r.parent) {
                detail = detail.child(
                    div()
                        .text_right()
                        .truncate()
                        .text_color(rgb(p.muted))
                        .child(parent_row.name.clone()),
                );
            }
        }
        if chosen.is_none() {
            detail = self.overview(cx);
        }

        if entries.is_empty() {
            let empty_body = if has_hidden_system_process_match(
                &s.rows,
                self.view.hide_system,
                &self.app_settings.hide_rules,
                &self.view.query,
            ) {
                column()
                    .p_4()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .text_color(rgb(p.muted))
                            .child(label(&self.processes_l10n["visibility"]["empty"])),
                    )
                    .child(
                        div()
                            .id("clear-process-visibility")
                            .cursor_pointer()
                            .px_3()
                            .py(theme::spx(5.))
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.edge_strong))
                            .bg(gpui::rgba(p.button_bg_rgba))
                            .hover(move |h| h.bg(rgb(p.button_hover)))
                            .text_size(theme::fpx(12.))
                            .text_color(rgb(p.blue))
                            .child(label(&self.processes_l10n["visibility"]["clear"]))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view.hide_system = false;
                                this.view.hide_idle = false;
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            } else {
                div()
                    .p_4()
                    .truncate()
                    .text_color(rgb(p.muted))
                    .child(self.empty.replace("{query}", &self.view.query))
                    .into_any_element()
            };
            return (
                content
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(head)
                            .child(empty_body),
                    )
                    .when(wide, |d| d.child(detail)),
                None,
            );
        }

        let view = cx.entity().downgrade();
        let apps = self.view.apps;
        let expanded = self.view.expanded.clone();
        let tree = (self.view.tree || apps) && self.view.query.trim().is_empty();
        let collapsed = self.view.collapsed.clone();
        let icons = self.icons.clone();
        let icon_cache = self.icon_cache.clone();
        let logo = self.logo.clone();
        let user_group_tmpl = label(&self.processes_l10n["userGroup"]);
        let leak_enabled = self.app_settings.resource_leak_alert;
        let leak_fd_label = label(&self.processes_l10n["leak"]["fd"]);
        let leak_fd_tip = label(&self.processes_l10n["leak"]["fdTip"]);
        let leak_child_label = label(&self.processes_l10n["leak"]["children"]);
        let leak_child_tip = label(&self.processes_l10n["leak"]["childrenTip"]);
        let badges_cfg = self.app_settings.name_badges;
        let badge_root = label(&self.processes_l10n["badges"]["root"]);
        let badge_suspended = label(&self.processes_l10n["badges"]["suspended"]);
        let badge_zombie = label(&self.processes_l10n["badges"]["zombie"]);
        let badge_flatpak = label(&self.processes_l10n["badges"]["flatpak"]);
        let badge_snap = label(&self.processes_l10n["badges"]["snap"]);
        let badge_container = label(&self.processes_l10n["badges"]["container"]);
        let badge_wine = label(&self.processes_l10n["badges"]["wine"]);
        let badge_service = label(&self.processes_l10n["badges"]["service"]);
        let badge_kernel = label(&self.processes_l10n["badges"]["kernel"]);
        let leak_alerts: std::collections::HashMap<(u32, u64), crate::leak::LeakAlert> =
            if leak_enabled {
                entries
                    .iter()
                    .filter_map(|e| match e {
                        GroupedEntry::Process(entry) => {
                            let r = &s.rows[entry.index];
                            let id = (r.pid, r.start);
                            self.leak_tracker.alert(id).map(|alert| (id, alert))
                        }
                        GroupedEntry::UserHeader { .. } => None,
                    })
                    .collect()
            } else {
                Default::default()
            };
        let ids_tail: Vec<usize> = ids.iter().skip(1).copied().collect();

        let favorites = self.view.favorites.clone();
        let list = uniform_list("processes", entries.len(), move |range, _, _| {
            range
                .map(|i| match &entries[i] {
                    GroupedEntry::UserHeader {
                        user,
                        count,
                        cpu,
                        rss_kib,
                        collapsed,
                    } => {
                        let toggle = view.clone();
                        let user_name = user.clone();
                        let label_text = user_group_tmpl
                            .replace("{user}", user)
                            .replace("{count}", &count.to_string());
                        let cpu_val = *cpu;
                        let rss_val = *rss_kib;
                        let is_collapsed = *collapsed;
                        horizontal()
                            .id(("user-hdr", i))
                            .h(theme::row_height(30.))
                            .w_full()
                            .px(theme::spx(6.))
                            .bg(rgb(p.table_header_bg))
                            .border_b_1()
                            .border_color(rgb(p.edge))
                            .hover(move |d| d.bg(rgb(p.row_hover)))
                            .cursor_pointer()
                            .child(
                                cell(0)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(surface::glyph_colored(
                                        if is_collapsed {
                                            "chevron_right"
                                        } else {
                                            "chevron_down"
                                        },
                                        13. * scale,
                                        p.muted,
                                    ))
                                    .child(surface::glyph_colored("users", 14. * scale, p.muted))
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(p.ink))
                                            .child(label_text),
                                    ),
                            )
                            .children(ids_tail.iter().map(|&col_id| {
                                let text = match col_id {
                                    3 => {
                                        if cpu_val == 0.0 {
                                            "0%".into()
                                        } else {
                                            format!("{cpu_val:.1}%")
                                        }
                                    }
                                    4 => format!("{:.1} MB", rss_val as f64 * 0.001024),
                                    _ => String::new(),
                                };
                                cell(col_id)
                                    .line_height(theme::fpx(20.))
                                    .text_size(theme::fpx(12.))
                                    .text_color(rgb(p.muted))
                                    .child(text)
                            }))
                            .on_click(move |_, _, cx| {
                                let _ = toggle.update(cx, |this, cx| {
                                    if !this.view.collapsed_users.insert(user_name.clone()) {
                                        this.view.collapsed_users.remove(&user_name);
                                    }
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                    }
                    GroupedEntry::Process(entry) => {
                        let r = &s.rows[entry.index];
                        let toggle = view.clone();
                        let icon = if r.pid == std::process::id() {
                            Some(img(logo.clone()))
                        } else {
                            icons
                                .get(&r.name)
                                .map(|path| img(path).image_cache(&icon_cache))
                        };
                        let branch = entry.branch;
                        let name = r.name.clone();
                        let folded = if apps {
                            !expanded.contains(&name)
                        } else {
                            collapsed.contains(&(r.pid, r.start))
                        };
                        let id = (r.pid, r.start);
                        let row_view = view.clone();
                        let ctx_view = view.clone();
                        let row_uid = r.uid.unwrap_or(u32::MAX);
                        let row_name = r.name.clone();
                        let group_targets = if apps && branch {
                            let user_key = if group_by_user {
                                process_user_display(r)
                            } else {
                                String::new()
                            };
                            group_targets_by_name
                                .get(&(user_key, r.name.clone()))
                                .cloned()
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        let alert = leak_alerts.get(&id).copied();

                        let mut badge_pills: Vec<gpui::AnyElement> = Vec::new();
                        if badges_cfg.elevated && r.badges.has(ProcessBadges::ELEVATED) {
                            badge_pills.push(
                                process_pill(
                                    badge_root.clone(),
                                    p.badge_root_bg,
                                    p.badge_root_fg,
                                    None,
                                )
                                .into_any_element(),
                            );
                        }
                        if badges_cfg.suspended {
                            if r.badges.has(ProcessBadges::ZOMBIE) {
                                badge_pills.push(
                                    process_pill(
                                        badge_zombie.clone(),
                                        p.badge_warn_bg,
                                        p.badge_warn_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if r.badges.has(ProcessBadges::SUSPENDED) {
                                badge_pills.push(
                                    process_pill(
                                        badge_suspended.clone(),
                                        p.badge_warn_bg,
                                        p.badge_warn_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                        }
                        if badges_cfg.sandbox {
                            if r.badges.has(ProcessBadges::FLATPAK) {
                                badge_pills.push(
                                    process_pill(
                                        badge_flatpak.clone(),
                                        p.badge_info_bg,
                                        p.badge_info_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if r.badges.has(ProcessBadges::SNAP) {
                                badge_pills.push(
                                    process_pill(
                                        badge_snap.clone(),
                                        p.badge_info_bg,
                                        p.badge_info_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if r.badges.has(ProcessBadges::CONTAINER) {
                                badge_pills.push(
                                    process_pill(
                                        badge_container.clone(),
                                        p.badge_info_bg,
                                        p.badge_info_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if r.badges.has(ProcessBadges::WINE) {
                                badge_pills.push(
                                    process_pill(
                                        badge_wine.clone(),
                                        p.badge_info_bg,
                                        p.badge_info_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                        }
                        if badges_cfg.service {
                            if r.badges.has(ProcessBadges::SERVICE) {
                                badge_pills.push(
                                    process_pill(
                                        badge_service.clone(),
                                        p.badge_neutral_bg,
                                        p.badge_neutral_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if r.badges.has(ProcessBadges::KERNEL) {
                                badge_pills.push(
                                    process_pill(
                                        badge_kernel.clone(),
                                        p.badge_neutral_bg,
                                        p.badge_neutral_fg,
                                        None,
                                    )
                                    .into_any_element(),
                                );
                            }
                        }
                        if let Some(alert) = alert {
                            if let Some((current, delta)) = alert.fd_leak {
                                let tip = leak_fd_tip
                                    .replace("{current}", &current.to_string())
                                    .replace("{delta}", &delta.to_string());
                                badge_pills.push(
                                    leak_pill(
                                        ("leak-fd", r.pid as usize),
                                        leak_fd_label.clone(),
                                        tip,
                                        p,
                                    )
                                    .into_any_element(),
                                );
                            }
                            if let Some((children, zombies)) = alert.child_leak {
                                let tip = leak_child_tip
                                    .replace("{children}", &children.to_string())
                                    .replace("{zombies}", &zombies.to_string());
                                badge_pills.push(
                                    leak_pill(
                                        ("leak-child", r.pid as usize),
                                        leak_child_label.clone(),
                                        tip,
                                        p,
                                    )
                                    .into_any_element(),
                                );
                            }
                        }

                        horizontal()
                            .id(("pid", r.pid as usize))
                            .h(theme::row_height(30.))
                            .w_full()
                            .px(theme::spx(6.))
                            .when(selected == Some(id), |d| d.bg(rgb(p.row_selected)))
                            .when(selected != Some(id), |d| {
                                d.hover(move |d| d.bg(rgb(p.row_hover)))
                            })
                            .cursor_pointer()
                            .child(
                                cell(0)
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .when(group_by_user, |d| d.pl(theme::spx(12.)))
                                    .when(tree, |d| {
                                        d.pl(theme::spx(entry.depth.min(10) as f32 * 15.)).child(
                                            div()
                                                .w(theme::spx(15.))
                                                .flex_shrink_0()
                                                .text_center()
                                                .when(branch, |d| {
                                                    d.text_color(rgb(p.muted)).child(if folded {
                                                        "›"
                                                    } else {
                                                        "⌄"
                                                    })
                                                })
                                                .id(("branch", r.pid as usize))
                                                .on_click(move |_, _, cx| {
                                                    if !branch {
                                                        return;
                                                    }
                                                    cx.stop_propagation();
                                                    let _ = toggle.update(cx, |this, cx| {
                                                        if apps {
                                                            if !this
                                                                .view
                                                                .expanded
                                                                .insert(name.clone())
                                                            {
                                                                this.view.expanded.remove(&name);
                                                            }
                                                        } else if !this.view.collapsed.insert(id) {
                                                            this.view.collapsed.remove(&id);
                                                        }
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                    })
                                    .when(icon.is_none(), |d| {
                                        d.child(
                                            horizontal()
                                                .justify_center()
                                                .size(theme::spx(16.))
                                                .flex_shrink_0()
                                                .rounded_md()
                                                .bg(rgb(p.surface_muted))
                                                .text_size(theme::fpx(11.))
                                                .text_color(rgb(p.colors[r.name.len() % 4]))
                                                .child(
                                                    r.name
                                                        .chars()
                                                        .next()
                                                        .unwrap_or('?')
                                                        .to_uppercase()
                                                        .to_string(),
                                                ),
                                        )
                                    })
                                    .when_some(icon, |d, image| {
                                        d.child(image.size(theme::spx(16.)).flex_shrink_0())
                                    })
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .max_w(gpui::relative(0.6))
                                            .truncate()
                                            .child(r.name.clone()),
                                    )
                                    .when(favorites.contains(&id), |d| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(theme::fpx(13.))
                                                .text_color(rgb(p.blue))
                                                .child("★"),
                                        )
                                    })
                                    .when(apps && branch, |d| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .rounded_full()
                                                .px(theme::spx(6.))
                                                .bg(rgb(p.surface_pill))
                                                .text_size(theme::fpx(11.))
                                                .text_color(rgb(p.ink))
                                                .child(entry.members.to_string()),
                                        )
                                    })
                                    .children(badge_pills)
                                    .child(
                                        div().truncate().text_color(rgb(p.subtle)).child(
                                            r.executable
                                                .rsplit('/')
                                                .next()
                                                .filter(|n| !n.is_empty() && *n != r.name)
                                                .unwrap_or_else(|| {
                                                    if r.service.starts_with("user@")
                                                        || r.service.len() > 50
                                                    {
                                                        ""
                                                    } else {
                                                        &r.service
                                                    }
                                                })
                                                .to_owned(),
                                        ),
                                    ),
                            )
                            .children(ids_tail.iter().map(|&col_id| columns::reading(r, col_id)))
                            .on_click(move |_, _, cx| {
                                let _ = row_view.update(cx, |this, cx| {
                                    this.blur_search();
                                    this.process_context_menu = None;
                                    this.trace.clear();
                                    this.selected = if this.selected == Some(id) {
                                        None
                                    } else {
                                        Some(id)
                                    };
                                    cx.notify();
                                });
                            })
                            .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                                cx.stop_propagation();
                                let _ = ctx_view.update(cx, |this, cx| {
                                    this.blur_search();
                                    if this.selected != Some(id) {
                                        this.trace.clear();
                                        this.selected = Some(id);
                                    }
                                    this.process_context_menu = Some(ProcessContextMenu {
                                        pid: id.0,
                                        start: id.1,
                                        name: row_name.clone(),
                                        uid: row_uid,
                                        group_targets: group_targets.clone(),
                                        position: event.position,
                                    });
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                    }
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .w_full()
        .flex_1();
        content = content.child(
            column()
                .id("hold-order")
                .on_hover(cx.listener(|this, over: &bool, _, cx| {
                    this.held = *over;
                    cx.notify();
                }))
                .h_full()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(head)
                .child(
                    div()
                        .flex()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(list)
                        .child(
                            columns::scrollbar_with_id("processes-scrollbar", self.scroll.clone())
                                .with_active_flag(self.scrollbar_held.clone()),
                        ),
                ),
        );
        (content.when(wide, |d| d.child(detail)), selected)
    }

    fn process_context_menu_view(
        &self,
        menu: ProcessContextMenu,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let viewport = window.viewport_size();
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);
        let menu_w = services_page::MENU_WIDTH * scale;
        let has_group = menu.group_targets.len() > 1;
        let row_count = if has_group { 4 } else { 3 };
        let est_h = row_count as f32 * (30. * scale) + 18. * scale;
        let left = f32::from(menu.position.x)
            .min(vw - menu_w - 14. * scale)
            .max(14. * scale);
        let top = f32::from(menu.position.y)
            .min(vh - est_h - 14. * scale)
            .max(14. * scale);
        let busy = self.connections_ui.busy;

        let single_target = EndProcessTarget {
            pid: menu.pid,
            start_time: menu.start,
            name: menu.name.clone(),
            uid: menu.uid,
        };
        let end_name = menu.name.clone();
        let end_all_name = menu.name.clone();
        let group_targets = menu.group_targets.clone();
        let copy_name = menu.name.clone();
        let rule_name = menu.name.clone();
        let copy_label = label(&self.processes_l10n["menu"]["copyColumn"])
            .replace("{column}", &label(&self.columns["name"]["label"]));

        let mut panel = column()
            .id("proc-context-menu")
            .absolute()
            .top(px(top))
            .left(px(left))
            .w(px(menu_w))
            .p_1()
            .occlude()
            .bg(rgb(p.menu_bg))
            .border_1()
            .border_color(rgb(p.edge_strong))
            .rounded_lg()
            .shadow_md()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.process_context_menu = None;
                cx.notify();
            }));

        panel = panel.child({
            let mut row = horizontal()
                .id(("proc-ctx", 0usize))
                .h(theme::row_height(30.))
                .px_2()
                .gap_2()
                .rounded_md()
                .text_size(theme::fpx(12.5))
                .text_color(rgb(if busy { p.disabled } else { p.red }))
                .child(surface::glyph_colored(
                    "end_circle",
                    14. * scale,
                    if busy { p.disabled } else { p.red },
                ))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(label(&self.common["endProcess"])),
                );
            if !busy {
                row = row
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.menu_hover)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.request_end_process(end_name.clone(), vec![single_target.clone()], cx);
                    }));
            }
            row
        });

        if has_group {
            panel = panel.child({
                let mut row = horizontal()
                    .id(("proc-ctx", 1usize))
                    .h(theme::row_height(30.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .text_size(theme::fpx(12.5))
                    .text_color(rgb(if busy { p.disabled } else { p.red }))
                    .child(surface::glyph_colored(
                        "end_circle",
                        14. * scale,
                        if busy { p.disabled } else { p.red },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(label(&self.actions_l10n["endAll"])),
                    );
                if !busy {
                    row = row
                        .cursor_pointer()
                        .hover(move |h| h.bg(rgb(p.menu_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_end_process(
                                end_all_name.clone(),
                                group_targets.clone(),
                                cx,
                            );
                        }));
                }
                row
            });
        }

        panel = panel
            .child(
                div()
                    .h(px(1.))
                    .my(theme::spx(4.))
                    .mx(theme::spx(6.))
                    .bg(rgb(p.edge)),
            )
            .child(
                horizontal()
                    .id(("proc-ctx", 2usize))
                    .h(theme::row_height(30.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .text_size(theme::fpx(12.5))
                    .text_color(rgb(p.ink))
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.menu_hover)))
                    .child(surface::glyph_colored("copy", 14. * scale, p.ink))
                    .child(div().flex_1().truncate().child(copy_label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.process_context_menu = None;
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_name.clone()));
                        let what = label(&this.actions_l10n["copyWhat"]["name"]);
                        let msg = label(&this.actions_l10n["copied"]).replace("{what}", &what);
                        this.show_toast(msg, false, cx);
                    })),
            )
            .child(
                horizontal()
                    .id(("proc-ctx", 3usize))
                    .h(theme::row_height(30.))
                    .px_2()
                    .gap_2()
                    .rounded_md()
                    .text_size(theme::fpx(12.5))
                    .text_color(rgb(p.ink))
                    .cursor_pointer()
                    .hover(move |h| h.bg(rgb(p.menu_hover)))
                    .child(surface::glyph_colored("bolt", 14. * scale, p.ink))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(crate::settings::tr("ruleAddFromProcess")),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.process_context_menu = None;
                        this.open_or_add_rule_for_process(rule_name.clone(), window, cx);
                    })),
            );

        panel
    }
}

impl Monitor {
    pub(super) fn focus_search(&mut self, cx: &mut Context<Self>) {
        if !self.search {
            self.text_input = Default::default();
        }
        self.release_ctrl_pause();
        self.search = true;
        let generation = self.search_caret.focus();
        self.spawn_search_caret_blink(generation, cx);
    }

    pub(super) fn reset_search_caret(&mut self, cx: &mut Context<Self>) {
        if let Some(generation) = self.search_caret.keep_lit() {
            self.spawn_search_caret_blink(generation, cx);
        }
    }

    pub(super) fn blur_search(&mut self) -> bool {
        let was_search = self.search;
        self.search = false;
        self.search_caret.blur() || was_search
    }

    fn spawn_search_caret_blink(&self, generation: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(SEARCH_CARET_BLINK).await;
                let Ok(keep_running) = view.update(cx, |this, cx| {
                    if !this.search || !this.search_caret.tick(generation) {
                        return false;
                    }
                    cx.notify();
                    true
                }) else {
                    break;
                };
                if !keep_running {
                    break;
                }
            }
        })
        .detach();
    }

    fn switch_page(&mut self, page: Page, cx: &mut Context<Self>) {
        let prev = self.page;
        if prev == Page::Settings && page != Page::Settings {
            self.commit_settings_number_input(cx);
        }
        if prev != page {
            match prev {
                Page::Services => {
                    self.services_ui.release_caches();
                    if let Ok(mut collector) = self.service_collector.try_lock() {
                        collector.clear_caches();
                    }
                    crate::memory_tuning::trim_throttled(Duration::from_secs(15));
                }
                Page::Startup => {
                    self.startup_ui.release_caches();
                    if let Ok(mut collector) = self.startup_collector.try_lock() {
                        collector.clear_caches();
                    }
                    crate::memory_tuning::trim_throttled(Duration::from_secs(15));
                }
                Page::Connections => {
                    self.connections_ui.release_caches();
                    crate::memory_tuning::trim_throttled(Duration::from_secs(15));
                }
                Page::Performance => {
                    self.clear_npu_monitor();
                }
                Page::History => {
                    self.history_ui.release_caches();
                    crate::memory_tuning::trim_throttled(Duration::from_secs(15));
                }
                Page::Settings => {
                    self.settings_ui.release_caches();
                }
                Page::Components => {
                    self.components_ui.release_caches();
                }
                _ => {}
            }
            if matches!(prev, Page::Processes | Page::Connections | Page::Startup) {
                self.icon_cache
                    .update(cx, |cache, cx| cache.trim_to(32, cx));
            }
        }
        self.page = page;
        if prev != page && page == Page::Performance {
            self.sample_wake_gen = self.sample_wake_gen.wrapping_add(1);
        }
        self.release_ctrl_pause();
        self.run_task_modal = None;
        self.process_context_menu = None;
        self.components_ui.clear_transient();
        self.settings_ui.clear_transient();
        self.about_ui.clear_transient();
        self.global_hotkey.set_suspended(false);
        self.history_ui.close_menu();
        self.held = false;
        self.scrollbar_held.set(false);
        self.revealed_disk = None;
        self.network_hover = None;
        self.gpu_ui.clear_transient();
        self.cpu_ui.menu = None;
        self.services_ui.clear_transient();
        self.startup_ui.clear_transient();
        self.connections_ui.clear_transient();
        self.blur_search();
        self.menu = false;
        if page == Page::Services
            && (!self.services_ui.snapshot.loaded
                || (self.services_ui.refresh_in_flight == 0
                    && self
                        .services_ui
                        .last_refresh
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))))
        {
            self.refresh_services(!self.services_ui.snapshot.loaded, cx);
        } else if page == Page::Startup {
            if self.settings_ui.startup_dirty {
                self.settings_ui.startup_dirty = false;
                self.refresh_startup(true, cx);
            } else if !self.startup_ui.snapshot.loaded
                || (self.startup_ui.refresh_in_flight == 0
                    && self
                        .startup_ui
                        .last_refresh
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(5)))
            {
                self.refresh_startup(false, cx);
            }
        } else if page == Page::Connections
            && (!self.connections_ui.snapshot.loaded
                || (self.connections_ui.refresh_in_flight == 0
                    && self
                        .connections_ui
                        .last_refresh
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))))
        {
            self.refresh_connections(false, cx);
        } else if page == Page::Settings {
            self.refresh_settings_autostart();
            self.refresh_permissions_status(cx);
            self.refresh_history_storage_stats(cx);
        } else if page == Page::About {
            if self.settings_ui.permissions.is_none() && !self.settings_ui.permissions_loading {
                self.refresh_permissions_status(cx);
            }
        }
        cx.notify();
    }

    fn apply_service_snapshot(&mut self, snap: ServiceSnapshot, cx: &mut Context<Self>) {
        if let Some(err) = snap.error.as_ref()
            && snap.items.is_empty()
            && self.services_ui.snapshot.loaded
            && !self.services_ui.snapshot.items.is_empty()
        {
            let msg = err.clone();
            self.services_ui.last_refresh = Some(Instant::now());
            self.show_toast(msg, true, cx);
            return;
        }
        self.services_ui.snapshot = Arc::new(snap);
        self.services_ui.snapshot_rev = self.services_ui.snapshot_rev.wrapping_add(1);
        self.services_ui.last_refresh = Some(Instant::now());
        cx.notify();
    }

    fn refresh_services(&mut self, force_unit_files: bool, cx: &mut Context<Self>) {
        if force_unit_files {
            self.services_ui.refresh_seq += 1;
        }
        let seq = self.services_ui.refresh_seq;
        self.services_ui.refresh_in_flight += 1;
        let collector = self.service_collector.clone();
        cx.spawn(async move |view, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move {
                    collector
                        .lock()
                        .map(|mut g| g.collect(force_unit_files))
                        .unwrap_or_default()
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.services_ui.refresh_in_flight =
                    this.services_ui.refresh_in_flight.saturating_sub(1);
                if !this.window_open
                    || this.page != Page::Services
                    || this.services_ui.refresh_seq != seq
                {
                    return;
                }
                this.apply_service_snapshot(snap, cx);
            });
        })
        .detach();
    }

    fn show_toast(&mut self, text: String, is_error: bool, cx: &mut Context<Self>) {
        let id = self.services_ui.next_toast_id();
        self.services_ui.toast = Some(services_page::Toast { id, text, is_error });
        cx.notify();
        let secs = if is_error { 5 } else { 3 };
        cx.spawn(async move |view, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(secs))
                .await;
            let _ = view.update(cx, |this, cx| {
                if this.services_ui.toast.as_ref().is_some_and(|t| t.id == id) {
                    this.services_ui.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_service_control(
        &mut self,
        scope: ServiceScope,
        unit: String,
        display_name: String,
        action: ServiceAction,
        cx: &mut Context<Self>,
    ) {
        if self.services_ui.busy {
            return;
        }
        self.services_ui.busy = true;
        self.services_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::services::control_service(scope, &unit, action) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.services_ui.busy = false;
                if let Err(err) = res {
                    let key = match action {
                        ServiceAction::Start => "start",
                        ServiceAction::Stop => "stop",
                        ServiceAction::Restart => "restart",
                    };
                    let msg = label(&this.services_l10n["failed"][key])
                        .replace("{name}", &display_name)
                        .replace(
                            "{error}",
                            &err.localized_message(&this.common, &this.services_l10n),
                        );
                    this.show_toast(msg, true, cx);
                }
                if this.window_open && this.page == Page::Services {
                    this.refresh_services(true, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_service_start_type(
        &mut self,
        scope: ServiceScope,
        unit: String,
        display_name: String,
        unit_file_state: String,
        current: Option<StartType>,
        target: StartTypeChoice,
        cx: &mut Context<Self>,
    ) {
        if self.services_ui.busy {
            return;
        }
        self.services_ui.busy = true;
        self.services_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    crate::services::set_start_type(scope, &unit, &unit_file_state, current, target)
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.services_ui.busy = false;
                if let Err(err) = res {
                    let msg = label(&this.services_l10n["failed"]["startType"])
                        .replace("{name}", &display_name)
                        .replace(
                            "{error}",
                            &err.localized_message(&this.common, &this.services_l10n),
                        );
                    this.show_toast(msg, true, cx);
                }
                if this.window_open && this.page == Page::Services {
                    this.refresh_services(true, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_service_delete(
        &mut self,
        scope: ServiceScope,
        unit: String,
        display_name: String,
        fragment_path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.services_ui.busy {
            return;
        }
        self.services_ui.busy = true;
        self.services_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let unit_for_exec = unit.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    crate::services::delete_service(scope, &unit_for_exec, fragment_path.as_deref())
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.services_ui.busy = false;
                match res {
                    Ok(()) => {
                        if this.services_ui.selected.as_ref() == Some(&ServiceKey { scope, unit }) {
                            this.services_ui.selected = None;
                        }
                        let msg = label(&this.services_l10n["delete"]["done"])
                            .replace("{name}", &display_name);
                        this.show_toast(msg, false, cx);
                    }
                    Err(err) => {
                        let msg = match err {
                            ActionError::AccessDenied(_) => {
                                label(&this.services_l10n["delete"]["error"]["accessDenied"])
                                    .replace("{name}", &display_name)
                            }
                            ActionError::NotFound => {
                                label(&this.services_l10n["delete"]["error"]["notFound"])
                                    .replace("{name}", &display_name)
                            }
                            _ => label(&this.services_l10n["delete"]["error"]["generic"])
                                .replace("{name}", &display_name)
                                .replace(
                                    "{error}",
                                    &err.localized_message(&this.common, &this.services_l10n),
                                ),
                        };
                        this.show_toast(msg, true, cx);
                    }
                }
                if this.window_open && this.page == Page::Services {
                    this.refresh_services(true, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn run_open_file_location(&mut self, path: String, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::services::open_file_location(&path) })
                .await;
            if let Err(err) = res {
                let _ = view.update(cx, |this, cx| {
                    let msg =
                        label(&this.common["openFileLocationFailed"]).replace("{error}", &err);
                    this.show_toast(msg, true, cx);
                });
            }
        })
        .detach();
    }

    fn apply_startup_snapshot(&mut self, snap: StartupSnapshot, cx: &mut Context<Self>) {
        if let Some(err) = snap.error.as_ref()
            && snap.items.is_empty()
            && self.startup_ui.snapshot.loaded
            && !self.startup_ui.snapshot.items.is_empty()
        {
            let msg = err.clone();
            self.startup_ui.last_refresh = Some(Instant::now());
            self.show_toast(msg, true, cx);
            return;
        }
        self.startup_ui.snapshot = Arc::new(snap);
        self.startup_ui.snapshot_rev = self.startup_ui.snapshot_rev.wrapping_add(1);
        self.startup_ui.last_refresh = Some(Instant::now());
        cx.notify();
    }

    fn refresh_startup(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        if force_refresh {
            self.startup_ui.refresh_seq += 1;
        }
        let seq = self.startup_ui.refresh_seq;
        self.startup_ui.refresh_in_flight += 1;
        let collector = self.startup_collector.clone();
        cx.spawn(async move |view, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move {
                    collector
                        .lock()
                        .map(|mut g| g.collect(force_refresh))
                        .unwrap_or_default()
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.startup_ui.refresh_in_flight =
                    this.startup_ui.refresh_in_flight.saturating_sub(1);
                if !this.window_open
                    || this.page != Page::Startup
                    || this.startup_ui.refresh_seq != seq
                {
                    return;
                }
                this.apply_startup_snapshot(snap, cx);
            });
        })
        .detach();
    }

    fn toggle_startup_item(&mut self, item: StartupItem, enabled: bool, cx: &mut Context<Self>) {
        if self.startup_ui.busy || item.blocked.is_some() {
            return;
        }
        self.startup_ui.busy = true;
        self.startup_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let item_for_exec = item.clone();
            let res = cx
                .background_executor()
                .spawn(async move { crate::startup::set_startup_enabled(&item_for_exec, enabled) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.startup_ui.busy = false;
                if let Err(err) = res {
                    let is_error = !matches!(err, ActionError::AuthCancelled);
                    let msg = startup_toggle_error_message(
                        &item.name,
                        &err,
                        &this.startup_l10n,
                        &this.common,
                    );
                    this.show_toast(msg, is_error, cx);
                }
                if this.window_open && this.page == Page::Startup {
                    this.refresh_startup(true, cx);
                } else {
                    this.settings_ui.startup_dirty = true;
                    cx.notify();
                }
                this.refresh_settings_autostart();
            });
        })
        .detach();
    }

    fn run_startup_delete(&mut self, item: StartupItem, cx: &mut Context<Self>) {
        if self.startup_ui.busy {
            return;
        }
        self.startup_ui.busy = true;
        self.startup_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let item_for_exec = item.clone();
            let res = cx
                .background_executor()
                .spawn(async move { crate::startup::delete_startup(&item_for_exec) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.startup_ui.busy = false;
                match res {
                    Ok(()) => {
                        if this.startup_ui.selected.as_deref() == Some(item.id.as_str()) {
                            this.startup_ui.selected = None;
                        }
                        let msg = label(&this.startup_l10n["delete"]["done"])
                            .replace("{name}", &item.name);
                        this.show_toast(msg, false, cx);
                    }
                    Err(err) => {
                        let is_error = !matches!(err, ActionError::AuthCancelled);
                        let msg = startup_delete_error_message(
                            &item,
                            &err,
                            &this.startup_l10n,
                            &this.common,
                        );
                        this.show_toast(msg, is_error, cx);
                    }
                }
                if this.window_open && this.page == Page::Startup {
                    this.refresh_startup(true, cx);
                } else {
                    this.settings_ui.startup_dirty = true;
                    cx.notify();
                }
                this.refresh_settings_autostart();
            });
        })
        .detach();
    }

    fn run_open_startup_location(&mut self, path: String, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { crate::startup::open_startup_location(&path) })
                .await;
            if let Err(err) = res {
                let _ = view.update(cx, |this, cx| {
                    let msg = label(&this.common["openFileLocationFailed"]).replace(
                        "{error}",
                        &err.localized_message(&this.common, &this.services_l10n),
                    );
                    this.show_toast(msg, true, cx);
                });
            }
        })
        .detach();
    }

    fn apply_connection_snapshot(&mut self, snap: ConnectionSnapshot, cx: &mut Context<Self>) {
        if let Some(err) = snap.error.as_ref()
            && snap.items.is_empty()
            && self.connections_ui.snapshot.loaded
            && !self.connections_ui.snapshot.items.is_empty()
        {
            let msg = err.clone();
            self.connections_ui.last_refresh = Some(Instant::now());
            self.show_toast(msg, true, cx);
            return;
        }
        self.connections_ui.snapshot = Arc::new(snap);
        self.connections_ui.snapshot_rev = self.connections_ui.snapshot_rev.wrapping_add(1);
        self.connections_ui.last_refresh = Some(Instant::now());
        if let Some(menu) = &self.connections_ui.context_menu {
            let target_exists = match &menu.target {
                connections_page::ConnectionMenuTarget::Connection { row_key } => self
                    .connections_ui
                    .snapshot
                    .items
                    .iter()
                    .any(|it| it.row_key == *row_key),
                connections_page::ConnectionMenuTarget::Group { app_key } => {
                    !connections_page::group_members_for_menu_with_rules(
                        &self.connections_ui.snapshot.items,
                        app_key,
                        &self.connections_ui.marks,
                        self.connections_ui.hide_system,
                        &self.app_settings.hide_rules,
                        self.connections_ui.protocol_filter,
                        self.connections_ui.state_filter,
                        &self.connections_ui.query,
                        self.connections_ui.sort,
                        self.connections_ui.descending,
                        &self.connections_l10n,
                    )
                    .is_empty()
                }
            };
            if !target_exists {
                self.connections_ui.context_menu = None;
            }
        }
        cx.notify();
    }

    fn refresh_connections(&mut self, bump_seq: bool, cx: &mut Context<Self>) {
        if bump_seq {
            self.connections_ui.refresh_seq += 1;
        }
        let seq = self.connections_ui.refresh_seq;
        self.connections_ui.refresh_in_flight += 1;
        let collector = self.connection_collector.clone();
        cx.spawn(async move |view, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move {
                    collector
                        .lock()
                        .map(|mut g| g.collect())
                        .unwrap_or_default()
                })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.connections_ui.refresh_in_flight =
                    this.connections_ui.refresh_in_flight.saturating_sub(1);
                if !this.window_open
                    || this.page != Page::Connections
                    || this.connections_ui.refresh_seq != seq
                {
                    return;
                }
                if !bump_seq
                    && this.connections_ui.snapshot.loaded
                    && this.connections_ui.has_overlay()
                {
                    return;
                }
                this.apply_connection_snapshot(snap, cx);
            });
        })
        .detach();
    }

    fn run_close_connection(&mut self, item: ConnectionItem, cx: &mut Context<Self>) {
        if self.connections_ui.busy {
            return;
        }
        self.connections_ui.busy = true;
        self.connections_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let item_for_exec = item.clone();
            let res = cx
                .background_executor()
                .spawn(async move { crate::connections::close_connection(&item_for_exec) })
                .await;
            let _ = view.update(cx, |this, cx| {
                this.connections_ui.busy = false;
                if let Err(err) = res {
                    let is_error = !matches!(err, CloseConnectionError::AuthCancelled);
                    let msg = if matches!(err, CloseConnectionError::AuthCancelled) {
                        err.localized_message(&this.common, &this.connections_l10n)
                    } else {
                        let local = item.format_local_endpoint();
                        let remote = item.format_remote_endpoint().unwrap_or_default();
                        label(&this.connections_l10n["close"]["failed"])
                            .replace("{local}", &local)
                            .replace("{remote}", &remote)
                            .replace(
                                "{error}",
                                &err.localized_message(&this.common, &this.connections_l10n),
                            )
                    };
                    this.show_toast(msg, is_error, cx);
                }
                if this.window_open && this.page == Page::Connections {
                    this.refresh_connections(true, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn request_end_process(
        &mut self,
        name: String,
        targets: Vec<EndProcessTarget>,
        cx: &mut Context<Self>,
    ) {
        if self.connections_ui.busy || targets.is_empty() {
            return;
        }
        self.process_context_menu = None;
        if self.app_settings.confirm_end_process {
            self.connections_ui.end_modal =
                Some(connections_page::EndProcessModal { name, targets });
            cx.notify();
        } else {
            self.run_end_processes(name, targets, cx);
        }
    }

    fn run_end_processes(
        &mut self,
        name: String,
        targets: Vec<EndProcessTarget>,
        cx: &mut Context<Self>,
    ) {
        if self.connections_ui.busy || targets.is_empty() {
            return;
        }
        self.connections_ui.busy = true;
        self.connections_ui.refresh_seq += 1;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let single = targets.len() == 1;
            if single {
                let target = targets[0].clone();
                let target_id = (target.pid, target.start_time);
                let res = cx
                    .background_executor()
                    .spawn(async move { crate::connections::end_process(&target) })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    this.connections_ui.busy = false;
                    this.connections_ui.end_modal = None;
                    match res {
                        Ok(()) => {
                            if this.selected == Some(target_id) {
                                this.selected = None;
                                this.trace.clear();
                            }
                            let msg =
                                label(&this.actions_l10n["end"]["done"]).replace("{name}", &name);
                            this.show_toast(msg, false, cx);
                        }
                        Err(EndProcessError::AuthCancelled) => {
                            this.show_toast(
                                EndProcessError::AuthCancelled
                                    .localized_message(&this.common, &this.actions_l10n),
                                false,
                                cx,
                            );
                        }
                        Err(err) => {
                            let msg = label(&this.actions_l10n["end"]["failed"])
                                .replace("{name}", &name)
                                .replace(
                                    "{error}",
                                    &err.localized_message(&this.common, &this.actions_l10n),
                                );
                            this.show_toast(msg, true, cx);
                        }
                    }
                    if this.page == Page::Connections {
                        this.refresh_connections(true, cx);
                    } else {
                        cx.notify();
                    }
                });
            } else {
                let target_ids: Vec<(u32, u64)> =
                    targets.iter().map(|t| (t.pid, t.start_time)).collect();
                let report = cx
                    .background_executor()
                    .spawn(async move { crate::connections::end_processes(&targets) })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    this.connections_ui.busy = false;
                    this.connections_ui.end_modal = None;
                    if report.failed == 0 {
                        if this.selected.is_some_and(|sel| target_ids.contains(&sel)) {
                            this.selected = None;
                            this.trace.clear();
                        }
                        let msg = label(&this.actions_l10n["endGroup"]["done"])
                            .replace("{name}", &name)
                            .replace("{count}", &report.ended.to_string());
                        this.show_toast(msg, false, cx);
                    } else if report.ended == 0 {
                        if matches!(report.first_error, Some(EndProcessError::AuthCancelled)) {
                            this.show_toast(
                                EndProcessError::AuthCancelled
                                    .localized_message(&this.common, &this.actions_l10n),
                                false,
                                cx,
                            );
                        } else {
                            let err_msg = report.first_error.as_ref().map_or_else(
                                || label(&this.common["errors"]["actionFailed"]),
                                |err| err.localized_message(&this.common, &this.actions_l10n),
                            );
                            let msg = label(&this.actions_l10n["end"]["failed"])
                                .replace("{name}", &name)
                                .replace("{error}", &err_msg);
                            this.show_toast(msg, true, cx);
                        }
                    } else {
                        let err_msg = report.first_error.as_ref().map_or_else(
                            || label(&this.actions_l10n["endError"]["partialFailed"]),
                            |err| err.localized_message(&this.common, &this.actions_l10n),
                        );
                        let msg = label(&this.actions_l10n["endGroup"]["partial"])
                            .replace("{error}", &err_msg)
                            .replace("{count}", &report.failed.to_string());
                        this.show_toast(msg, true, cx);
                    }
                    if this.page == Page::Connections {
                        this.refresh_connections(true, cx);
                    } else {
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn reveal_process(&mut self, pid: u32, cx: &mut Context<Self>) {
        let Some((name, executable, is_system, start, rss_kib, user_display)) =
            self.sample.rows.iter().find(|r| r.pid == pid).map(|r| {
                (
                    r.name.clone(),
                    r.executable.clone(),
                    r.is_system,
                    r.start,
                    r.rss_kib,
                    process_user_display(r),
                )
            })
        else {
            let msg = label(&self.processes_l10n["pidExited"]).replace("{pid}", &pid.to_string());
            self.show_toast(msg, true, cx);
            return;
        };

        self.clear_npu_monitor();
        self.page = Page::Processes;
        self.process_context_menu = None;
        self.services_ui.clear_transient();
        self.startup_ui.clear_transient();
        self.connections_ui.clear_transient();
        self.revealed_disk = None;
        self.network_hover = None;
        self.gpu_ui.clear_transient();
        self.cpu_ui.menu = None;
        self.menu = false;
        self.blur_search();
        self.held = false;
        self.scrollbar_held.set(false);
        self.view.query.clear();
        if rss_kib.is_none() {
            self.view.hide_idle = false;
        }
        if self.view.hide_system
            && self
                .app_settings
                .hide_rules
                .should_hide(&name, &executable, is_system)
        {
            self.view.hide_system = false;
        }
        if self.view.apps {
            self.view.expanded.insert(name);
        }
        if self.view.tree {
            self.view.collapsed.clear();
        }
        let group_by_user = self.group_by_user_active();
        if group_by_user {
            self.view.collapsed_users.remove(&user_display);
        }
        self.selected = Some((pid, start));
        self.trace.clear();

        let mut sorted = order(&self.sample.rows, self.sort, self.descending);
        let key = |i: usize| (self.sample.rows[i].pid, self.sample.rows[i].start);
        sorted.sort_by_key(|&i| !self.view.favorites.contains(&key(i)));
        if self.view.hide_idle {
            sorted.retain(|&i| self.sample.rows[i].rss_kib.is_some());
        }
        if self.view.hide_system {
            sorted.retain(|&i| {
                let r = &self.sample.rows[i];
                !self
                    .app_settings
                    .hide_rules
                    .should_hide(&r.name, &r.executable, r.is_system)
            });
        }
        let entries = self
            .view
            .entries_grouped(&self.sample.rows, sorted, group_by_user);
        if let Some(idx) = entries.iter().position(|e| match e {
            GroupedEntry::Process(entry) => {
                let r = &self.sample.rows[entry.index];
                r.pid == pid && r.start == start
            }
            GroupedEntry::UserHeader { .. } => false,
        }) {
            self.scroll.scroll_to_item(idx, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.page == Page::Settings && self.settings_ui.is_recording_hotkey() {
            if event.is_held {
                return;
            }
            let no_mods = !k.modifiers.control
                && !k.modifiers.alt
                && !k.modifiers.shift
                && !k.modifiers.platform;
            if no_mods && k.key == "escape" {
                self.cancel_hotkey_recording(cx);
                return;
            }
            if no_mods && k.key == "backspace" {
                self.clear_global_hotkey_recording(cx);
                return;
            }
            if is_modifier_key_name(&k.key) {
                return;
            }
            if let Some(hk) =
                crate::global_hotkey::GlobalHotkey::from_gpui_keystroke(k, self.held_modifiers)
            {
                if let Some(rec) = &mut self.settings_ui.hotkey_recording {
                    rec.pending = Some(hk);
                    rec.invalid = false;
                }
                cx.notify();
            } else {
                if let Some(rec) = &mut self.settings_ui.hotkey_recording {
                    rec.pending = None;
                    rec.invalid = true;
                }
                cx.notify();
            }
            return;
        }
        if self.page == Page::Settings && self.settings_ui.shortcuts_modal.is_some() {
            if k.key == "escape" {
                self.close_shortcuts_modal(cx);
            }
            return;
        }
        if self.about_ui.has_modal() {
            if k.key == "escape" {
                if let Some(m) = &mut self.about_ui.onboarding {
                    if m.dropdown.take().is_some() {
                        cx.notify();
                    } else {
                        self.complete_onboarding(cx);
                    }
                } else if self.about_ui.doc_modal.take().is_some() {
                    cx.notify();
                }
            }
            return;
        }
        if self.settings_ui.release_notes_modal.is_some() {
            if k.key == "escape" {
                self.settings_ui.release_notes_modal = None;
                cx.notify();
            }
            return;
        }
        if self.native_text_keys(k, cx) {
            if matches!(k.key.as_str(), "left" | "right" | "home" | "end") {
                window.invalidate_character_coordinates();
            }
            return;
        }
        if self.run_task_modal.is_some() {
            return;
        }
        if self.menu {
            if k.key == "escape" {
                self.menu = false;
                cx.notify();
            }
            return;
        }
        if self.page == Page::History && self.history_keys(k, cx) {
            return;
        }
        if let Some(modal) = &mut self.connections_ui.note_modal {
            match k.key.as_str() {
                "escape" => {
                    self.connections_ui.note_modal = None;
                    cx.notify();
                }
                "enter" => {
                    let key = modal.mark_key.clone();
                    let draft = modal.draft.clone();
                    self.connections_ui.note_modal = None;
                    if let Err(err) = self.connections_ui.marks.set_note(&key, &draft) {
                        self.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }
                "backspace" => {
                    modal.draft.pop();
                    cx.notify();
                }
                "u" if k.modifiers.control => {
                    modal.draft.clear();
                    cx.notify();
                }
                "v" if k.modifiers.control => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line = text.lines().next().unwrap_or_default();
                        if services_page::push_sanitized(&mut modal.draft, line, Some(80)) {
                            cx.notify();
                        }
                    }
                }
                "space" if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform => {
                    if services_page::push_sanitized(&mut modal.draft, " ", Some(80)) {
                        cx.notify();
                    }
                }
                _ => {
                    if !k.modifiers.control
                        && !k.modifiers.alt
                        && !k.modifiers.platform
                        && let Some(text) = &k.key_char
                        && services_page::push_sanitized(&mut modal.draft, text, Some(80))
                    {
                        cx.notify();
                    }
                }
            }
            return;
        }

        if self.connections_ui.end_modal.is_some() {
            if k.key == "escape" && !self.connections_ui.busy {
                self.connections_ui.end_modal = None;
                cx.notify();
            }
            return;
        }

        if let Some(modal) = &mut self.startup_ui.note_modal {
            match k.key.as_str() {
                "escape" => {
                    self.startup_ui.note_modal = None;
                    cx.notify();
                }
                "enter" => {
                    let id = modal.id.clone();
                    let draft = modal.draft.clone();
                    self.startup_ui.note_modal = None;
                    if let Err(err) = self.startup_ui.marks.set_note(&id, &draft) {
                        self.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }
                "backspace" => {
                    modal.draft.pop();
                    cx.notify();
                }
                "u" if k.modifiers.control => {
                    modal.draft.clear();
                    cx.notify();
                }
                "v" if k.modifiers.control => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line = text.lines().next().unwrap_or_default();
                        if services_page::push_sanitized(&mut modal.draft, line, Some(80)) {
                            cx.notify();
                        }
                    }
                }
                "space" if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform => {
                    if services_page::push_sanitized(&mut modal.draft, " ", Some(80)) {
                        cx.notify();
                    }
                }
                _ => {
                    if !k.modifiers.control
                        && !k.modifiers.alt
                        && !k.modifiers.platform
                        && let Some(text) = &k.key_char
                        && services_page::push_sanitized(&mut modal.draft, text, Some(80))
                    {
                        cx.notify();
                    }
                }
            }
            return;
        }

        if self.startup_ui.delete_modal.is_some() {
            if k.key == "escape" && !self.startup_ui.busy {
                self.startup_ui.delete_modal = None;
                cx.notify();
            }
            return;
        }

        if let Some(modal) = &mut self.services_ui.note_modal {
            match k.key.as_str() {
                "escape" => {
                    self.services_ui.note_modal = None;
                    cx.notify();
                }
                "enter" => {
                    let key = modal.key.mark_key();
                    let draft = modal.draft.clone();
                    self.services_ui.note_modal = None;
                    if let Err(err) = self.services_ui.marks.set_note(&key, &draft) {
                        self.show_toast(err, true, cx);
                    } else {
                        cx.notify();
                    }
                }
                "backspace" => {
                    modal.draft.pop();
                    cx.notify();
                }
                "u" if k.modifiers.control => {
                    modal.draft.clear();
                    cx.notify();
                }
                "v" if k.modifiers.control => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line = text.lines().next().unwrap_or_default();
                        if services_page::push_sanitized(&mut modal.draft, line, Some(80)) {
                            cx.notify();
                        }
                    }
                }
                "space" if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform => {
                    if services_page::push_sanitized(&mut modal.draft, " ", Some(80)) {
                        cx.notify();
                    }
                }
                _ => {
                    if !k.modifiers.control
                        && !k.modifiers.alt
                        && !k.modifiers.platform
                        && let Some(text) = &k.key_char
                        && services_page::push_sanitized(&mut modal.draft, text, Some(80))
                    {
                        cx.notify();
                    }
                }
            }
            return;
        }

        if self.services_ui.delete_modal.is_some() {
            if k.key == "escape" && !self.services_ui.busy {
                self.services_ui.delete_modal = None;
                cx.notify();
            }
            return;
        }

        if k.key == "escape"
            && (self.cpu_ui.menu.take().is_some() || self.gpu_ui.menu.take().is_some())
        {
            cx.notify();
            return;
        }
        if k.key == "escape"
            && self.page == Page::Components
            && self.components_ui.threshold_duration_menu.take().is_some()
        {
            cx.notify();
            return;
        }
        if k.key == "escape" && self.page == Page::Settings && self.settings_ui.close_overlays() {
            self.global_hotkey.set_suspended(false);
            cx.notify();
            return;
        }
        if k.key == "escape" && self.settings_ui.release_notes_modal.take().is_some() {
            cx.notify();
            return;
        }
        if k.key == "escape"
            && self.page == Page::Processes
            && self.process_context_menu.take().is_some()
        {
            cx.notify();
            return;
        }

        if k.modifiers.control && !k.modifiers.shift && !k.modifiers.alt && !k.modifiers.platform {
            if let Some(idx) = match k.key.as_str() {
                "1" => Some(0),
                "2" => Some(1),
                "3" => Some(2),
                "4" => Some(3),
                "5" => Some(4),
                "6" => Some(5),
                "7" => Some(6),
                "8" => Some(7),
                "9" => Some(8),
                _ => None,
            } {
                self.switch_page(Page::ALL[idx], cx);
                return;
            }
        }
        if k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform && k.key == "tab" {
            let pos = Page::ALL.iter().position(|&p| p == self.page).unwrap_or(0);
            let next = if k.modifiers.shift {
                (pos + Page::ALL.len() - 1) % Page::ALL.len()
            } else {
                (pos + 1) % Page::ALL.len()
            };
            self.switch_page(Page::ALL[next], cx);
            return;
        }
        if k.modifiers.control
            && !k.modifiers.shift
            && !k.modifiers.alt
            && !k.modifiers.platform
            && k.key.eq_ignore_ascii_case("n")
            && self.text_target().is_none()
            && !self.menu
            && self.process_context_menu.is_none()
            && self.cpu_ui.menu.is_none()
            && self.gpu_ui.menu.is_none()
            && self.services_ui.context_menu.is_none()
            && !self.services_ui.filter_menu_open
            && self.startup_ui.context_menu.is_none()
            && !self.startup_ui.filter_menu_open
            && self.connections_ui.context_menu.is_none()
            && self.connections_ui.filter_menu.is_none()
            && self.components_ui.threshold_duration_menu.is_none()
            && !self.settings_ui.has_overlay()
        {
            self.open_run_task_modal(window, cx);
            return;
        }

        if self.page == Page::Services {
            if k.key == "escape" {
                if self.services_ui.context_menu.take().is_some()
                    || self.services_ui.filter_menu_open
                {
                    self.services_ui.filter_menu_open = false;
                    cx.notify();
                    return;
                }
                if self.search || !self.services_ui.query.is_empty() {
                    self.services_ui.query.clear();
                    self.blur_search();
                    self.services_ui
                        .scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                    return;
                }
                if self.services_ui.selected.take().is_some() {
                    cx.notify();
                } else {
                    window.minimize_window();
                }
                return;
            }

            if (k.modifiers.control && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/")
            {
                self.focus_search(cx);
                self.services_ui.context_menu = None;
                self.services_ui.filter_menu_open = false;
                cx.notify();
                return;
            }

            if self.search {
                if k.modifiers.control {
                    match k.key.as_str() {
                        "v" => {
                            if let Some(text) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                            {
                                let line = text.lines().next().unwrap_or_default();
                                services_page::push_sanitized(
                                    &mut self.services_ui.query,
                                    line,
                                    None,
                                );
                            }
                        }
                        "u" => self.services_ui.query.clear(),
                        _ => return,
                    }
                } else {
                    match k.key.as_str() {
                        "enter" => {
                            self.blur_search();
                        }
                        "backspace" => {
                            self.services_ui.query.pop();
                        }
                        "space" => self.services_ui.query.push(' '),
                        _ => {
                            if !k.modifiers.alt
                                && !k.modifiers.platform
                                && let Some(text) = &k.key_char
                                && services_page::push_sanitized(
                                    &mut self.services_ui.query,
                                    text,
                                    None,
                                )
                            {
                            } else {
                                return;
                            }
                        }
                    }
                }
                if self.search {
                    self.reset_search_caret(cx);
                }
                self.services_ui
                    .scroll
                    .scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
                return;
            }

            if self.services_ui.context_menu.is_some() || self.services_ui.filter_menu_open {
                return;
            }

            if k.modifiers.control && k.key.eq_ignore_ascii_case("c") {
                if let Some(item) = self.selected_visible_service().cloned() {
                    if k.modifiers.shift {
                        self.copy_service_details(&item, cx);
                    } else {
                        self.copy_service_display_name(&item, cx);
                    }
                }
                return;
            }

            match k.key.as_str() {
                "up" => self.move_service_selection(-1, None, cx),
                "down" => self.move_service_selection(1, None, cx),
                "home" => self.move_service_selection(0, Some(false), cx),
                "end" => self.move_service_selection(0, Some(true), cx),
                "pageup" => self.move_service_selection(-10, None, cx),
                "pagedown" => self.move_service_selection(10, None, cx),
                "enter" => {
                    if let Some(pid) = self.selected_visible_service().map(|s| s.pid)
                        && pid > 0
                    {
                        self.reveal_process(pid, cx);
                    }
                }
                _ => {}
            }
            return;
        }

        if self.page == Page::Startup {
            if k.key == "escape" {
                if self.startup_ui.context_menu.take().is_some() || self.startup_ui.filter_menu_open
                {
                    self.startup_ui.filter_menu_open = false;
                    cx.notify();
                    return;
                }
                if self.search || !self.startup_ui.query.is_empty() {
                    self.startup_ui.query.clear();
                    self.blur_search();
                    self.startup_ui
                        .scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                    return;
                }
                if self.startup_ui.selected.take().is_some() {
                    cx.notify();
                } else {
                    window.minimize_window();
                }
                return;
            }

            if (k.modifiers.control && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/")
            {
                self.focus_search(cx);
                self.startup_ui.context_menu = None;
                self.startup_ui.filter_menu_open = false;
                cx.notify();
                return;
            }

            if self.search {
                if k.modifiers.control {
                    match k.key.as_str() {
                        "v" => {
                            if let Some(text) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                            {
                                let line = text.lines().next().unwrap_or_default();
                                services_page::push_sanitized(
                                    &mut self.startup_ui.query,
                                    line,
                                    None,
                                );
                            }
                        }
                        "u" => self.startup_ui.query.clear(),
                        _ => return,
                    }
                } else {
                    match k.key.as_str() {
                        "enter" => {
                            self.blur_search();
                        }
                        "backspace" => {
                            self.startup_ui.query.pop();
                        }
                        "space" => self.startup_ui.query.push(' '),
                        _ => {
                            if !k.modifiers.alt
                                && !k.modifiers.platform
                                && let Some(text) = &k.key_char
                                && services_page::push_sanitized(
                                    &mut self.startup_ui.query,
                                    text,
                                    None,
                                )
                            {
                            } else {
                                return;
                            }
                        }
                    }
                }
                if self.search {
                    self.reset_search_caret(cx);
                }
                self.startup_ui
                    .scroll
                    .scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
                return;
            }

            if self.startup_ui.context_menu.is_some() || self.startup_ui.filter_menu_open {
                return;
            }

            if k.modifiers.control && k.key.eq_ignore_ascii_case("c") {
                if let Some(item) = self.selected_visible_startup().cloned() {
                    if k.modifiers.shift {
                        self.copy_startup_details(&item, cx);
                    } else {
                        self.copy_startup_name(&item, cx);
                    }
                }
                return;
            }

            match k.key.as_str() {
                "up" => self.move_startup_selection(-1, None, cx),
                "down" => self.move_startup_selection(1, None, cx),
                "home" => self.move_startup_selection(0, Some(false), cx),
                "end" => self.move_startup_selection(0, Some(true), cx),
                "pageup" => self.move_startup_selection(-10, None, cx),
                "pagedown" => self.move_startup_selection(10, None, cx),
                _ => {}
            }
            return;
        }

        if self.page == Page::Connections {
            if k.key == "escape" {
                if self.connections_ui.context_menu.take().is_some()
                    || self.connections_ui.filter_menu.take().is_some()
                {
                    cx.notify();
                    return;
                }
                if self.search || !self.connections_ui.query.is_empty() {
                    self.connections_ui.query.clear();
                    self.blur_search();
                    self.connections_ui
                        .scroll
                        .scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                    return;
                }
                if self.connections_ui.selected.take().is_some() {
                    cx.notify();
                } else {
                    window.minimize_window();
                }
                return;
            }

            if (k.modifiers.control && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/")
            {
                self.focus_search(cx);
                self.connections_ui.context_menu = None;
                self.connections_ui.filter_menu = None;
                cx.notify();
                return;
            }

            if self.search {
                if k.modifiers.control {
                    match k.key.as_str() {
                        "v" => {
                            if let Some(text) =
                                cx.read_from_clipboard().and_then(|item| item.text())
                            {
                                let line = text.lines().next().unwrap_or_default();
                                services_page::push_sanitized(
                                    &mut self.connections_ui.query,
                                    line,
                                    None,
                                );
                            }
                        }
                        "u" => self.connections_ui.query.clear(),
                        _ => return,
                    }
                } else {
                    match k.key.as_str() {
                        "enter" => {
                            self.blur_search();
                        }
                        "backspace" => {
                            self.connections_ui.query.pop();
                        }
                        "space" => self.connections_ui.query.push(' '),
                        _ => {
                            if !k.modifiers.alt
                                && !k.modifiers.platform
                                && let Some(text) = &k.key_char
                                && services_page::push_sanitized(
                                    &mut self.connections_ui.query,
                                    text,
                                    None,
                                )
                            {
                            } else {
                                return;
                            }
                        }
                    }
                }
                if self.search {
                    self.reset_search_caret(cx);
                }
                self.connections_ui
                    .scroll
                    .scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
                return;
            }

            if self.connections_ui.context_menu.is_some()
                || self.connections_ui.filter_menu.is_some()
            {
                return;
            }

            if k.modifiers.control && k.key.eq_ignore_ascii_case("c") {
                self.copy_selected_connection(k.modifiers.shift, cx);
                return;
            }

            match k.key.as_str() {
                "up" => self.move_connection_selection(-1, None, cx),
                "down" => self.move_connection_selection(1, None, cx),
                "home" => self.move_connection_selection(0, Some(false), cx),
                "end" => self.move_connection_selection(0, Some(true), cx),
                "pageup" => self.move_connection_selection(-10, None, cx),
                "pagedown" => self.move_connection_selection(10, None, cx),
                "left" => self.handle_connection_left_right(false, cx),
                "right" => self.handle_connection_left_right(true, cx),
                "enter" => self.activate_selected_connection(cx),
                _ => {}
            }
            return;
        }

        if self.page == Page::Settings {
            if (k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/")
            {
                if !self.settings_ui.has_overlay() && self.text_target().is_none() {
                    self.focus_search(cx);
                    cx.notify();
                }
                return;
            }
            if k.key == "escape" {
                if self.settings_ui.close_overlays() {
                    self.global_hotkey.set_suspended(false);
                    cx.notify();
                    return;
                }
                if self.search || !self.settings_ui.search_query.is_empty() {
                    self.settings_ui.search_query.clear();
                    self.blur_search();
                    cx.notify();
                    return;
                }
                window.minimize_window();
            }
            return;
        }

        if self.page == Page::Processes {
            if !self.search && k.key == "escape" {
                if !self.view.query.is_empty() {
                    self.view.query.clear();
                    self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                    return;
                }
                if self.selected.take().is_some() {
                    self.trace.clear();
                    cx.notify();
                    return;
                }
                if !self.menu
                    && self.process_context_menu.is_none()
                    && self.connections_ui.end_modal.is_none()
                {
                    window.minimize_window();
                }
                return;
            }

            if (k.modifiers.control && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/")
            {
                self.focus_search(cx);
                self.process_context_menu = None;
                cx.notify();
                return;
            }

            if !self.search
                && !self.menu
                && self.text_target().is_none()
                && self.process_context_menu.is_none()
                && self.connections_ui.end_modal.is_none()
            {
                if k.modifiers.alt
                    && !k.modifiers.control
                    && !k.modifiers.platform
                    && k.key.eq_ignore_ascii_case("e")
                {
                    if let Some((name, targets)) = self.selected_visible_process_end_targets(true) {
                        self.request_end_process(name, targets, cx);
                    }
                    return;
                }
                if k.key == "delete"
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                {
                    if let Some((name, targets)) = self.selected_visible_process_end_targets(false)
                    {
                        if k.modifiers.shift {
                            self.run_end_processes(name, targets, cx);
                        } else {
                            self.request_end_process(name, targets, cx);
                        }
                    }
                    return;
                }
                if k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key.eq_ignore_ascii_case("c")
                {
                    self.copy_selected_process(k.modifiers.shift, cx);
                    return;
                }
                if !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.shift
                    && !k.modifiers.platform
                {
                    match k.key.as_str() {
                        "up" => {
                            self.move_process_selection(-1, None, cx);
                            return;
                        }
                        "down" => {
                            self.move_process_selection(1, None, cx);
                            return;
                        }
                        "pageup" => {
                            self.move_process_selection(-10, None, cx);
                            return;
                        }
                        "pagedown" => {
                            self.move_process_selection(10, None, cx);
                            return;
                        }
                        "home" => {
                            self.move_process_selection(0, Some(false), cx);
                            return;
                        }
                        "end" => {
                            self.move_process_selection(0, Some(true), cx);
                            return;
                        }
                        "left" => {
                            self.handle_process_left_right(false, cx);
                            return;
                        }
                        "right" => {
                            self.handle_process_left_right(true, cx);
                            return;
                        }
                        _ => {}
                    }
                }
                if !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform {
                    let typed = k
                        .key_char
                        .as_deref()
                        .filter(|s| s.len() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric()))
                        .or_else(|| {
                            (k.key.len() == 1 && k.key.chars().all(|c| c.is_ascii_alphanumeric()))
                                .then_some(k.key.as_str())
                        });
                    if let Some(ch) = typed {
                        self.focus_search(cx);
                        self.view.query.push_str(ch);
                        self.text_input = Default::default();
                        self.reset_search_caret(cx);
                        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        cx.notify();
                        return;
                    }
                }
                return;
            }
        }

        if self.page == Page::Components {
            if k.key == "escape" {
                if self.components_ui.threshold_duration_menu.take().is_some() {
                    cx.notify();
                    return;
                }
                if self.components_ui.label_edit_focused {
                    self.finish_task_label(false, cx);
                    return;
                }
                if self.components_ui.threshold_edit.is_some() {
                    self.finish_threshold_edit(false, cx);
                    return;
                }
                if self.search || !self.components_ui.query.is_empty() {
                    self.components_ui.query.clear();
                    self.blur_search();
                    cx.notify();
                    return;
                }
                window.minimize_window();
                return;
            }

            if ((k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform && k.key == "f")
                || (!self.search
                    && !k.modifiers.control
                    && !k.modifiers.alt
                    && !k.modifiers.platform
                    && k.key == "/"))
                && self.components_ui.threshold_duration_menu.is_none()
                && !self.components_ui.label_edit_focused
                && self.components_ui.threshold_edit.is_none()
            {
                self.focus_search(cx);
                cx.notify();
                return;
            }

            if self.search
                && !self.components_ui.label_edit_focused
                && self.components_ui.threshold_edit.is_none()
                && k.key == "enter"
            {
                self.blur_search();
                cx.notify();
            }
            return;
        }

        if k.modifiers.control && k.key == "f" {
            self.components_ui.clear_transient();
            self.settings_ui.clear_transient();
            self.about_ui.clear_transient();
            self.global_hotkey.set_suspended(false);
            self.clear_npu_monitor();
            self.page = Page::Processes;
            self.focus_search(cx);
            cx.notify();
            return;
        }
        if matches!(self.page, Page::Performance | Page::About)
            && !self.search
            && k.key == "escape"
            && !self.menu
            && self.cpu_ui.menu.is_none()
            && self.gpu_ui.menu.is_none()
            && self.text_target().is_none()
        {
            window.minimize_window();
            return;
        }
        if matches!(self.page, Page::Performance | Page::About) || !self.search {
            return;
        } else if k.modifiers.control {
            match k.key.as_str() {
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let line = text.lines().next().unwrap_or_default();
                        services_page::push_sanitized(&mut self.view.query, line, None);
                    }
                }
                "u" => self.view.query.clear(),
                _ => return,
            }
        } else {
            match k.key.as_str() {
                "escape" => {
                    if self.page == Page::Components
                        && !self.components_ui.label_edit_focused
                        && self.components_ui.threshold_edit.is_none()
                    {
                        self.components_ui.query.clear();
                        self.blur_search();
                        cx.notify();
                        return;
                    }
                    self.view.query.clear();
                    self.blur_search();
                }
                "enter" => {
                    self.blur_search();
                }
                "backspace" => {
                    self.view.query.pop();
                }
                "space" => self.view.query.push(' '),
                _ => {
                    if let Some(text) = &k.key_char
                        && services_page::push_sanitized(&mut self.view.query, text, None)
                    {
                    } else {
                        return;
                    }
                }
            }
        }
        if self.search {
            self.reset_search_caret(cx);
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Settings && self.settings_ui.is_recording_hotkey() {
            let pending = self
                .settings_ui
                .hotkey_recording
                .as_ref()
                .and_then(|r| r.pending.clone());
            if let Some(hk) = pending
                && !is_modifier_key_name(&event.keystroke.key)
            {
                self.commit_recorded_hotkey(hk, cx);
            }
        }
    }

    fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.held_modifiers = event.modifiers;
        if self.page == Page::Settings && self.settings_ui.is_recording_hotkey() {
            let all_released = !event.modifiers.control
                && !event.modifiers.alt
                && !event.modifiers.shift
                && !event.modifiers.platform;
            if all_released
                && let Some(hk) = self
                    .settings_ui
                    .hotkey_recording
                    .as_ref()
                    .and_then(|r| r.pending.clone())
            {
                self.commit_recorded_hotkey(hk, cx);
                return;
            }
            cx.notify();
            return;
        }

        let next_ctrl = event.modifiers.control
            && !event.modifiers.alt
            && !event.modifiers.shift
            && !event.modifiers.platform
            && matches!(self.page, Page::Processes | Page::Performance)
            && self.text_target().is_none()
            && self.run_task_modal.is_none()
            && !self.menu
            && self.process_context_menu.is_none()
            && self.connections_ui.end_modal.is_none();
        if next_ctrl {
            if !self.ctrl_pause_held {
                self.ctrl_pause_held = true;
                cx.notify();
            }
        } else if self.release_ctrl_pause() {
            cx.notify();
        }
    }

    fn open_run_task_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release_ctrl_pause();
        self.menu = false;
        self.process_context_menu = None;
        self.cpu_ui.menu = None;
        self.gpu_ui.clear_transient();
        self.services_ui.clear_transient();
        self.startup_ui.clear_transient();
        self.connections_ui.clear_transient();
        self.components_ui.clear_transient();
        self.history_ui.close_menu();
        self.blur_search();
        self.text_input = Default::default();
        self.run_task_modal = Some(RunTaskModalState::default());
        self.focus.clone().focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_run_task_modal(&mut self, cx: &mut Context<Self>) {
        if self.run_task_modal.take().is_some() {
            self.text_input = Default::default();
            cx.notify();
        }
    }

    pub(super) fn submit_run_task(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = &mut self.run_task_modal else {
            return;
        };
        if modal.busy {
            return;
        }
        let trimmed = modal.draft.trim().to_owned();
        if trimmed.is_empty() {
            modal.error = Some(crate::settings::tr("runTaskEmptyError").to_owned());
            cx.notify();
            return;
        }
        modal.busy = true;
        modal.error = None;
        cx.notify();

        let cmd_for_exec = trimmed.clone();
        cx.spawn(async move |view, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { launch_run_task(&cmd_for_exec) })
                .await;
            let _ = view.update(cx, |this, cx| {
                match res {
                    Ok(()) => {
                        this.run_task_modal = None;
                        this.text_input = Default::default();
                    }
                    Err(err) => {
                        if let Some(modal) = &mut this.run_task_modal {
                            modal.busy = false;
                            modal.error = Some(
                                crate::settings::tr("runTaskFailed")
                                    .replace("{command}", &trimmed)
                                    .replace("{error}", &err),
                            );
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_task_modal_overlay(
        &self,
        modal: RunTaskModalState,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = theme::palette();
        let scale = theme::ui_scale();
        let busy = modal.busy;
        let submit_label = crate::settings::tr("runTaskAction");

        div()
            .id("run-task-backdrop")
            .absolute()
            .inset_0()
            .bg(rgba(p.modal_scrim_rgba))
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.close_run_task_modal(cx);
                }),
            )
            .child(
                column()
                    .id("run-task-modal")
                    .w(theme::spx(460.))
                    .max_w_full()
                    .mx(theme::spx(20.))
                    .p_5()
                    .gap_3()
                    .rounded_xl()
                    .bg(rgb(p.card))
                    .border_1()
                    .border_color(rgb(p.edge_strong))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        horizontal()
                            .gap_2()
                            .items_center()
                            .child(surface::glyph_colored("terminal", 18. * scale, p.blue))
                            .child(
                                div()
                                    .text_size(theme::fpx(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(p.ink))
                                    .child(crate::settings::tr("runTaskTitle")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(theme::fpx(12.5))
                            .text_color(rgb(p.muted))
                            .child(crate::settings::tr("runTaskDesc")),
                    )
                    .child(
                        horizontal()
                            .id("run-task-input")
                            .relative()
                            .h(theme::spx(36.))
                            .px_3()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(p.blue))
                            .bg(rgb(p.input_bg))
                            .text_size(theme::fpx(13.))
                            .text_color(rgb(p.ink))
                            .cursor_text()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, w, cx| {
                                    this.focus.focus(w, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(self.text_input_surface(cx, text_input::Target::RunTask))
                                    .when(modal.draft.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .w(px(1.5))
                                                .h(theme::fpx(16.))
                                                .mr(theme::spx(2.))
                                                .bg(rgb(p.blue)),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_color(rgb(p.placeholder))
                                                .child(crate::settings::tr("runTaskPlaceholder")),
                                        )
                                    })
                                    .when(!modal.draft.is_empty(), |d| {
                                        d.child(self.input_text(&modal.draft, true))
                                    }),
                            ),
                    )
                    .when_some(modal.error, |d, err| {
                        d.child(
                            div()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(p.red_edge))
                                .bg(rgb(p.red_bg))
                                .px_3()
                                .py_2()
                                .text_size(theme::fpx(12.))
                                .text_color(rgb(p.red))
                                .child(err),
                        )
                    })
                    .child(
                        horizontal()
                            .justify_end()
                            .gap_2()
                            .pt_1()
                            .child(
                                div()
                                    .id("run-task-cancel")
                                    .px_3()
                                    .py(theme::spx(6.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(p.edge))
                                    .bg(rgb(p.card))
                                    .text_color(rgb(p.ink))
                                    .cursor_pointer()
                                    .hover(move |h| h.bg(rgb(p.surface_hover)))
                                    .text_size(theme::fpx(12.5))
                                    .child(crate::settings::tr("cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_run_task_modal(cx);
                                    })),
                            )
                            .child({
                                let mut btn = div()
                                    .id("run-task-submit")
                                    .px_4()
                                    .py(theme::spx(6.))
                                    .rounded_md()
                                    .bg(rgb(p.blue))
                                    .text_color(rgb(p.on_accent))
                                    .text_size(theme::fpx(12.5))
                                    .child(submit_label);
                                if busy {
                                    btn = btn.opacity(0.6);
                                } else {
                                    btn = btn.cursor_pointer().hover(|h| h.opacity(0.9)).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.submit_run_task(cx);
                                        }),
                                    );
                                }
                                btn
                            }),
                    ),
            )
            .into_any_element()
    }
}

fn format_process_details(
    r: &Row,
    columns: &serde_json::Value,
    common: &serde_json::Value,
    shell: &serde_json::Value,
    services_l10n: &serde_json::Value,
    startup_l10n: &serde_json::Value,
    history_l10n: &serde_json::Value,
) -> String {
    let mut lines = vec![
        format!("{}: {}", label(&columns["name"]["label"]), r.name),
        format!("{}: {}", label(&columns["pid"]["label"]), r.pid),
        format!("CPU: {}", percent(r.cpu)),
        format!("{}: {}", label(&common["resource"]["memory"]), memory(r)),
        format!("GPU: {}", percent(r.gpu)),
        format!(
            "{}: {}",
            label(&shell["status"]["threads"]),
            number(r.threads)
        ),
        format!(
            "{}: {}",
            label(&history_l10n["ui"]["handles"]),
            number(r.fds)
        ),
        format!(
            "{}: {}",
            label(&columns["diskRead"]["label"]),
            rate(r.io[0])
        ),
        format!(
            "{}: {}",
            label(&columns["diskWrite"]["label"]),
            rate(r.io[1])
        ),
        format!("{}: {}", label(&columns["io"]["label"]), rate(r.io[2])),
    ];
    if !r.user.is_empty() {
        lines.push(format!(
            "{}: {}",
            label(&services_l10n["scope"]["user"]),
            r.user
        ));
    }
    if !r.executable.is_empty() {
        lines.push(format!(
            "{}: {}",
            label(&startup_l10n["column"]["location"]),
            r.executable
        ));
    }
    if !r.service.is_empty() {
        lines.push(format!(
            "{}: {}",
            label(&services_l10n["column"]["display"]),
            r.service
        ));
    }
    lines.join("\n")
}

fn is_modifier_key_name(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "control"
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
    )
}

fn expand_tilde_with_home(raw: &str, home: Option<&std::ffi::OsStr>) -> String {
    if raw == "~" {
        if let Some(h) = home.filter(|h| !h.is_empty()) {
            return std::path::PathBuf::from(h).to_string_lossy().into_owned();
        }
    } else if let Some(rest) = raw.strip_prefix("~/")
        && let Some(h) = home.filter(|h| !h.is_empty())
    {
        return std::path::PathBuf::from(h)
            .join(rest)
            .to_string_lossy()
            .into_owned();
    }
    raw.to_owned()
}

fn expand_tilde(raw: &str) -> String {
    let home = std::env::var_os("HOME");
    expand_tilde_with_home(raw, home.as_deref())
}

fn parse_run_task_command_with_home(
    raw: &str,
    home: Option<&std::ffi::OsStr>,
) -> Result<Vec<String>, String> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Quote {
        None,
        Single,
        Double,
    }

    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote = Quote::None;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            if quote == Quote::Double && !matches!(ch, '"' | '\\') {
                current.push('\\');
            }
            current.push(ch);
            escaped = false;
            in_token = true;
            continue;
        }

        match quote {
            Quote::None => match ch {
                '\\' => {
                    escaped = true;
                    in_token = true;
                }
                '\'' => {
                    quote = Quote::Single;
                    in_token = true;
                }
                '"' => {
                    quote = Quote::Double;
                    in_token = true;
                }
                c if c.is_whitespace() => {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                }
                c => {
                    current.push(c);
                    in_token = true;
                }
            },
            Quote::Single => {
                if ch == '\'' {
                    quote = Quote::None;
                } else {
                    current.push(ch);
                }
            }
            Quote::Double => match ch {
                '\\' => escaped = true,
                '"' => quote = Quote::None,
                c => current.push(c),
            },
        }
    }

    if escaped {
        return Err("Trailing backslash escape".to_owned());
    }
    if quote != Quote::None {
        return Err("Unclosed quote in command".to_owned());
    }
    if in_token {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return Err("Empty command".to_owned());
    }

    tokens[0] = expand_tilde_with_home(&tokens[0], home);
    Ok(tokens)
}

fn parse_run_task_command(raw: &str) -> Result<Vec<String>, String> {
    let home = std::env::var_os("HOME");
    parse_run_task_command_with_home(raw, home.as_deref())
}

fn is_executable_file(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
}

fn looks_like_explicit_path(trimmed: &str) -> bool {
    trimmed == "~"
        || trimmed.starts_with("~/")
        || trimmed.starts_with('/')
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || trimmed.contains('/')
}

fn spawn_detached(program: &str, args: &[&str]) -> Result<(), std::io::Error> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: `setsid` is async-signal-safe and detaches the child into its own
    // session and process group before `exec`.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    let child_slot = Arc::new(Mutex::new(Some(child)));
    let reap_slot = child_slot.clone();
    if std::thread::Builder::new()
        .name("argus-task-reap".into())
        .spawn(move || {
            if let Some(mut child) = reap_slot.lock().ok().and_then(|mut g| g.take()) {
                let _ = child.wait();
            }
        })
        .is_err()
        && let Some(mut child) = child_slot.lock().ok().and_then(|mut g| g.take())
    {
        let _ = child.wait();
    }
    Ok(())
}

fn launch_run_task(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Empty command".to_owned());
    }

    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("file://")
    {
        return spawn_detached("xdg-open", &[trimmed]).map_err(|e| e.to_string());
    }

    if looks_like_explicit_path(trimmed) {
        let expanded_whole = expand_tilde(trimmed);
        let whole_path = std::path::Path::new(&expanded_whole);
        if whole_path.is_dir() || (whole_path.is_file() && !is_executable_file(whole_path)) {
            return spawn_detached("xdg-open", &[&expanded_whole]).map_err(|e| e.to_string());
        }
    }

    let tokens = parse_run_task_command(trimmed)?;
    let prog = &tokens[0];
    let arg_refs: Vec<&str> = tokens[1..].iter().map(String::as_str).collect();
    if tokens.len() == 1 && looks_like_explicit_path(prog) {
        let p = std::path::Path::new(prog);
        if p.is_dir() || (p.is_file() && !is_executable_file(p)) {
            return spawn_detached("xdg-open", &[prog]).map_err(|e| e.to_string());
        }
    }

    match spawn_detached(prog, &arg_refs) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && tokens.len() == 1 => {
            let p = std::path::Path::new(prog);
            if p.exists() {
                spawn_detached("xdg-open", &[prog]).map_err(|e| e.to_string())
            } else {
                Err(err.to_string())
            }
        }
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CloseProbe;

    impl Render for CloseProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    #[gpui::test]
    fn closing_window_during_entity_update_defers_observer(cx: &mut gpui::TestAppContext) {
        let counter = cx.update(|cx| cx.new(|_| 0usize));
        let window = cx.add_window(|_, _| CloseProbe);
        let observed = counter.clone();
        let _subscription = cx.update(|cx| {
            on_window_closed_deferred(cx, move |cx, id| {
                if id == window.window_id() {
                    observed.update(cx, |count, _| *count += 1);
                }
            })
        });

        counter.update(cx, |count, cx| {
            *count += 1;
            window
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
        });
        cx.run_until_parked();
        assert_eq!(counter.read_with(cx, |count, _| *count), 2);
    }

    #[test]
    fn sorting_preserves_identity_and_breaks_ties_by_pid() {
        let row = |pid, cpu| Row {
            io: [None; 3],
            fds: None,
            executable: String::new(),
            service: String::new(),
            pid,
            start: 1,
            cpu,
            gpu: None,
            name: pid.to_string(),
            parent: None,
            threads: None,
            rss_kib: Some(20),
            uid: None,
            user: String::new(),
            is_system: false,
            state: 'S',
            badges: crate::sample::ProcessBadges::default(),
        };
        let rows = [row(9, None), row(3, Some(1.)), row(7, Some(5.))];
        assert_eq!(order(&rows, 3, true), [2, 1, 0]);
        assert_eq!(order(&rows, 4, true), [1, 2, 0]);
        let mut gpu_rows = rows;
        gpu_rows[0].gpu = Some(40.);
        gpu_rows[2].gpu = Some(10.);
        assert_eq!(order(&gpu_rows, 8, true), [0, 2, 1]);
        assert_eq!(order(&gpu_rows, 1, false), [1, 2, 0]);
    }

    #[test]
    fn search_caret_blinks_resets_and_stops_on_blur() {
        let mut caret = SearchCaret::default();
        assert!(!caret.is_visible());

        let g1 = caret.focus();
        assert!(caret.is_visible());
        assert!(caret.tick(g1));
        assert!(!caret.is_visible());
        assert!(caret.tick(g1));
        assert!(caret.is_visible());

        // Typing resets visibility to lit and invalidates the old timer generation.
        assert!(caret.tick(g1));
        assert!(!caret.is_visible());
        let g2 = caret.keep_lit().expect("active caret must reset");
        assert_ne!(g1, g2);
        assert!(caret.is_visible());
        assert!(!caret.tick(g1));
        assert!(caret.is_visible());
        assert!(caret.tick(g2));
        assert!(!caret.is_visible());

        // Blurring hides caret and stops active timers cleanly.
        assert!(caret.blur());
        assert!(!caret.is_visible());
        assert!(!caret.tick(g2));
        assert_eq!(caret.keep_lit(), None);
        assert!(!caret.blur());
    }

    #[test]
    fn sanitize_window_size_clamps_and_recovers_non_finite() {
        assert_eq!(
            sanitize_window_size(size(px(0.), px(0.))),
            size(px(800.), px(560.))
        );
        assert_eq!(
            sanitize_window_size(size(px(400.), px(300.))),
            size(px(800.), px(560.))
        );
        assert_eq!(
            sanitize_window_size(size(px(f32::INFINITY), px(700.))),
            size(px(1000.), px(678.))
        );
        assert_eq!(
            sanitize_window_size(size(px(900.), px(f32::NAN))),
            size(px(1000.), px(678.))
        );
        assert_eq!(
            sanitize_window_size(size(px(1280.), px(800.))),
            size(px(1280.), px(800.))
        );
    }

    #[test]
    fn visible_process_target_respects_hide_query_tree_apps_and_user_collapse() {
        let make_row =
            |pid: u32, name: &str, user: &str, is_system: bool, parent: Option<u64>| Row {
                io: [None; 3],
                fds: None,
                executable: format!("/usr/bin/{name}"),
                service: String::new(),
                pid,
                start: pid as u64 * 10,
                cpu: Some(1.0),
                gpu: None,
                name: name.to_owned(),
                parent,
                threads: Some(1),
                rss_kib: Some(1024),
                uid: Some(1000),
                user: user.to_owned(),
                is_system,
                state: 'S',
                badges: ProcessBadges::default(),
            };
        let rows = [
            make_row(1, "systemd", "root", true, None),
            make_row(10, "firefox", "alice", false, None),
            make_row(11, "firefox", "alice", false, Some(10)),
            make_row(20, "bash", "bob", false, None),
        ];
        let rules = crate::settings::ProcessHideRules::default();
        let sorted = vec![0, 1, 2, 3];

        // Hidden system process cannot be targeted when hide_system is enabled.
        let mut view = View {
            hide_system: true,
            ..Default::default()
        };
        assert!(
            resolve_selected_visible_process_target(
                (1, 10),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_none()
        );
        assert!(has_hidden_system_process_match(
            &rows, true, &rules, "systemd"
        ));
        assert!(!has_hidden_system_process_match(
            &rows,
            true,
            &rules,
            "nonexistent"
        ));

        // Filtered-out process cannot be targeted when query excludes it.
        view.hide_system = false;
        view.query = "bash".into();
        assert!(
            resolve_selected_visible_process_target(
                (10, 100),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_none()
        );
        assert!(
            resolve_selected_visible_process_target(
                (20, 200),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_some()
        );

        // Collapsed tree branch hides descendant row.
        view.query.clear();
        view.tree = true;
        view.collapsed.insert((10, 100));
        assert!(
            resolve_selected_visible_process_target(
                (11, 110),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_none()
        );

        // Unexpanded apps group hides non-representative member row.
        view.tree = false;
        view.collapsed.clear();
        view.apps = true;
        assert!(
            resolve_selected_visible_process_target(
                (11, 110),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_none()
        );
        view.expanded.insert("firefox".into());
        assert!(
            resolve_selected_visible_process_target(
                (11, 110),
                &view,
                &rows,
                &rules,
                sorted.clone(),
                false,
            )
            .is_some()
        );

        // Collapsed user group hides member rows when grouped by user.
        view.collapsed_users.insert("bob".into());
        assert!(
            resolve_selected_visible_process_target((20, 200), &view, &rows, &rules, sorted, true)
                .is_none()
        );
    }

    #[test]
    fn parse_run_task_command_handles_quotes_escapes_tilde_and_errors() {
        let home = Some(std::ffi::OsStr::new("/home/testuser"));
        assert_eq!(
            parse_run_task_command_with_home("firefox --new-tab https://example.com", home),
            Ok(vec![
                "firefox".to_owned(),
                "--new-tab".to_owned(),
                "https://example.com".to_owned(),
            ])
        );
        assert_eq!(
            parse_run_task_command_with_home(r#"code "/tmp/my project" 'single arg'"#, home),
            Ok(vec![
                "code".to_owned(),
                "/tmp/my project".to_owned(),
                "single arg".to_owned(),
            ])
        );
        assert_eq!(
            parse_run_task_command_with_home(r#"echo hello\ world "a \"b\" \\c""#, home),
            Ok(vec![
                "echo".to_owned(),
                "hello world".to_owned(),
                r#"a "b" \c"#.to_owned(),
            ])
        );
        assert_eq!(
            parse_run_task_command_with_home("~/Documents", home),
            Ok(vec!["/home/testuser/Documents".to_owned()])
        );
        assert_eq!(
            parse_run_task_command_with_home("~", home),
            Ok(vec!["/home/testuser".to_owned()])
        );
        assert!(parse_run_task_command_with_home("   ", home).is_err());
        assert!(parse_run_task_command_with_home(r#"echo "unclosed"#, home).is_err());
        assert!(parse_run_task_command_with_home("echo 'unclosed", home).is_err());
        assert!(parse_run_task_command_with_home("echo trailing\\", home).is_err());
    }

    #[test]
    fn explicit_path_detection_distinguishes_bare_commands_from_paths() {
        assert!(!looks_like_explicit_path("firefox"));
        assert!(!looks_like_explicit_path("htop"));
        assert!(!looks_like_explicit_path("README.md"));
        assert!(looks_like_explicit_path("~"));
        assert!(looks_like_explicit_path("~/Documents"));
        assert!(looks_like_explicit_path("/usr/bin/htop"));
        assert!(looks_like_explicit_path("./run.sh"));
        assert!(looks_like_explicit_path("../notes.txt"));
        assert!(looks_like_explicit_path("sub/dir/file"));
    }

    #[test]
    fn process_details_format_uses_localized_labels_without_placeholders() {
        let processes_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/processes.json")).unwrap();
        let common_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/common.json")).unwrap();
        let shell_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/shell.json")).unwrap();
        let services_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/services.json")).unwrap();
        let startup_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/startup.json")).unwrap();
        let history_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/history.json")).unwrap();

        let row = Row {
            io: [Some(1024.), Some(2048.), Some(3072.)],
            fds: Some(42),
            executable: "/usr/bin/firefox".into(),
            service: "firefox.service".into(),
            pid: 1234,
            start: 99,
            cpu: Some(12.5),
            gpu: Some(3.0),
            name: "firefox".into(),
            parent: Some(1),
            threads: Some(8),
            rss_kib: Some(2048),
            uid: Some(1000),
            user: "alice".into(),
            is_system: false,
            state: 'S',
            badges: ProcessBadges::default(),
        };

        let formatted = format_process_details(
            &row,
            &processes_l10n["column"],
            &common_l10n,
            &shell_l10n,
            &services_l10n,
            &startup_l10n,
            &history_l10n,
        );
        assert!(!formatted.contains("—:"));
        assert!(formatted.contains("文件描述符: 42"));
        assert!(formatted.contains("用户: alice"));
        assert!(formatted.contains("位置: /usr/bin/firefox"));
        assert!(formatted.contains("服务: firefox.service"));
    }
}

struct MainWindowState {
    handle: Option<WindowHandle<Monitor>>,
    window_icon: Option<Arc<image::RgbaImage>>,
    opening: bool,
    reopening: bool,
    main_window_shown_once: bool,
    quitting: bool,
}

fn sanitize_window_size(window_size: Size<gpui::Pixels>) -> Size<gpui::Pixels> {
    let w = f32::from(window_size.width);
    let h = f32::from(window_size.height);
    if !w.is_finite() || !h.is_finite() {
        return size(px(1000.), px(678.));
    }
    size(px(w.max(800.)), px(h.max(560.)))
}

fn show_or_open_main_window(
    state: &Rc<RefCell<MainWindowState>>,
    monitor: &Entity<Monitor>,
    tray: &crate::tray::TrayHandle,
    cx: &mut App,
) {
    if state.borrow().quitting {
        return;
    }

    let existing = state.borrow().handle;
    if let Some(handle) = existing {
        let mut needs_reopen = false;
        let updated = handle.update(cx, |m, window, cx| {
            if window.visibility() == gpui::WindowVisibility::Hidden {
                m.remember_window_size(window);
                needs_reopen = true;
                state.borrow_mut().reopening = true;
                window.remove_window();
            } else {
                window.activate_window();
                m.focus.clone().focus(window, cx);
                cx.notify();
            }
        });
        if updated.is_ok() && !needs_reopen {
            return;
        }
        let mut st = state.borrow_mut();
        st.handle = None;
        st.reopening = false;
    }

    if state.borrow().opening {
        return;
    }

    let win_size = sanitize_window_size(monitor.read(cx).window_size);
    let win_icon = state.borrow().window_icon.clone();

    state.borrow_mut().opening = true;

    let monitor_for_window = monitor.clone();
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, win_size, cx))),
            window_min_size: Some(size(px(800.), px(560.))),
            window_decorations: Some(WindowDecorations::Client),
            app_id: Some(crate::tray::APP_ID.to_owned()),
            icon: win_icon,
            focus: true,
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title("Argus Linux");
            let monitor_for_close = monitor_for_window.clone();
            window.on_window_should_close(cx, move |window, cx| {
                monitor_for_close.update(cx, |m, _| {
                    m.remember_window_size(window);
                });
                true
            });
            monitor_for_window.update(cx, |m, cx| {
                m.window_dark = matches!(
                    window.appearance(),
                    gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
                );
                m.sync_theme_from_settings(Some(window));
                m.update_overlay(cx);
                cx.observe_window_appearance(window, |this, window, cx| {
                    let dark = matches!(
                        window.appearance(),
                        gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
                    );
                    if this.window_dark != dark {
                        this.window_dark = dark;
                        this.sync_theme_from_settings(Some(window));
                        this.update_overlay(cx);
                        cx.notify();
                    }
                })
                .detach();
                cx.observe_window_activation(window, |this, window, cx| {
                    if window.is_window_active() {
                        this.window_active = true;
                    } else {
                        this.on_window_deactivated(cx);
                    }
                })
                .detach();
                let monitor_for_vis = cx.entity().downgrade();
                window
                    .observe_window_visibility(move |visibility, _window, cx| {
                        if let Some(view) = monitor_for_vis.upgrade() {
                            view.update(cx, |this, cx| match visibility {
                                gpui::WindowVisibility::Hidden => this.on_window_minimized(cx),
                                gpui::WindowVisibility::Visible => this.on_window_restored(cx),
                            });
                        }
                    })
                    .detach();
                m.on_window_shown(cx);
                m.focus.clone().focus(window, cx);
            });
            monitor_for_window
        },
    );

    let state_done = state.clone();
    let tray_done = tray.clone();
    cx.spawn(async move |cx| {
        let result = opening.await;
        let _ = cx.update(|cx| {
            let mut st = state_done.borrow_mut();
            st.opening = false;
            st.reopening = false;
            match result {
                Ok(handle) => {
                    if st.quitting {
                        drop(st);
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                        return;
                    }
                    drop(st);
                    if handle
                        .update(cx, |_, window, _| {
                            window.activate_window();
                        })
                        .is_ok()
                    {
                        let mut st = state_done.borrow_mut();
                        st.handle = Some(handle);
                        st.main_window_shown_once = true;
                    }
                }
                Err(err) => {
                    eprintln!("Unable to open Argus Linux: {err}");
                    if !tray_done.is_active() {
                        st.quitting = true;
                        drop(st);
                        tray_done.shutdown();
                        cx.quit();
                    }
                }
            }
        });
    })
    .detach();
}

fn toggle_main_window(
    state: &Rc<RefCell<MainWindowState>>,
    monitor: &Entity<Monitor>,
    tray: &crate::tray::TrayHandle,
    was_active: Option<bool>,
    cx: &mut App,
) {
    if state.borrow().quitting || state.borrow().opening {
        return;
    }
    if monitor.read(cx).settings_ui.is_recording_hotkey() {
        return;
    }

    let existing = state.borrow().handle;
    if let Some(handle) = existing {
        let can_hide_to_tray = {
            let m = monitor.read(cx);
            m.component_settings.keep_running && m.component_settings.tray && tray.is_active()
        };
        let hid = handle.update(cx, |m, window, _| {
            let is_active = window.visibility() != gpui::WindowVisibility::Hidden
                && was_active.unwrap_or_else(|| window.is_window_active());
            if is_active {
                if can_hide_to_tray {
                    m.remember_window_size(window);
                    window.remove_window();
                } else {
                    window.minimize_window();
                }
                true
            } else {
                false
            }
        });
        if matches!(hid, Ok(true)) {
            return;
        }
    }

    show_or_open_main_window(state, monitor, tray, cx);
}

// Window removal may happen while a view is leased by an update. Dispatch
// observers after the current effect cycle returns those leases to the app.
fn on_window_closed_deferred(
    cx: &App,
    callback: impl Fn(&mut App, gpui::WindowId) + 'static,
) -> gpui::Subscription {
    let callback = Rc::new(callback);
    cx.on_window_closed(move |cx, id| {
        let callback = callback.clone();
        cx.defer(move |cx| callback(cx, id));
    })
}

pub fn run(options: crate::tray::LaunchOptions, instance_lock: crate::tray::InstanceLock) {
    Application::with_platform(gpui_platform_linux::current_platform(false))
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            let app_settings = crate::settings::AppSettings::load();
            let tray_runtime = crate::tray::start_services(&options, instance_lock);
            if tray_runtime.duplicate_instance {
                tray_runtime.handle.shutdown();
                cx.quit();
                return;
            }

            let global_hotkey =
                crate::global_hotkey::GlobalHotkeyManager::new(tray_runtime.handle.clone());
            let mut app_settings = app_settings;
            let startup_hotkey = if app_settings.global_hotkey_enabled {
                let parsed = app_settings.parsed_global_hotkey();
                if parsed.is_none() {
                    app_settings.global_hotkey_enabled = false;
                    let _ = app_settings.save();
                }
                parsed
            } else {
                None
            };
            let startup_saved_xfce = app_settings.saved_xfce_toggle_shortcut.clone();

            let monitor = cx.new(|cx| {
                Monitor::new(
                    tray_runtime.handle.clone(),
                    app_settings,
                    global_hotkey.clone(),
                    cx,
                )
            });
            if let Some(hk) = startup_hotkey {
                monitor.update(cx, |m, _| {
                    m.settings_ui.hotkey_busy = true;
                });
                let gh = global_hotkey.clone();
                let mut saved_xfce = startup_saved_xfce;
                let view = monitor.downgrade();
                cx.spawn(async move |cx| {
                    let (res, updated_xfce) = cx
                        .background_executor()
                        .spawn(async move {
                            let res = gh.apply(Some(hk), &mut saved_xfce);
                            (res, saved_xfce)
                        })
                        .await;
                    let _ = cx.update(|cx| {
                        if let Some(view) = view.upgrade() {
                            view.update(cx, |this, cx| {
                                this.settings_ui.hotkey_busy = false;
                                let mut next = this.app_settings.clone();
                                let mut changed = false;
                                if next.saved_xfce_toggle_shortcut != updated_xfce {
                                    next.saved_xfce_toggle_shortcut = updated_xfce;
                                    changed = true;
                                }
                                if let Err(err) = res {
                                    this.settings_ui.hotkey_error =
                                        Some(settings_page::format_hotkey_error(&err));
                                    next.global_hotkey_enabled = false;
                                    changed = true;
                                }
                                if changed {
                                    this.save_app_settings(next);
                                }
                                cx.notify();
                            });
                        }
                    });
                })
                .detach();
            }
            let display_monitor = monitor.downgrade();
            cx.observe_displays(move |_, cx| {
                let monitor = display_monitor.clone();
                cx.defer(move |cx| {
                    if let Some(monitor) = monitor.upgrade() {
                        monitor.update(cx, |m, cx| {
                            m.components_ui.cached_screens = None;
                            m.taskbar_surface_key.clear();
                            if m.component_settings.taskbar.enabled {
                                m.update_taskbar(cx);
                            }
                        });
                    }
                });
            })
            .detach();
            let state = Rc::new(RefCell::new(MainWindowState {
                handle: None,
                window_icon: crate::tray::load_window_icon(),
                opening: false,
                reopening: false,
                main_window_shown_once: false,
                quitting: false,
            }));

            let state_quit = state.clone();
            let tray_quit = tray_runtime.handle.clone();
            let global_hotkey_quit = global_hotkey.clone();
            cx.on_app_quit(move |_| {
                state_quit.borrow_mut().quitting = true;
                global_hotkey_quit.shutdown();
                tray_quit.shutdown();
                async {}
            })
            .detach();

            let state_closed = state.clone();
            let monitor_closed = monitor.clone();
            let tray_closed = tray_runtime.handle.clone();
            let global_hotkey_closed = global_hotkey.clone();
            on_window_closed_deferred(cx, move |cx, closed_id| {
                let popup_closed = monitor_closed
                    .read(cx)
                    .taskbar_popup
                    .is_some_and(|h| h.window_id() == closed_id);
                if popup_closed {
                    monitor_closed.update(cx, |m, cx| {
                        m.on_taskbar_popup_closed(cx);
                    });
                    return;
                }
                let taskbar_closed = monitor_closed
                    .read(cx)
                    .taskbar
                    .is_some_and(|h| h.window_id() == closed_id);
                if taskbar_closed {
                    monitor_closed.update(cx, |m, cx| {
                        m.taskbar = None;
                        m.taskbar_surface_key.clear();
                        m.close_taskbar_popup(cx);
                    });
                    return;
                }
                let overlay_closed = monitor_closed
                    .read(cx)
                    .overlay
                    .is_some_and(|h| h.window_id() == closed_id);
                if overlay_closed {
                    monitor_closed.update(cx, |m, cx| {
                        m.overlay = None;
                        m.change_components(|s| s.desktop = false, cx);
                    });
                    return;
                }
                let mut st = state_closed.borrow_mut();
                let is_main = st.handle.is_some_and(|h| h.window_id() == closed_id);
                if is_main {
                    st.handle = None;
                    let reopening = st.reopening;
                    st.reopening = false;
                    let keep_running = monitor_closed.read(cx).component_settings.keep_running;
                    let tray_requested = monitor_closed.read(cx).component_settings.tray;
                    let should_quit = !reopening
                        && (st.quitting
                            || !keep_running
                            || (tray_requested && !tray_closed.is_active()));
                    if should_quit {
                        st.quitting = true;
                    }
                    drop(st);
                    monitor_closed.update(cx, |m, cx| m.on_window_hidden(cx));
                    if should_quit {
                        global_hotkey_closed.shutdown();
                        tray_closed.shutdown();
                        cx.quit();
                    }
                }
            })
            .detach();

            let state_cmd = state.clone();
            let monitor_cmd = monitor.clone();
            let tray_cmd = tray_runtime.handle.clone();
            let global_hotkey_cmd = global_hotkey.clone();
            let receiver = tray_runtime.receiver;
            cx.spawn(async move |cx| {
                while let Some(cmd) = receiver.recv().await {
                    match cmd {
                        crate::tray::TrayCommand::OpenMain
                        | crate::tray::TrayCommand::OpenComponents => {
                            let components = cmd == crate::tray::TrayCommand::OpenComponents;
                            let _ = cx.update(|cx| {
                                monitor_cmd.update(cx, |m, cx| {
                                    if components {
                                        m.switch_page(Page::Components, cx);
                                    } else {
                                        let page = match m.component_settings.reopen {
                                            crate::components::Reopen::Current => m.page,
                                            crate::components::Reopen::Processes => Page::Processes,
                                            crate::components::Reopen::Performance => {
                                                Page::Performance
                                            }
                                            crate::components::Reopen::Components => {
                                                Page::Components
                                            }
                                        };
                                        if page != m.page {
                                            m.switch_page(page, cx);
                                        }
                                    }
                                });
                                show_or_open_main_window(&state_cmd, &monitor_cmd, &tray_cmd, cx);
                            });
                        }
                        crate::tray::TrayCommand::ShowCurrent => {
                            let _ = cx.update(|cx| {
                                show_or_open_main_window(&state_cmd, &monitor_cmd, &tray_cmd, cx);
                            });
                        }
                        crate::tray::TrayCommand::ToggleMain { was_active } => {
                            let _ = cx.update(|cx| {
                                toggle_main_window(
                                    &state_cmd,
                                    &monitor_cmd,
                                    &tray_cmd,
                                    was_active,
                                    cx,
                                );
                            });
                        }
                        crate::tray::TrayCommand::Quit => {
                            let _ = cx.update(|cx| {
                                state_cmd.borrow_mut().quitting = true;
                                global_hotkey_cmd.shutdown();
                                tray_cmd.shutdown();
                                cx.quit();
                            });
                            return;
                        }
                        crate::tray::TrayCommand::HostOffline => {
                            let state_grace = state_cmd.clone();
                            let monitor_grace = monitor_cmd.clone();
                            let tray_grace = tray_cmd.clone();
                            cx.spawn(async move |cx| {
                                cx.background_executor().timer(Duration::from_secs(8)).await;
                                let _ = cx.update(|cx| {
                                    let st = state_grace.borrow();
                                    if !st.quitting
                                        && st.handle.is_none()
                                        && !st.opening
                                        && !tray_grace.is_active()
                                    {
                                        drop(st);
                                        show_or_open_main_window(
                                            &state_grace,
                                            &monitor_grace,
                                            &tray_grace,
                                            cx,
                                        );
                                    }
                                });
                            })
                            .detach();
                        }
                    }
                }

                let _ = cx.update(|cx| {
                    let st = state_cmd.borrow();
                    if !st.quitting && st.handle.is_none() && !st.opening {
                        drop(st);
                        show_or_open_main_window(&state_cmd, &monitor_cmd, &tray_cmd, cx);
                    }
                });
            })
            .detach();

            if options.hidden && options.enable_tray {
                if !tray_runtime.handle.is_active() {
                    let state_grace = state.clone();
                    let monitor_grace = monitor.clone();
                    let tray_grace = tray_runtime.handle.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_secs(10))
                            .await;
                        let _ = cx.update(|cx| {
                            let st = state_grace.borrow();
                            if !st.quitting
                                && !st.main_window_shown_once
                                && st.handle.is_none()
                                && !st.opening
                                && !tray_grace.was_ever_active()
                                && !tray_grace.is_active()
                                && monitor_grace.read(cx).component_settings.tray
                            {
                                drop(st);
                                show_or_open_main_window(
                                    &state_grace,
                                    &monitor_grace,
                                    &tray_grace,
                                    cx,
                                );
                            }
                        });
                    })
                    .detach();
                }
            } else {
                show_or_open_main_window(&state, &monitor, &tray_runtime.handle, cx);
            }
        });
}
