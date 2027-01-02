<div align="center">

<img src="resources/logo.svg" width="112" height="112" alt="Argus 标志">

# argus-linux

**快速、现代、信息丰富的 Linux 任务管理器**

<!-- languages:start -->
<p align="center">
  <a href="#argus-linux"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/zh-CN-active-dark.svg"><img src="docs/images/languages/zh-CN-active-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="readme/README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/zh-TW-inactive-dark.svg"><img src="docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="readme/README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/en-inactive-dark.svg"><img src="docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="readme/README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/es-inactive-dark.svg"><img src="docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="readme/README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/de-inactive-dark.svg"><img src="docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="readme/README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ja-inactive-dark.svg"><img src="docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="readme/README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ko-inactive-dark.svg"><img src="docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="readme/README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/fr-inactive-dark.svg"><img src="docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="readme/README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ru-inactive-dark.svg"><img src="docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="readme/README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/tr-inactive-dark.svg"><img src="docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="readme/README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/pt-BR-inactive-dark.svg"><img src="docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="readme/README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/uk-inactive-dark.svg"><img src="docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="readme/README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/languages/ar-inactive-dark.svg"><img src="docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![平台](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#-系统要求)
[![许可证](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](LICENSE)

[界面预览](#-界面预览) · [特性](#-特性) · [系统要求](#-系统要求) · [安装与构建](#-安装与构建) · [快捷键](#-快捷键) · [权限与隐私](#-权限与隐私) · [文档](#-文档)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/processes-dark-side.png">
  <img src="docs/images/screenshots/processes-light.png" alt="Argus Linux 主界面预览" width="920">
</picture>

</div>

Argus Linux 版采用 Rust 与 GPUI 原生桌面后端构建，直接读取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等 Linux 原生接口，提供低开销的进程监控、硬件性能分析、服务/启动项/连接管理、桌面与任务栏组件以及完善的多语言与深浅外观定制能力。项目名称取自希腊神话中的百眼巨人阿尔戈斯（Argus Panoptes）。

## 📸 界面预览

| 进程监控（浅色 · 顶部导航） | 进程监控（深色 · 侧边导航） |
| :---: | :---: |
| ![进程监控浅色界面](docs/images/screenshots/processes-light.png) | ![进程监控深色侧边导航界面](docs/images/screenshots/processes-dark-side.png) |

| 性能与硬件监控（深色 · CPU 概览） | 托盘、桌面/任务栏组件与阈值（深色） |
| :---: | :---: |
| ![性能监控深色界面](docs/images/screenshots/performance-dark.png) | ![组件与阈值深色界面](docs/images/screenshots/components-dark.png) |

| 语言与外观设置（浅色 · 简体中文） | 语言与外观设置（深色 · 侧边导航 · English） |
| :---: | :---: |
| ![语言与外观浅色设置页](docs/images/screenshots/settings-appearance-light.png) | ![语言与外观深色英文设置页](docs/images/screenshots/settings-appearance-dark.png) |

## ✨ 特性

- **进程监控**：支持按应用分组、进程树与列表三种视图；支持进程概况带（自动 / 始终显示 / 隐藏）、按用户分组（自动检测多用户与已断开会话 / 始终分组 / 不分组）、进程页与连接页共用的自定义系统进程隐藏规则、指针悬停暂停排序开关、右键菜单与结束进程前确认、有界句柄/子进程资源泄漏提示、4 项 Linux 原生名称标识（Root 权限、已暂停/僵尸、容器/沙箱、系统服务/内核）、星标置顶、DRM fdinfo 进程 GPU 占用列及右侧详情面板。
- **系统历史与进程观察**：按时间查看 CPU、内存、磁盘、网络、显卡、电池及系统指标，支持搜索读数、双轴与多轨道、时间轴定位、固定读数、进程区间统计、列配置以及历史进程名称标识。历史在本机按用户保存，保留 24 小时。
- **性能与硬件详情**：
  - **CPU**：60 秒趋势曲线支持整体视图、多核逻辑处理器视图与内核时间切换；详情按插槽与物理核心分组，显示利用率、频率、`cpuidle` 空闲状态、温度传感器与按需只读 RAPL 封装/核心组功耗。
  - **内存与 DDR4 时序**：展示内存使用量曲线、内存组成条（使用中、Zswap、待写回、备用、空闲）、Slab（`SReclaimable` / `SUnreclaim`）与已提交内存；详情页支持按插槽筛选，区分出厂物理 SPD（JEDEC / XMP 2.0 速率、时钟、主时序、电压与 CRC 校验提示）与当前运行配置（SMBIOS 速率与 AMD UMC 实时时序）。
  - **磁盘与 SMART 健康**：实时显示整盘活动时间、读写速率与平均响应时间；后台通过 `UDisks2` 只读轮询 NVMe / ATA SMART 健康状态、剩余寿命、温度与属性（支持十进制 / 十六进制切换）。
  - **网络与多显卡**：按网卡逐一展示吞吐量实虚双线图、连接类型、链路速度、IPv4/IPv6 与物理地址一键复制；按显卡逐卡展示多引擎利用率（网格 / 焦点 / 列表布局与可调分割条）、专用/共享 GPU 内存、频率/电压/温度/风扇/功耗、Vulkan 规格与 PCIe 链路；支持 1 / 2 / 5 秒采样间隔与暂停刷新，并独立记忆各设备概览 / 详情标签。
- **服务、启动项与网络连接**：统一管理 `systemd` 系统级与用户级服务（启停/重启/启动类型/筛选/置顶与备注）、XDG 自启动目录/用户脚本/定时器/cron `@reboot` 启动项，以及 TCP/UDP 实时连接（按应用与列表视图、共享隐藏规则、断开连接与结束进程）。
- **组件、系统托盘与阈值告警**：内置系统托盘常驻、桌面监控浮窗、可自适应任务栏悬浮与面板明暗的任务栏监控条（含悬停硬件详情卡片），支持 16 项指标的偏高/严重阈值告警变色。
- **语言与外观定制**：支持跟随系统及 13 种界面语言运行期即时切换（简体中文、繁體中文、English、Español、Deutsch、日本語、한국어、Français、Русский、Türkçe、Português (Brasil)、עברית、Українська）；支持跟随系统（XDG Desktop Portal）/ 浅色 / 深色主题、顶部与侧边可折叠导航栏、80%–150% 整体界面缩放、11–20 px 按比例字号、自定义界面字体与等宽字体，以及设置页跨分区实时搜索。
- **启动与权限管理**：支持开机静默启动与默认打开页面配置；主界面始终以普通用户运行，支持按需安装沙盒化 `argus-privileged` 特权守护服务（未安装时透明回退 `pkexec`）、运行期内核传感器开关（含 `argus_memory` DKMS 模块探测与安装/卸载），以及无 root 适配 GNOME / KDE Plasma / XFCE / Cinnamon 的 `Ctrl+Shift+Esc` 快捷键替换。

## 💻 系统要求

- **操作系统**：Linux（`x86_64` 与 `arm64`，已在 Debian 13 与 Ubuntu 24.04 验证）
- **图形**：支持 Vulkan 的 X11 / Wayland 图形会话与驱动
- **源码构建依赖**：Rust 1.100.0 及以上、C 编译器、`pkg-config`，以及 `libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libxcb1-dev`、`libfreetype-dev`、`libwayland-dev`

## 🔧 安装与构建

### 安装发行包

可从 [GitHub Releases](https://github.com/davinyue/argus-linux/releases) 下载对应架构（`amd64` / `arm64`）的 `.deb` 软件包或便携 `.tar.gz` 压缩包；x86_64 构建也提供 RPM 软件包：

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
# Fedora 等 RPM 发行版（x86_64）
sudo dnf install ./argus-linux-<version>-1.x86_64.rpm
```

### 从源码构建与打包

在支持 Vulkan 的图形会话中，从仓库根目录运行：

```bash
cargo run --locked -p argus-linux
```

构建 Release 版本与本地打包（`.deb` 与便携 `.tar.gz`）：

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### 可选只读采集与特权服务

- **统一特权守护服务（推荐）**：可在**设置 → 权限**中按需授权安装 `argus-privileged.socket`，以最小权限沙盒方式统一承接 CPU RAPL 只读功耗采集与系统管理操作；未安装时按需通过 `pkexec` 授权，主界面始终以普通用户运行。
- **开发/无 systemd 环境兜底**：可在普通终端缓存 `sudo` 凭证后以环境变量启用只读采集（不要用 `sudo` 启动整个图形程序）：

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

详细采集口径、DKMS 内存模块（`crates/argus-linux/dkms`）、安全边界与打包参数见 [Linux 构建与打包说明](docs/development/build.md)。

## 🔑 快捷键

| 操作 | 按键 |
| --- | --- |
| 在当前页打开搜索（进程 / 服务 / 启动 / 连接 / 设置） | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 快速切换主要页面（进程 / 性能 / 服务 / 启动 / 连接 / 历史） | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| 结束当前可见选中进程（进程页） | <kbd>Delete</kbd> |
| 向输入框粘贴剪贴板首行 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 清空当前输入框内容 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 确认或提交当前输入 | <kbd>Enter</kbd> |
| 关闭菜单/弹窗，或清空搜索词并退出搜索 | <kbd>Esc</kbd> |
| 全局唤醒 Argus（需在设置 → 权限中开启） | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

## 🔒 权限与隐私

Argus Linux 版主界面始终以普通用户权限运行，默认以只读方式在本地处理全部进程、硬件与传感器数据，不写入硬件寄存器或内存 EEPROM；仅在用户明确触发系统管理或内核模块操作时，才通过受控特权服务或 `pkexec` 按需授权。本程序不含使用行为遥测、广告追踪或自动崩溃上报，详见[隐私政策](PRIVACY.md#简体中文)。

## 📚 文档

| 文档 | 内容概览 |
| --- | --- |
| [Linux 构建与打包说明](docs/development/build.md) | 构建依赖、各视图功能说明、RAPL/DKMS 权限边界、`.deb`/`.tar.gz` 打包与发布流程 |
| [隐私政策](PRIVACY.md#简体中文) | 本地数据处理与权限说明 |
| [第三方组件声明](THIRD-PARTY-NOTICES.txt) | 全部第三方依赖及其许可证声明 |

## 🙏 致谢

本仓库基于以下开源项目构建：

| 项目 | 用途 |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | 原生桌面渲染与 Linux 图形后端 |
| [serde_json](https://github.com/serde-rs/json) | 配置与多语言文案解析 |
| [Argus](https://github.com/Ray-lea/Argus) | 原项目架构、界面设计与多语言资源 |

## 📄 许可证

Argus 是自由软件，依据 [GNU Affero General Public License](LICENSE) 第 3 版或任何更高版本（`AGPL-3.0-or-later`）发布。

<div align="center">
<br>
<sub>Argus · Linux 任务管理器 · © 2026 Argus contributors</sub>
</div>
