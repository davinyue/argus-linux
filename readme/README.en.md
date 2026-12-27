<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus logo">

# Argus

**A fast, modern, information-rich Linux task manager**

<!-- languages:start -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-active-dark.svg"><img src="../docs/images/languages/en-active-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Platform](https://img.shields.io/badge/Platform-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![License](https://img.shields.io/badge/License-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Screenshots](#screenshots) · [Features](#features) · [System requirements](#system-requirements) · [Install & build](#build-from-source) · [Shortcuts](#keyboard-shortcuts) · [Permissions & privacy](#privacy) · [Documentation](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Argus Linux main interface preview" width="920">
</picture>

</div>

Argus for Linux is built with Rust and the native GPUI desktop backend. It reads Linux native interfaces (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) directly to deliver low-overhead process monitoring, hardware performance analysis, service/startup/connection management, desktop and taskbar widgets, and comprehensive multi-language and light/dark appearance customization. The project is named after Argus Panoptes, the hundred-eyed giant of Greek mythology.

<a id="screenshots"></a>

## 📸 Screenshots

| Processes (Light · Top navigation) | Processes (Dark · Side navigation) |
| :---: | :---: |
| ![Processes light view](../docs/images/screenshots/processes-light.png) | ![Processes dark side navigation view](../docs/images/screenshots/processes-dark-side.png) |

| Performance & hardware (Dark · CPU overview) | Tray, desktop/taskbar widgets & thresholds (Dark) |
| :---: | :---: |
| ![Performance dark view](../docs/images/screenshots/performance-dark.png) | ![Components and thresholds dark view](../docs/images/screenshots/components-dark.png) |

| Language & appearance (Light · Simplified Chinese) | Language & appearance (Dark · Side navigation · English) |
| :---: | :---: |
| ![Language and appearance light settings](../docs/images/screenshots/settings-appearance-light.png) | ![Language and appearance dark English settings](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Features

- **Process monitoring**: app-grouped, process tree, and flat list views; process overview strip (Auto / Always show / Hide), group processes by user (auto-detects multi-user and disconnected sessions / Always group / Never group), custom system process hide rules shared between Processes and Connections, pause sorting on hover toggle, context menu and end-process confirmation, bounded handle/child-process resource leak alerts, 4 Linux-native name badges (Root privileges, Suspended / Zombie, Container / Sandbox, System service / Kernel), starred pinning, DRM fdinfo per-process GPU usage column, and a detail sidebar.
- **System history & process watch**: inspect CPU, memory, disk, network, GPU, battery, and system metrics over time with reading search, dual axes and multi-tracks, timeline scrubbing, pinned readings, process range statistics, column customization, and historical process name badges. History is stored locally per user and retained for 24 hours.
- **Performance & hardware details**:
  - **CPU**: 60-second trend charts supporting overall view, per-logical-processor view, and kernel-time toggle; details grouped by socket and physical core showing utilization, frequency, `cpuidle` states, thermal sensors, and on-demand read-only RAPL package/core power.
  - **Memory & DDR4 timings**: memory usage chart, composition bar (in use, Zswap, dirty/writeback, standby, free), Slab (`SReclaimable` / `SUnreclaim`), and committed memory; details with per-slot filtering separating factory physical SPD profiles (JEDEC / XMP 2.0 rate, clock, primary timings, voltage, and CRC mismatch indicator) from active configuration (SMBIOS rate and live AMD UMC timings).
  - **Disk & SMART health**: real-time disk active time, read/write throughput, and average response time; background read-only NVMe / ATA SMART health, life remaining, temperature, and attributes via `UDisks2` (with decimal/hex toggle).
  - **Network & multi-GPU**: per-adapter solid/dashed throughput chart, connection type, link speed, and one-click IPv4/IPv6 and MAC address copying; per-GPU multi-engine utilization (grid / focus / list layouts with resizable splitter), dedicated/shared GPU memory, clock/voltage/temperature/fan/power, Vulkan specifications, and PCIe link info; 1 / 2 / 5 s sampling intervals, pause support, and per-device overview/details tab memory.
- **Services, startup & connections**: unified management of `systemd` system and user services (start/stop/restart/startup type/filtering/pinning and notes), XDG autostart directories/user scripts/timers/cron `@reboot` entries, and live TCP/UDP connections (by-app and list views, shared hide rules, closing connections, and ending processes).
- **Components, system tray & threshold alerts**: built-in persistent system tray, floating desktop monitor overlay, and adaptive taskbar monitor bar that matches panel floating state and light/dark contrast (with hover hardware detail cards), plus elevated/critical threshold color alerts across 16 metrics.
- **Language & appearance customization**: runtime switching across Follow system and 13 interface languages (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); Follow system (XDG Desktop Portal) / Light / Dark themes, top and collapsible side navigation bar, 80%–150% overall UI scale, 11–20 px proportional font size, custom interface and monospace fonts, and live cross-section search in Settings.
- **Startup & permissions management**: silent launch on login and default page configuration; the main UI always runs as a standard user with on-demand installation of the sandboxed `argus-privileged` daemon (transparently falling back to `pkexec` when not installed), runtime kernel sensor toggle (including `argus_memory` DKMS module detection and install/uninstall), and rootless `Ctrl+Shift+Esc` shortcut replacement for GNOME, KDE Plasma, XFCE, and Cinnamon.

<a id="system-requirements"></a>

## 💻 System requirements

- **Operating system**: Linux (`x86_64` and `arm64`, verified on Debian 13 and Ubuntu 24.04)
- **Graphics**: a Vulkan-capable X11 / Wayland graphical session and driver
- **Source build dependencies**: Rust 1.100.0 or later, C compiler, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, and `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Install & build

### Install release packages

Download the `.deb` package or portable `.tar.gz` archive for your architecture (`amd64` / `arm64`) from [GitHub Releases](https://github.com/davinyue/argus-linux/releases):

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Build & package from source

Inside a Vulkan-capable graphical session, run from the repository root:

```bash
cargo run --locked -p argus-linux
```

Build the Release binary and create local packages (`.deb` and portable `.tar.gz`):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Optional read-only collection & privileged service

- **Unified privileged service (recommended)**: authorize and install `argus-privileged.socket` on demand under **Settings → Permissions** to handle read-only CPU RAPL power telemetry and system management operations inside a least-privilege sandbox. When not installed, actions authorize on demand via `pkexec`; the main UI always runs as a standard user.
- **Development / non-systemd fallback**: cache `sudo` credentials in a regular terminal and enable read-only collection via environment variables (never launch the GUI itself with `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

See [Linux build and packaging notes](../docs/development/build.md) (in Chinese) for detailed telemetry definitions, the DKMS memory module (`crates/argus-linux/dkms`), security boundaries, and packaging options.

<a id="keyboard-shortcuts"></a>

## 🔑 Keyboard shortcuts

| Action | Keys |
| --- | --- |
| Open search on the current page (Processes / Services / Startup / Connections / Settings) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Switch between main pages (Processes / Performance / Services / Startup / Connections / History) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| End the currently visible selected process (Processes page) | <kbd>Delete</kbd> |
| Paste first clipboard line into an input box | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Clear the current input box | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Confirm or submit the current input | <kbd>Enter</kbd> |
| Close menu/dialog, or clear search query and exit search | <kbd>Esc</kbd> |
| Globally summon Argus (enable in Settings → Permissions) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permissions and privacy

Argus for Linux always runs its main UI as a standard user and processes all process, hardware, and sensor data locally in read-only mode by default, without writing to hardware registers or memory EEPROMs. Privileged service or `pkexec` authorization is requested only when you explicitly trigger system administration or kernel module actions. It contains no usage telemetry, ad tracking, or automatic crash reporting. See the [privacy policy](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentation

| Document | Overview |
| --- | --- |
| [Linux build and packaging notes](../docs/development/build.md) | Build dependencies, view capabilities, RAPL/DKMS permission boundaries, `.deb`/`.tar.gz` packaging, and release workflow (in Chinese) |
| [Privacy policy](../PRIVACY.md#english) | Local data handling and permission details |
| [Third-party notices](../THIRD-PARTY-NOTICES.txt) | All third-party dependencies and their license notices |

## 🙏 Acknowledgements

Built on the following open-source projects:

| Project | Purpose |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Native desktop rendering and Linux graphics backend |
| [serde_json](https://github.com/serde-rs/json) | Configuration and localization parsing |
| [Argus](https://github.com/Ray-lea/Argus) | Upstream architecture, UI design, and localization resources |

## 📄 License

Argus is free software, released under the [GNU Affero General Public License](../LICENSE), version 3 or any later version (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Linux task manager · © 2026 Argus contributors</sub>
</div>
