<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus logo">

# Argus

**A fast, modern, information-rich Linux task manager**

<!-- languages:start · node scripts/lang-bar.mjs -->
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

[![Platform](https://img.shields.io/badge/Platform-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![License](https://img.shields.io/badge/License-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Features](#features) · [System requirements](#system-requirements) · [Build from source](#build-from-source) · [Shortcuts](#keyboard-shortcuts) · [Privacy](#privacy) · [Documentation](#documentation)

</div>

Argus for Linux is built with Rust and the native GPUI Linux backend. It reads Linux native interfaces (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) directly to provide low-overhead, read-only process monitoring and hardware telemetry.

<a id="features"></a>

## ✨ Features

- **Process monitoring**: app-grouped, process tree, and flat list views with column sorting, hover order lock, `Ctrl+F` search (name, PID, executable path, and service), starred pinning, RSS filtering, and a detail sidebar.
- **CPU performance and details**: 60-second trend charts with overall, per-logical-processor, and kernel-time modes; details grouped by socket and physical core showing utilization, frequency, `cpuidle` states, thermal sensors, and optional Intel RAPL package/core power.
- **Memory and DDR4 timings**: usage chart, composition bar (in-use, Zswap, dirty/writeback, standby, free), Slab (`SReclaimable` / `SUnreclaim`), and committed memory; details with installed/all slot filtering separating factory physical SPD profiles (JEDEC / XMP 2.0 rate, clock, primary timings, voltage, and base-block CRC mismatch indicator) from active configuration (SMBIOS rate and AMD UMC channel live timings).
- **Disk throughput and SMART health**: real-time disk active time, read/write throughput, and average response time; background read-only NVMe / ATA SMART health, life remaining, temperature, and attributes via `UDisks2` (decimal/hex toggle and manual refresh).
- **Network and GPU overview**: non-loopback network throughput and GPU load, temperature, and power trends with 1 / 2 / 5 s intervals, pause support, and per-device overview/details tab memory.

<a id="system-requirements"></a>

## 💻 System requirements

- **Operating system**: Linux (x86_64, verified on Debian 13)
- **Graphics**: a Vulkan-capable graphical session and driver
- **Build tools**: Rust 1.100.0 or later, C compiler, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Build from source

Run from the repository root inside a Vulkan-capable graphical session:

```bash
cargo run --locked -p argus-linux
```

### Optional read-only telemetry

- **Intel RAPL power**: when `intel-rapl` energy files are root-only, cache sudo credentials and launch as a normal user (do not run the GUI itself under `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/debug/argus-linux
```

- **DDR4 SPD and AMD UMC live timings**: reads existing `ee1004` EEPROMs or a read-only snapshot module; on Debian/Ubuntu AMD Family 19h Model 21h systems, embeds the read-only DKMS module source (`crates/argus-linux/dkms`) for optional in-app installation, or supports `ARGUS_MEMORY_SUDO=1` when interfaces already exist:

```bash
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/debug/argus-linux
```

See [Linux build and feature notes](../docs/development/build.md#linux-实验版) (in Chinese) for data sources and permission boundaries.

<a id="keyboard-shortcuts"></a>

## 🔑 Keyboard shortcuts

| Action | Keys |
| --- | --- |
| Open process search | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Paste first clipboard line into search | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Clear current search query | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Finish search input | <kbd>Enter</kbd> |
| Close menu, or clear query and exit search | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permissions and privacy

Argus for Linux runs as a standard user by default and performs local read-only collection without writing hardware registers or memory EEPROMs. It contains no usage telemetry, ad tracking, or automatic crash reporting. See the [privacy policy](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentation

- [Linux build and feature notes](../docs/development/build.md#linux-实验版) (in Chinese)
- [Privacy policy](../PRIVACY.md#english)
- [Third-party notices](../THIRD-PARTY-NOTICES.txt)

## 🙏 Acknowledgements

Built with [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json), and the upstream [Argus](https://github.com/Ray-lea/Argus) project.

## 📄 License

Argus is free software, released under the [GNU Affero General Public License](../LICENSE), version 3 or any later version (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Task manager for Linux · © 2026 Argus contributors</sub>
</div>
