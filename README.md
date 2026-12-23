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

[![平台](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#-系统要求)
[![许可证](https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF%E8%AF%81-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](LICENSE)

[特性](#-特性) · [系统要求](#-系统要求) · [从源码构建](#-从源码构建) · [快捷键](#-快捷键) · [权限与隐私](#-权限与隐私) · [文档](#-文档)

</div>

Argus Linux 版采用 Rust 与 GPUI 原生桌面后端构建，直接读取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等 Linux 原生接口，提供低开销、只读的进程监控与硬件性能视图。项目名称取自希腊神话中的百眼巨人阿尔戈斯（Argus Panoptes）。

## ✨ 特性

- **进程监控**：支持按应用分组、进程树与列表三种视图；支持列排序、指针悬停锁定行序、`Ctrl+F` 搜索（进程名、PID、可执行路径与所属服务）、星标置顶、按内存驻留过滤及右侧详情面板。GPU 列显示驱动通过 DRM fdinfo 提供的进程使用率，支持排序；无法读取或归属时显示“—”。
- **系统历史与进程观察**：按时间查看 CPU、内存、磁盘、网络、显卡、电池及系统指标，支持搜索读数、双轴与多轨道、时间轴定位、固定读数、进程区间统计和列配置。历史在本机按用户保存，保留 24 小时。
- **CPU 性能与详情**：60 秒趋势曲线支持整体视图、多核逻辑处理器视图与内核时间切换；详情按插槽与物理核心分组，显示利用率、频率、`cpuidle` 空闲状态、温度传感器与可选 Intel RAPL 封装/核心组功耗。
- **内存监控与 DDR4 时序**：展示内存使用量曲线、内存组成条（使用中、Zswap、待写回、备用、空闲）、Slab（`SReclaimable` / `SUnreclaim`）与已提交内存；详情页支持按插槽筛选（已安装 / 全部），区分出厂物理 SPD（JEDEC / XMP 2.0 速率、时钟、主时序、电压与基础区 CRC 校验提示）与当前运行配置（SMBIOS 速率与 AMD UMC 通道实时时序）。
- **磁盘速率与 SMART 健康**：实时显示整盘活动时间、读写速率与平均响应时间；后台通过 `UDisks2` 只读轮询 NVMe / ATA SMART 健康状态、剩余寿命、温度与属性（支持十进制 / 十六进制切换与手动刷新）。
- **网络详情与显卡概览 / 详情**：按网卡逐一展示吞吐量实虚双线图（支持悬停双单位读数）、收发字节率与比特率、连接类型、链路速度、IPv4/IPv6 地址（超 3 项折叠）与物理地址一键复制；按显卡逐卡展示多引擎利用率（支持智能显示、单图引擎切换与网格 / 焦点 / 列表布局及可调高度分割条）、专用与共享 GPU 内存双曲线、频率/电压/温度/风扇/功耗与驱动/Vulkan 规格，详情页按驱动实际读数呈现显卡传感器与限频策略、温度与风扇、实时功耗曲线及 PCIe 链路（无可用传感器时显示空态提示）；支持 1 / 2 / 5 秒采样间隔与暂停刷新，并在同一窗口内分别记忆 CPU、内存、磁盘与显卡的概览 / 详情标签。

## 💻 系统要求

- **操作系统**：Linux（x86_64，已在 Debian 13 验证）
- **图形**：支持 Vulkan 的图形会话与驱动
- **构建环境**：Rust 1.100.0 及以上、C 编译器、`pkg-config`，以及 `libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`

## 🔧 从源码构建

在支持 Vulkan 的图形会话中，从仓库根目录运行：

```bash
cargo run --locked -p argus-linux
```

### 可选只读采集选项

- **Intel RAPL 功耗**：当本机 `intel-rapl` 能量计数器仅 root 可读时，可在普通终端提前缓存 sudo 凭证后以普通用户启动界面（不要用 `sudo` 启动整个图形程序）：

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/debug/argus-linux
```

- **DDR4 SPD 与 AMD UMC 实时时序**：启动时优先读取已绑定的 `ee1004` 设备或专用只读模块快照；在 Debian / Ubuntu 的 AMD Family 19h Model 21h 平台上内置只读 DKMS 模块源码（`crates/argus-linux/dkms`），可在界面中按需授权安装，或在接口已存在时以普通用户启动：

```bash
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/debug/argus-linux
```

详细采集口径、权限边界与模块回滚方式见 [Linux 实验版](docs/development/build.md#linux-实验版)。

## 🔑 快捷键

| 操作 | 按键 |
| --- | --- |
| 打开进程搜索 | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 向搜索框粘贴剪贴板首行 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 清空当前搜索词 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 完成搜索输入 | <kbd>Enter</kbd> |
| 关闭菜单，或清空搜索词并退出搜索 | <kbd>Esc</kbd> |

## 🔒 权限与隐私

Argus Linux 版默认以普通用户权限运行，所有进程、硬件与传感器数据均在本地只读处理，不写入硬件寄存器或内存 EEPROM。本程序不含使用行为遥测、广告追踪或自动崩溃上报，详见[隐私政策](PRIVACY.md#简体中文)。

## 📚 文档

| 文档 | 内容概览 |
| --- | --- |
| [Linux 实验版](docs/development/build.md#linux-实验版) | 构建依赖、进程/性能/CPU/内存/磁盘功能说明、DKMS 模块与权限边界 |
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
