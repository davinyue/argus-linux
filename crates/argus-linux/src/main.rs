#[cfg(target_os = "linux")]
mod about;
#[cfg(target_os = "linux")]
mod chart;
#[cfg(target_os = "linux")]
mod components;
#[cfg(target_os = "linux")]
mod config_io;
#[cfg(target_os = "linux")]
mod connections;
#[cfg(target_os = "linux")]
mod cpu;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod disk;
#[cfg(target_os = "linux")]
mod dram;
#[cfg(target_os = "linux")]
mod global_hotkey;
#[cfg(target_os = "linux")]
mod gpu;
#[cfg(target_os = "linux")]
mod hardware;
#[cfg(target_os = "linux")]
mod history;
#[cfg(target_os = "linux")]
mod i18n;
#[cfg(target_os = "linux")]
mod icons;
#[cfg(target_os = "linux")]
mod leak;
#[cfg(target_os = "linux")]
mod logging;
#[cfg(target_os = "linux")]
mod memory;
#[cfg(target_os = "linux")]
mod memory_setup;
#[cfg(target_os = "linux")]
mod memory_tuning;
#[cfg(target_os = "linux")]
mod network;
#[cfg(target_os = "linux")]
mod npu;
#[cfg(target_os = "linux")]
mod privileged;
#[cfg(target_os = "linux")]
mod privileged_proto;
#[cfg(target_os = "linux")]
mod process_view;
#[cfg(target_os = "linux")]
mod rapl;
#[cfg(target_os = "linux")]
mod rapl_proto;
#[cfg(target_os = "linux")]
mod rules;
#[cfg(target_os = "linux")]
mod sample;
#[cfg(target_os = "linux")]
mod services;
#[cfg(target_os = "linux")]
mod settings;
#[cfg(target_os = "linux")]
mod smart;
#[cfg(target_os = "linux")]
mod startup;
#[cfg(target_os = "linux")]
mod taskmgr_shortcut;
#[cfg(target_os = "linux")]
mod thresholds;
#[cfg(target_os = "linux")]
mod tray;
#[cfg(target_os = "linux")]
mod units;
#[cfg(target_os = "linux")]
mod updater;

#[cfg(target_os = "linux")]
fn main() {
    memory_tuning::init_allocator();
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(memory_setup::INSTALL)) {
        if let Err(error) = memory_setup::install() {
            eprintln!("Memory setup failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(memory_setup::UNINSTALL))
    {
        if let Err(error) = memory_setup::uninstall() {
            eprintln!("Memory uninstall failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(rapl::INSTALL)) {
        if let Err(error) = rapl::install() {
            eprintln!("RAPL setup failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(privileged::INSTALL)) {
        if let Err(error) = privileged::install() {
            eprintln!("Privileged service setup failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(privileged::UNINSTALL)) {
        if let Err(error) = privileged::uninstall() {
            eprintln!("Privileged service uninstall failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(updater::INSTALL_UPDATE))
    {
        let args: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        if let Err(error) = updater::install_deb_from_cli(&args) {
            eprintln!("Update installation failed: {error}");
            std::process::exit(1);
        }
        return;
    }
    let mut options = tray::LaunchOptions::from_env_and_args();
    options.enable_tray &= components::Settings::load().tray;
    let instance_lock = match tray::acquire_single_instance(options.hidden, options.toggle) {
        tray::SingleInstanceResult::Primary(lock) => lock,
        tray::SingleInstanceResult::Secondary => return,
    };
    logging::init();
    desktop::run(options, instance_lock);
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("argus-linux requires Linux");
    std::process::exit(1);
}
