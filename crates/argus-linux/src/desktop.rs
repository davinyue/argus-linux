use crate::{
    chart::chart,
    connections::{
        CloseConnectionError, ConnectionCollector, ConnectionItem, ConnectionSnapshot,
        EndProcessError, EndProcessTarget,
    },
    icons,
    process_view::View,
    sample::{Row, Sample},
    services::{
        ActionError, ServiceAction, ServiceCollector, ServiceKey, ServiceScope, ServiceSnapshot,
        StartType, StartTypeChoice,
    },
    startup::{StartupCollector, StartupItem, StartupSnapshot},
};
use gpui::{
    App, Application, Bounds, Context, Entity, FocusHandle, Image, ImageFormat, KeyDownEvent,
    QuitMode, ScrollStrategy, Size, UniformListScrollHandle, Window, WindowBounds,
    WindowDecorations, WindowHandle, WindowOptions, div, img, prelude::*, px, rgb, size,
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
    interval: u64,
    config: serde_json::Value,
    selected: Option<(u32, u64)>,
    trace: Vec<[Option<f64>; 2]>,
    sort: usize,
    descending: bool,
    paused: bool,
    logo: Arc<Image>,
    shell: serde_json::Value,
    common: serde_json::Value,
    perf: serde_json::Value,
    parent: String,
    page: Page,
    is_root: bool,
    columns: serde_json::Value,
    services_l10n: Arc<serde_json::Value>,
    startup_l10n: Arc<serde_json::Value>,
    connections_l10n: Arc<serde_json::Value>,
    actions_l10n: serde_json::Value,
    processes_l10n: serde_json::Value,
    services_ui: services_page::ServicesUi,
    service_collector: Arc<Mutex<ServiceCollector>>,
    startup_ui: startup_page::StartupUi,
    startup_collector: Arc<Mutex<StartupCollector>>,
    connections_ui: connections_page::ConnectionsUi,
    connection_collector: Arc<Mutex<ConnectionCollector>>,
    tray: crate::tray::TrayHandle,
    app_settings: crate::settings::AppSettings,
    settings_ui: settings_page::SettingsUi,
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
    window_size: Size<gpui::Pixels>,
}

const DELETE_ACCESS_DENIED_TMPL: &str =
    "没有权限删除服务 {name}。请通过系统授权或以管理员身份运行 Argus。";

fn startup_toggle_error_message(name: &str, err: &ActionError) -> String {
    match err {
        ActionError::AccessDenied(_) => format!(
            "没有权限更改启动项 {name}。修改系统级计划任务或系统配置需要通过系统授权或以管理员身份运行 Argus。"
        ),
        ActionError::AuthCancelled => format!("已取消对启动项 {name} 的权限授权。"),
        ActionError::NotFound => format!("找不到启动项 {name}。"),
        ActionError::InvalidUnit => {
            format!("启动项 {name} 的目标路径或单元名称无效，已拒绝更改。")
        }
        ActionError::Failed(detail) => {
            let reason = if detail.is_empty() {
                "操作失败"
            } else {
                detail.as_str()
            };
            format!("无法更改启动项 {name}：{reason}")
        }
    }
}

fn startup_delete_error_message(item: &StartupItem, err: &ActionError) -> String {
    let name = &item.name;
    match err {
        ActionError::AccessDenied(detail) => {
            if !item.deletable || detail == "该启动项仅支持禁用" {
                format!("不能删除启动项 {name}，此项仅可禁用。")
            } else {
                format!("没有权限删除启动项 {name}。请通过系统授权或以管理员身份运行 Argus。")
            }
        }
        ActionError::AuthCancelled => format!("已取消删除启动项 {name} 的权限授权。"),
        ActionError::NotFound => format!("找不到启动项 {name}。"),
        ActionError::InvalidUnit => {
            format!("启动项 {name} 不在允许的安全目录内或单元名称无效，已拒绝删除。")
        }
        ActionError::Failed(detail) => {
            let reason = if detail.is_empty() {
                "操作失败"
            } else {
                detail.as_str()
            };
            format!("无法删除启动项 {name}：{reason}")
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
    fn new(tray: crate::tray::TrayHandle, cx: &mut Context<Self>) -> Self {
        let shell: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/shell.json")).unwrap();
        let common: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/common.json")).unwrap();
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
            loop {
                let old = previous.clone();
                let now = crate::history::now();
                let include_processes = last_process_sample
                    .is_none_or(|t| now < t || now - t >= crate::history::PROCESS_PERIOD);
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let out = Sample::read(&old).map(|sample| {
                            let record = crate::history::Record::from_sample(
                                &sample,
                                now,
                                include_processes,
                            );
                            (sample, record)
                        });
                        crate::memory_tuning::trim_throttled(Duration::from_secs(300));
                        out
                    })
                    .await;
                if let Ok((current, record)) = result {
                    previous = Arc::new(current);
                    let Ok(recorded) = view.update(cx, |this, cx| {
                        if this.paused {
                            return false;
                        }
                        this.sample = previous.clone();
                        this.history_store.record(record);
                        let s = this.sample.clone();
                        let mem_pct = (s.capacity > 0)
                            .then(|| s.memory_kib as f64 * 100. / s.capacity as f64);
                        this.tray.update_tooltip(s.cpu, mem_pct);
                        this.record_components();
                        let sum = |i: usize| Some(s.rates[i]? + s.rates[i + 1]?);
                        this.cpu_ui.record(&s.hw);
                        if matches!(
                            this.rapl_setup,
                            crate::rapl::Setup::Offer | crate::rapl::Setup::Failed
                        ) && s.hw.telemetry.power[0].is_some()
                        {
                            this.rapl_setup = crate::rapl::Setup::Hidden;
                        }
                        this.history
                            .push([s.cpu, mem_pct, sum(0), sum(2), s.hw.busy, s.kernel]);
                        this.disks.retain(|id, _| s.hw.disks.contains_key(id));
                        for (key, disk) in &s.hw.disks {
                            let (seq, v) = this.disks.entry(key.clone()).or_default();
                            if *seq != disk.sequence {
                                v.clear();
                                seq.clone_from(&disk.sequence);
                            }
                            v.push(disk.point);
                            if v.len() > 60 {
                                v.remove(0);
                            }
                        }
                        this.nics
                            .retain(|name, _| s.hw.nics.iter().any(|n| n.name == *name));
                        for nic in &s.hw.nics {
                            let (ifindex, v) = this.nics.entry(nic.name.clone()).or_default();
                            if *ifindex != nic.ifindex {
                                v.clear();
                                *ifindex = nic.ifindex;
                            }
                            v.push(nic.point);
                            if v.len() > 60 {
                                v.remove(0);
                            }
                        }
                        this.gpus
                            .retain(|id, _| s.hw.gpus.iter().any(|g| g.id == *id));
                        for gpu in &s.hw.gpus {
                            let v = this.gpus.entry(gpu.id.clone()).or_default();
                            v.push(gpu.point.clone());
                            if v.len() > 60 {
                                v.remove(0);
                            }
                        }
                        if this.history.len() > 60 {
                            this.history.remove(0);
                        }
                        this.update_overlay(cx);
                        this.update_taskbar(cx);
                        let current = s
                            .rows
                            .iter()
                            .find(|r| Some((r.pid, r.start)) == this.selected);
                        if let Some(r) = current {
                            this.trace.push([r.cpu, r.rss_kib.map(|v| v as f64)]);
                            if this.trace.len() > 60 {
                                this.trace.remove(0);
                            }
                        }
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
                let Ok(delay) = view.update(cx, |this, _| {
                    if this.component_settings.desktop || this.component_settings.taskbar.enabled {
                        1
                    } else if this.window_open {
                        this.interval
                    } else {
                        this.component_settings.background_seconds
                    }
                }) else {
                    break;
                };
                cx.background_executor()
                    .timer(Duration::from_secs(delay))
                    .await;
            }
        })
        .detach();
        let processes_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/processes.json")).unwrap();
        let services_l10n: Arc<serde_json::Value> = Arc::new(
            serde_json::from_str(include_str!("../../../locales/zh-CN/services.json")).unwrap(),
        );
        let startup_l10n: Arc<serde_json::Value> = Arc::new(
            serde_json::from_str(include_str!("../../../locales/zh-CN/startup.json")).unwrap(),
        );
        let connections_l10n: Arc<serde_json::Value> = Arc::new(
            serde_json::from_str(include_str!("../../../locales/zh-CN/connections.json")).unwrap(),
        );
        let actions_l10n: serde_json::Value =
            serde_json::from_str(include_str!("../../../locales/zh-CN/actions.json")).unwrap();
        let empty = label(&processes_l10n["noMatch"]);
        let columns = processes_l10n["column"].clone();
        let service_collector = Arc::new(Mutex::new(ServiceCollector::new()));
        let svc_collector = service_collector.clone();
        cx.spawn(async move |view, cx| {
            let initial = {
                let c = svc_collector.clone();
                cx.background_executor()
                    .spawn(async move { c.lock().map(|mut g| g.collect(true)).unwrap_or_default() })
                    .await
            };
            if view
                .update(cx, |this, cx| {
                    this.services_ui.refresh_in_flight =
                        this.services_ui.refresh_in_flight.saturating_sub(1);
                    if this.services_ui.refresh_seq == 0 {
                        this.apply_service_snapshot(initial, cx);
                    }
                })
                .is_err()
            {
                return;
            }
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
                        if this.services_ui.refresh_seq != seq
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
        let mut services_ui = services_page::ServicesUi::new();
        services_ui.refresh_in_flight = 1;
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
                        if this.startup_ui.refresh_seq != seq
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
                        if this.connections_ui.refresh_seq != seq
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
        let app_settings = crate::settings::AppSettings::load();
        crate::settings::sync_kernel_sensors_enabled(app_settings.kernel_sensors_enabled);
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
            history_store: crate::history::History::new(),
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
            interval: 1,
            config: serde_json::from_str(include_str!("../../../locales/zh-CN/details.json"))
                .unwrap(),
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
            shell,
            common,
            perf: serde_json::from_str(include_str!("../../../locales/zh-CN/performance.json"))
                .unwrap(),
            parent: serde_json::from_str::<serde_json::Value>(include_str!(
                "../../../locales/zh-CN/details.json"
            ))
            .unwrap()["parent"]
                .as_str()
                .unwrap()
                .to_owned(),
            tray,
            app_settings,
            settings_ui: settings_page::SettingsUi::new(),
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
            window_size: size(px(1000.), px(678.)),
        }
    }

    fn on_window_shown(&mut self, cx: &mut Context<Self>) {
        self.window_open = true;
        if self.health.is_empty() && !self.sample.hw.disks.is_empty() && !self.paused {
            self.refresh_health(cx);
        }
        match self.page {
            Page::Services
                if self.services_ui.refresh_in_flight == 0
                    && (!self.services_ui.snapshot.loaded
                        || self
                            .services_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))) =>
            {
                self.refresh_services(false, cx);
            }
            Page::Startup if self.settings_ui.startup_dirty => {
                self.settings_ui.startup_dirty = false;
                self.refresh_startup(true, cx);
            }
            Page::Startup
                if self.startup_ui.refresh_in_flight == 0
                    && (!self.startup_ui.snapshot.loaded
                        || self
                            .startup_ui
                            .last_refresh
                            .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))) =>
            {
                self.refresh_startup(false, cx);
            }
            Page::Settings => {
                self.refresh_settings_autostart();
                self.refresh_permissions_status(cx);
            }
            Page::Connections
                if self.connections_ui.refresh_in_flight == 0
                    && (!self.connections_ui.snapshot.loaded
                        || self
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
        self.held || self.scrollbar_held.get()
    }

    fn on_window_hidden(&mut self, cx: &mut Context<Self>) {
        self.window_open = false;
        self.blur_search();
        self.held = false;
        self.scrollbar_held.set(false);
        self.menu = false;
        self.cpu_ui.menu = None;
        self.gpu_ui.clear_transient();
        self.services_ui.clear_transient();
        self.startup_ui.clear_transient();
        self.connections_ui.clear_transient();
        self.components_ui.clear_transient();
        self.settings_ui.clear_transient();
        self.history_ui.release_caches();
        let keep = if self.component_settings.taskbar.enabled {
            16
        } else {
            0
        };
        self.icon_cache
            .update(cx, |cache, cx| cache.trim_to(keep, cx));
        crate::memory_tuning::trim_now();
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
const COLORS: [u32; 5] = [0x008ec6, 0x7251ff, 0xd58100, 0x0ba651, 0xe82f72];
const MUTED: u32 = 0x5c6178;
const PANEL: u32 = 0xf7fafc;
const EDGE: u32 = 0xe2e5eb;
const INK: u32 = 0x20212d;
const BLUE: u32 = 0x006ac7;
const SEARCH_CARET_BLINK: Duration = Duration::from_millis(530);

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
    match n {
        None => "—".into(),
        Some(v) if v >= 1_000_000. => format!("{:.1} MB/s", v / 1e6).replace(".0 MB", " MB"),
        Some(v) => format!("{:.0} KB/s", v / 1000.),
    }
}
fn number(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), |v| v.to_string())
}
fn memory(row: &Row) -> String {
    row.rss_kib
        .map_or_else(|| "—".into(), |v| format!("{:.1} MiB", v as f64 / 1024.))
}
fn horizontal() -> gpui::Div {
    div().flex().items_center()
}
fn column() -> gpui::Div {
    div().flex().flex_col()
}
fn label(v: &serde_json::Value) -> String {
    v.as_str().unwrap().to_owned()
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

impl Monitor {
    fn table(&mut self, cx: &mut Context<Self>, wide: bool, width: f32) -> gpui::Div {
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
        sorted.sort_by_key(|&i| !self.view.favorites.contains(&key(i)));
        if self.view.hide_idle && self.view.query.is_empty() {
            sorted.retain(|&i| s.rows[i].rss_kib.is_some());
        }
        let total = sorted.len();
        let indices = self.view.entries(&s.rows, sorted);
        let chosen = indices
            .iter()
            .map(|e| &s.rows[e.index])
            .find(|r| Some((r.pid, r.start)) == self.selected);
        let selected = chosen.map(|r| (r.pid, r.start));
        let threads = label(&self.shell["status"]["threads"]);
        let mem = label(&self.common["resource"]["memory"]);
        let ids = columns::visible(width - 42. - if wide { 346. } else { 0. });
        let head = self.headings(
            &ids,
            if self.view.query.trim().is_empty() {
                total
            } else {
                indices.len()
            },
            cx,
        );
        let mut content = horizontal()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_lg()
            .overflow_hidden()
            .bg(gpui::rgba(0xffffffa8));
        let mut detail = column()
            .id("details")
            .overflow_y_scroll()
            .w(px(346.))
            .flex_shrink_0()
            .border_l_1()
            .border_color(rgb(EDGE))
            .h_full()
            .bg(rgb(PANEL))
            .rounded_lg()
            .p_4()
            .gap_3();
        if let Some(r) = chosen {
            detail = detail
                .child(div().text_lg().truncate().child(r.name.clone()))
                .child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(format!("PID  {}", r.pid)),
                );
            for (key, value, color) in [
                ("CPU".to_string(), percent(r.cpu), COLORS[0]),
                (mem, memory(r), COLORS[1]),
                ("GPU".to_string(), percent(r.gpu), COLORS[4]),
                (threads, number(r.threads), INK),
                (self.parent.clone(), number(r.parent), INK),
            ] {
                detail = detail.child(
                    horizontal()
                        .justify_between()
                        .border_t_1()
                        .border_color(rgb(EDGE))
                        .pt_3()
                        .child(div().text_color(rgb(MUTED)).child(key))
                        .child(div().text_color(rgb(color)).child(value)),
                );
                if color == COLORS[0] || color == COLORS[1] {
                    let index = usize::from(color == COLORS[1]);
                    let samples: Vec<_> = self.trace.iter().map(|v| v[index]).collect();
                    let limit = samples.iter().flatten().copied().fold(1., f64::max) * 1.1;
                    detail = detail.child(
                        div()
                            .h(px(72.))
                            .flex_shrink_0()
                            .child(chart(samples, color, limit, true)),
                    );
                }
            }
            if let Some(p) = s.rows.iter().find(|p| Some(p.pid as u64) == r.parent) {
                detail = detail.child(
                    div()
                        .text_right()
                        .truncate()
                        .text_color(rgb(MUTED))
                        .child(p.name.clone()),
                );
            }
        }
        if chosen.is_none() {
            detail = self.overview(cx);
        }

        if indices.is_empty() {
            return content
                .child(
                    column().flex_1().min_w_0().h_full().child(head).child(
                        div()
                            .p_4()
                            .truncate()
                            .child(self.empty.replace("{query}", &self.view.query)),
                    ),
                )
                .when(wide, |d| d.child(detail));
        }
        let view = cx.entity().downgrade();
        let apps = self.view.apps;
        let expanded = self.view.expanded.clone();
        let tree = (self.view.tree || apps) && self.view.query.trim().is_empty();
        let collapsed = self.view.collapsed.clone();
        let icons = self.icons.clone();
        let icon_cache = self.icon_cache.clone();
        let logo = self.logo.clone();
        let list = uniform_list("processes", indices.len(), move |range, _, _| {
            range
                .map(|i| {
                    let entry = &indices[i];
                    let r = &s.rows[entry.index];
                    let toggle = view.clone();
                    let icon = if r.pid == std::process::id() {
                        Some(img(logo.clone()))
                    } else {
                        icons
                            .get(&r.name.to_lowercase())
                            .map(|path| img(path.clone()).image_cache(&icon_cache))
                    };
                    let branch = entry.branch;
                    let name = r.name.clone();
                    let folded = if apps {
                        !expanded.contains(&name)
                    } else {
                        collapsed.contains(&(r.pid, r.start))
                    };
                    let id = (r.pid, r.start);
                    let view = view.clone();
                    horizontal()
                        .id(("pid", r.pid as usize))
                        .h(px(30.))
                        .w_full()
                        .px(px(6.))
                        .when(selected == Some(id), |d| d.bg(rgb(0xd9ecfc)))
                        .when(selected != Some(id), |d| d.hover(|d| d.bg(rgb(0xe9eff2))))
                        .cursor_pointer()
                        .child(
                            cell(0)
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(tree, |d| {
                                    d.pl(px(entry.depth.min(10) as f32 * 15.)).child(
                                        div()
                                            .w(px(15.))
                                            .flex_shrink_0()
                                            .text_center()
                                            .when(branch, |d| {
                                                d.text_color(rgb(MUTED)).child(if folded {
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
                                                        if !this.view.expanded.insert(name.clone())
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
                                            .size(px(16.))
                                            .flex_shrink_0()
                                            .rounded_md()
                                            .bg(rgb(0xe4ecf5))
                                            .text_xs()
                                            .text_color(rgb(COLORS[r.name.len() % 4]))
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
                                    d.child(image.size(px(16.)).flex_shrink_0())
                                })
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .max_w(gpui::relative(0.6))
                                        .truncate()
                                        .child(r.name.clone()),
                                )
                                .when(apps && branch, |d| {
                                    d.child(
                                        div()
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .px(px(6.))
                                            .bg(rgb(0xeaf0f5))
                                            .text_size(px(11.))
                                            .child(entry.members.to_string()),
                                    )
                                })
                                .child(
                                    div().truncate().text_color(rgb(0x8c93a8)).child(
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
                        .children(ids.iter().skip(1).map(|&i| columns::reading(r, i)))
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.blur_search();
                                this.trace.clear();
                                this.selected = if this.selected == Some(id) {
                                    None
                                } else {
                                    Some(id)
                                };
                                cx.notify();
                            });
                        })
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
        content.when(wide, |d| d.child(detail))
    }
}

impl Monitor {
    pub(super) fn focus_search(&mut self, cx: &mut Context<Self>) {
        if !self.search {
            self.text_input = Default::default();
        }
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
        if self.page == Page::History && page != Page::History {
            self.history_ui.release_caches();
            crate::memory_tuning::trim_throttled(Duration::from_secs(5));
        }
        if matches!(
            self.page,
            Page::Processes | Page::Connections | Page::Startup
        ) && page != self.page
        {
            self.icon_cache
                .update(cx, |cache, cx| cache.trim_to(32, cx));
        }
        self.page = page;
        self.components_ui.clear_transient();
        self.settings_ui.clear_transient();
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
            && self.services_ui.refresh_in_flight == 0
            && (!self.services_ui.snapshot.loaded
                || self
                    .services_ui
                    .last_refresh
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(3)))
        {
            self.refresh_services(false, cx);
        } else if page == Page::Startup {
            if self.settings_ui.startup_dirty {
                self.settings_ui.startup_dirty = false;
                self.refresh_startup(true, cx);
            } else if self.startup_ui.refresh_in_flight == 0
                && (!self.startup_ui.snapshot.loaded
                    || self
                        .startup_ui
                        .last_refresh
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(5)))
            {
                self.refresh_startup(false, cx);
            }
        } else if page == Page::Connections
            && self.connections_ui.refresh_in_flight == 0
            && (!self.connections_ui.snapshot.loaded
                || self
                    .connections_ui
                    .last_refresh
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(2)))
        {
            self.refresh_connections(false, cx);
        } else if page == Page::Settings {
            self.refresh_settings_autostart();
            self.refresh_permissions_status(cx);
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
                if this.services_ui.refresh_seq != seq {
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
                        .replace("{error}", &err.message());
                    this.show_toast(msg, true, cx);
                }
                this.refresh_services(true, cx);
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
                        .replace("{error}", &err.message());
                    this.show_toast(msg, true, cx);
                }
                this.refresh_services(true, cx);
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
                                DELETE_ACCESS_DENIED_TMPL.replace("{name}", &display_name)
                            }
                            ActionError::NotFound => {
                                label(&this.services_l10n["delete"]["error"]["notFound"])
                                    .replace("{name}", &display_name)
                            }
                            _ => label(&this.services_l10n["delete"]["error"]["generic"])
                                .replace("{name}", &display_name)
                                .replace("{error}", &err.message()),
                        };
                        this.show_toast(msg, true, cx);
                    }
                }
                this.refresh_services(true, cx);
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
                if this.startup_ui.refresh_seq != seq {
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
                    let msg = startup_toggle_error_message(&item.name, &err);
                    this.show_toast(msg, is_error, cx);
                }
                this.refresh_startup(true, cx);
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
                        let msg = startup_delete_error_message(&item, &err);
                        this.show_toast(msg, is_error, cx);
                    }
                }
                this.refresh_startup(true, cx);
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
                    let msg = label(&this.common["openFileLocationFailed"])
                        .replace("{error}", &err.message());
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
                    !connections_page::group_members_for_menu(
                        &self.connections_ui.snapshot.items,
                        app_key,
                        &self.connections_ui.marks,
                        self.connections_ui.hide_system,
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
                if this.connections_ui.refresh_seq != seq {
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
                        err.message()
                    } else {
                        let local = item.format_local_endpoint();
                        let remote = item.format_remote_endpoint().unwrap_or_default();
                        label(&this.connections_l10n["close"]["failed"])
                            .replace("{local}", &local)
                            .replace("{remote}", &remote)
                            .replace("{error}", &err.message())
                    };
                    this.show_toast(msg, is_error, cx);
                }
                this.refresh_connections(true, cx);
            });
        })
        .detach();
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
                let res = cx
                    .background_executor()
                    .spawn(async move { crate::connections::end_process(&target) })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    this.connections_ui.busy = false;
                    this.connections_ui.end_modal = None;
                    match res {
                        Ok(()) => {
                            let msg =
                                label(&this.actions_l10n["end"]["done"]).replace("{name}", &name);
                            this.show_toast(msg, false, cx);
                        }
                        Err(EndProcessError::AuthCancelled) => {
                            this.show_toast(EndProcessError::AuthCancelled.message(), false, cx);
                        }
                        Err(err) => {
                            let msg = label(&this.actions_l10n["end"]["failed"])
                                .replace("{name}", &name)
                                .replace("{error}", &err.message());
                            this.show_toast(msg, true, cx);
                        }
                    }
                    this.refresh_connections(true, cx);
                });
            } else {
                let report = cx
                    .background_executor()
                    .spawn(async move { crate::connections::end_processes(&targets) })
                    .await;
                let _ = view.update(cx, |this, cx| {
                    this.connections_ui.busy = false;
                    this.connections_ui.end_modal = None;
                    if report.failed == 0 {
                        let msg = label(&this.actions_l10n["endGroup"]["done"])
                            .replace("{name}", &name)
                            .replace("{count}", &report.ended.to_string());
                        this.show_toast(msg, false, cx);
                    } else if report.ended == 0 {
                        if matches!(report.first_error, Some(EndProcessError::AuthCancelled)) {
                            this.show_toast(EndProcessError::AuthCancelled.message(), false, cx);
                        } else {
                            let err_msg = report
                                .first_error
                                .as_ref()
                                .map_or_else(|| "操作失败".to_owned(), EndProcessError::message);
                            let msg = label(&this.actions_l10n["end"]["failed"])
                                .replace("{name}", &name)
                                .replace("{error}", &err_msg);
                            this.show_toast(msg, true, cx);
                        }
                    } else {
                        let err_msg = report.first_error.as_ref().map_or_else(
                            || "部分进程未能结束".to_owned(),
                            EndProcessError::message,
                        );
                        let msg = label(&this.actions_l10n["endGroup"]["partial"])
                            .replace("{error}", &err_msg)
                            .replace("{count}", &report.failed.to_string());
                        this.show_toast(msg, true, cx);
                    }
                    this.refresh_connections(true, cx);
                });
            }
        })
        .detach();
    }

    fn reveal_process(&mut self, pid: u32, cx: &mut Context<Self>) {
        let Some((name, start, rss_kib)) = self
            .sample
            .rows
            .iter()
            .find(|r| r.pid == pid)
            .map(|r| (r.name.clone(), r.start, r.rss_kib))
        else {
            let msg = label(&self.processes_l10n["pidExited"]).replace("{pid}", &pid.to_string());
            self.show_toast(msg, true, cx);
            return;
        };

        self.page = Page::Processes;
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
        if self.view.apps {
            self.view.expanded.insert(name);
        }
        if self.view.tree {
            self.view.collapsed.clear();
        }
        self.selected = Some((pid, start));
        self.trace.clear();

        let mut sorted = order(&self.sample.rows, self.sort, self.descending);
        let key = |i: usize| (self.sample.rows[i].pid, self.sample.rows[i].start);
        sorted.sort_by_key(|&i| !self.view.favorites.contains(&key(i)));
        if self.view.hide_idle {
            sorted.retain(|&i| self.sample.rows[i].rss_kib.is_some());
        }
        let entries = self.view.entries(&self.sample.rows, sorted);
        if let Some(idx) = entries.iter().position(|e| {
            let r = &self.sample.rows[e.index];
            r.pid == pid && r.start == start
        }) {
            self.scroll.scroll_to_item(idx, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.native_text_keys(k, cx) {
            if matches!(k.key.as_str(), "left" | "right" | "home" | "end") {
                window.invalidate_character_coordinates();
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
        if self.menu && k.key == "escape" {
            self.menu = false;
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
        if k.key == "escape"
            && self.page == Page::Settings
            && self.settings_ui.default_page_menu.take().is_some()
        {
            cx.notify();
            return;
        }

        if k.modifiers.control && !k.modifiers.shift && !k.modifiers.alt {
            match k.key.as_str() {
                "1" => {
                    self.switch_page(Page::Processes, cx);
                    return;
                }
                "2" => {
                    self.switch_page(Page::Performance, cx);
                    return;
                }
                "3" => {
                    self.switch_page(Page::Services, cx);
                    return;
                }
                "4" => {
                    self.switch_page(Page::Startup, cx);
                    return;
                }
                "5" => {
                    self.switch_page(Page::Connections, cx);
                    return;
                }
                "6" => {
                    self.switch_page(Page::History, cx);
                    return;
                }
                _ => {}
            }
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

        if (k.modifiers.control && k.key == "f")
            || (self.page == Page::Processes
                && !self.search
                && !k.modifiers.control
                && !k.modifiers.alt
                && !k.modifiers.platform
                && k.key == "/")
        {
            self.components_ui.clear_transient();
            self.settings_ui.clear_transient();
            self.page = Page::Processes;
            self.focus_search(cx);
            cx.notify();
            return;
        } else if self.page == Page::Performance || !self.search {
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
            let tray_runtime = crate::tray::start_services(&options, instance_lock);
            if tray_runtime.duplicate_instance {
                tray_runtime.handle.shutdown();
                cx.quit();
                return;
            }

            let monitor = cx.new(|cx| Monitor::new(tray_runtime.handle.clone(), cx));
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
            cx.on_app_quit(move |_| {
                state_quit.borrow_mut().quitting = true;
                tray_quit.shutdown();
                async {}
            })
            .detach();

            let state_closed = state.clone();
            let monitor_closed = monitor.clone();
            let tray_closed = tray_runtime.handle.clone();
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
                        tray_closed.shutdown();
                        cx.quit();
                    }
                }
            })
            .detach();

            let state_cmd = state.clone();
            let monitor_cmd = monitor.clone();
            let tray_cmd = tray_runtime.handle.clone();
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
                        crate::tray::TrayCommand::Quit => {
                            let _ = cx.update(|cx| {
                                state_cmd.borrow_mut().quitting = true;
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
