# Linux 构建与打包

本页说明 `argus-linux` 的源码构建、界面与硬件采集行为、权限边界，以及 `.deb` / `.tar.gz` 打包和 CI 发布流程。

## Linux 实验版

在 Debian 13 上，使用 Rust 1.100 或更高版本。构建需要 C 编译器、`pkg-config` 和开发包 `libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`。在支持 Vulkan 的图形会话中，从仓库根目录运行：

```bash
cargo run --locked -p argus-linux
```

该入口使用仓库中的 GPUI 和 Linux 平台后端，仅支持只读监控。进程页默认按 CPU 占用降序排列，同名进程折叠显示，读数对应当前代表行。单击列标题切换排序。指针停在列表上时保持行顺序。窗口宽度达到 880 像素时，右侧默认显示本机配置。单击进程查看详情，再次单击取消选中。收起右侧面板可以查看更多列。

工具栏可切换应用分组、进程树和列表。进程树按同级进程排序。单击箭头可折叠或展开子进程。按 `Ctrl+F` 搜索进程名、PID、可读取的程序路径或所属服务。搜索结果包含已折叠的子进程。按 `Esc` 清空正在输入的搜索词并恢复视图。星形按钮可将选中进程优先排列，过滤按钮可隐藏没有驻留内存读数的进程。

性能页显示 CPU、内存、磁盘、网络和 GPU 最近 60 次采样的趋势。右上角菜单可设置 1、2 或 5 秒采样间隔。暂停刷新只冻结显示，后台仍在采样。CPU 占用以整机为 100%。温度和功耗取自可读取的硬件传感器，缺失时显示短横线。FD 显示系统分配的文件句柄数。磁盘速率统计带有设备链接的整盘，网络速率汇总非回环接口，经过虚拟网卡和物理网卡的同一流量可能重复计入。

进程表按可用宽度显示资源列。折叠分组不会改变进程总数，名称旁的数字表示组内进程数。磁盘读写列使用 Linux 的 `read_bytes` 和 `write_bytes`，I/O 列使用 `rchar` 和 `wchar` 的合计速率，包含缓存读写。I/O 和 FD 列仅汇总可读取的进程，GPU 和网络仅提供整机读数。磁盘卡片显示最忙磁盘的活动时间占比。

同一窗口内，CPU、内存和磁盘分别记住最近选择的**概览**或**详情**标签，所有磁盘共用一份选择。从设备列表或进程页的资源卡片进入时都会恢复选择，重新启动后默认显示概览。

### Linux CPU 视图

在**性能**页选择 CPU。右键单击概览图可切换整体视图和多核视图，也可切换内核时间曲线。将指针移到曲线上可查看历史读数。多核视图按逻辑处理器绘图，详情按插槽和物理核心分组，对同一核心的逻辑处理器取平均值。利用率来自 `/proc/stat`，空闲状态按 Linux 的 `cpuidle` 名称和驻留时间差显示。利用率与硬件 C0 驻留率口径不同。

默认以普通用户权限只读采集。若本机 RAPL 能量计数器（`/sys/class/powercap/intel-rapl:0/energy_uj`）受限仅允许 root 读取，可在**性能 → CPU** 页面单击**授权启用**，通过 `pkexec` 启用按需激活的只读 systemd Socket 服务（`argus-rapl.socket` / `argus-rapl.service`，驱动独立极简进程 `argus-rapl-helper`）。该服务默认不自动开启，仅在客户端连接 `/run/argus-rapl.sock` 时唤醒，空闲 30 秒自动退出，内部强制 900 ms 限频缓存（缓解功耗侧信道），并以清空全部 Linux Capabilities、只读文件系统及 seccomp 过滤的强沙盒运行。

安装 `.deb` 后也可在终端手动管理该服务：

```bash
sudo systemctl enable --now argus-rapl.socket
sudo systemctl disable --now argus-rapl.socket
```

在开发或无 systemd 环境下，仍兼容旧的终端显式兜底方式（界面仍以普通用户运行，不要使用 sudo 启动整个图形程序）：

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/debug/argus-linux
```

连续两次有效采样后显示平均功耗；实线表示封装，虚线表示核心组。授权不可用时保留其他监控功能。

### Linux Intel NPU 视图

在性能页检测到 Linux Accel 子系统中的 Intel `intel_vpu` 设备时，每块 NPU 显示独立的性能视图。无支持的设备时隐藏该项。当前仅支持 Intel NPU 整机遥测，不提供 AMD 或进程级读数。

利用率基于 `npu_busy_time_us` 的增量与实际采样时间差计算，至少间隔一秒读取，避免影响驱动提交任务。首次采样、计数器重置或读取失败显示短横线，空闲显示 0%。当前和最高频率优先读取新版 `freq/` 接口，兼容旧版 MHz 属性；空闲频率 0 MHz 为有效值。已分配内存来自 `npu_memory_utilization`（字节），表示为 NPU 分配的驻留缓冲区，不等同于当前有推理任务。驱动、PCI 信息、电源状态及调度模式按可读值展示。

NPU 仅在主窗口未最小化、未暂停且处于性能页时按需读取，保留最近 60 次采样，不写入长期历史或任务栏组件。离开性能页或隐藏窗口会清除采样状态。所有接口均为普通用户只读，缺失或无权读取时不提权。

### Linux 内存视图

在**性能**页选择**内存**。概览曲线显示最近 60 个采样点的使用量，移动指针可查看历史读数。安装容量和插槽来自 udev 提供的固件数据，曲线上限取自 `/proc/meminfo` 的 `MemTotal`。两者的差额包含内核及固件保留等因素。详情页按通道和插槽列出固件提供的规格。

使用量按 `MemTotal - MemAvailable` 计算。组成条把使用量中的 `Zswap` 和待写回页（`Dirty + Writeback`）单独列出，备用部分按可用量减空闲量估算。各段为近似分类，不能将已缓存量再加到总量中。下方的 `SReclaimable` 和 `SUnreclaim` 分别表示可回收和不可回收的 Slab 内存。

已提交一栏显示 `Committed_AS` 和 `CommitLimit`。允许内存过量承诺时，前者可能大于后者，不代表物理内存已经耗尽。

### Linux 磁盘视图

在**性能**页选择一块磁盘。上图显示活动时间，下图用实线表示读取速率、虚线表示写入速率。平均响应时间按采样间隔内的读写耗时增量除以完成的读写请求数计算。无请求时显示零，首次采样或计数器重置时显示短横线。

**详情**页显示设备信息、分区、文件系统、挂载点和可读取的健康信息。序列号默认隐藏。NVMe 温度与阈值取自设备的 hwmon 节点。若 SATA 设备报告多个温度属性，详情按 SMART 属性编号列出，不据此推断单一盘温。支持 SMART 或 TRIM 不代表健康状况良好。

程序在后台使用 `busctl` 读取 UDisks2 缓存的 SMART 属性，每 60 秒查询一次，不触发交互授权、自检或写入。单击**详情**旁的刷新按钮可立即重读缓存。读取时间表示应用完成查询的时间，设备自身的采样时间可能更早。服务不可用时仍可查看内核提供的磁盘指标。设备更换后会按内核的 `diskseq` 更新历史数据。

**健康状况**根据设备告警、温度阈值、介质错误、备用空间和已用寿命等可读指标综合显示。多个 ATA 温度属性会提示注意。没有设备健康结论时不显示为良好。

在 **SMART 属性**右上角选择**十进制**或**十六进制**，可切换原始值的显示进制，换算后的数值保留单位。NVMe 读取和写入数据单位按每单位 512,000 字节换算，无法准确还原或未提供的值显示短横线。ATA 的整数来自 UDisks2 解码结果，不能等同于厂商原始寄存器字节。

Linux 版按用户指定的型号规则，将 GALAX TA1D0240A 的 ATA 属性 231 解释为剩余寿命百分比，属性 194 仍用于温度。此规则不区分固件版本，尚未得到厂商确认。无法还原为 0 到 100 的整数时显示短横线。

内存详情按插槽区分型号标称参数和 BIOS 配置。支持从部分 CM4X 型号推断标称速率和 CL。DDR 时钟频率按实际步进速率的一半换算（如 `2133 MT/s` 对应 `1066.7 MHz`）。固件报告速率来自 SMBIOS 的 Speed 字段，混插时可能与已配置速率相同，不能据此确定 XMP 规格。

启动时，程序从已绑定的 `ee1004` 设备或专用模块快照读取 DDR4 SPD，按型号匹配插槽，并显示 JEDEC 和 XMP 2.0 配置中的主时序与有效电压（XMP 2.0 标称电压，及 Byte 11 有效时的 JEDEC 1.20 V）。相同型号的配置不一致时不自动关联。JEDEC 行的 CRC 不符徽章表示基础区校验不符，悬停或单击可查看计算值与存储值，显示值仅供参考。XMP 扩展区不在该校验范围内。

每个已安装插槽在 SPD 出厂档位下方独立高亮显示当前运行配置；全部已启用 UMC 通道时序一致时附带共享主时序，否则仅显示已配置速率。存在空插槽时，卡片顶栏提供**已安装**与**全部**切换，默认隐藏空插槽。

Linux 可执行文件内置了 `crates/argus-linux/dkms` 的模块源码。在 Debian 或 Ubuntu 的 AMD Family 19h Model 21h 平台上，Argus 启动时会检测内存采集模块。已有模块时直接读取。缺少模块时，单击**授权安装**并完成系统认证。可以关闭提示，继续使用普通监控功能。

安装流程通过 `pkexec` 单独运行安装任务，需要桌面认证代理、可用的 APT 软件源和当前内核对应的头文件。安装程序自动补齐编译依赖，通过 DKMS 构建并加载模块，验证快照可读后写入 `/etc/modules-load.d/argus-memory.conf`。成功后当前窗口自动刷新。已有同名文件内容不一致时停止，不覆盖用户配置。若系统要求签名密钥受信任，需按本机策略完成密钥注册，程序不会关闭 Secure Boot。

模块加载时通过内核的 `amd_smn_read` 读取两个通道的固定时序寄存器。在已核对 ACPI 方法的 B550I AORUS PRO AX、F22c 固件上，还会在固件互斥锁保护下选择 SPD 页、读取指定字段并恢复页零。模块不写入 EEPROM 内容。普通用户可读取 `/sys/kernel/argus_memory/umc` 和 `/sys/kernel/argus_memory/spd`，不能通过这些文件发起硬件操作。快照不随运行时调频刷新。

缺少有效的时序快照时，程序尝试通过已有的 `ryzen_smu` 驱动和 Python 3 读取通道时序。没有对应接口时显示未取得。

若接口已存在但普通用户无法读取，可在有 sudo 权限的终端从仓库根目录运行：

```bash
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/debug/argus-linux
```

此选项允许通过非交互式 sudo 读取 SPD 和提交固定的四字节 SMN 读请求，不发送写寄存器命令，不安装驱动，也不修改设备权限。

## 打包与 CI 发布

在构建产物就绪后，可使用仓库自带脚本生成 Debian 软件包（`.deb`）和便携压缩包（`.tar.gz`）：

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

`packaging/linux/build-deb.mjs` 支持本机原生架构 `amd64`（`x86_64`）与 `arm64`（`aarch64`），默认输出至 `target/debian/`。构建与打包完整环境需安装 `Node.js`、`dpkg-dev`（`dpkg-deb`、`dpkg-shlibdeps`）、`desktop-file-utils`（`desktop-file-validate`）、`tar`，以及开发包 `libxcb1-dev`、`libfreetype-dev`、`libwayland-dev`、`libfontconfig1-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`。

常用参数：

| 参数 | 说明 |
| --- | --- |
| `--bin <路径>` | 指定可执行文件路径，默认为 `target/release/argus-linux` |
| `--rapl-helper <路径>` | 指定只读 RAPL 采集辅助程序路径，默认为 `--bin` 同目录下的 `argus-rapl-helper` |
| `--arch amd64\|arm64` | 指定目标 Debian 架构，默认自动检测当前主机架构 |
| `--out-dir <目录>` | 指定输出目录，默认为 `target/debian` |
| `--version <版本号>` | 覆盖包版本号；默认从 `crates/argus-linux/Cargo.toml` 读取 `version` |
| `--tarball` | 额外生成便携包 `argus-linux-<version>-linux-<arch>.tar.gz` |
| `--checksums` | 为生成产物写出 `SHA256SUMS.txt` |

### Linux x86_64 RPM

RPM 暂仅在 x86_64 构建任务中生成，便于 Fedora 等 RPM 系发行版用户安装，arm64 的 DEB 与便携包流程不变。构建机需另外安装 `rpm`（包括 `rpmbuild`）。从已构建的 amd64 DEB 提取二进制、资源、帮助程序和服务单元作为 RPM 的共享文件布局，不执行 Debian 安装脚本；RPM 自行生成 ELF 运行时依赖和生命周期脚本，不自动启用特权服务。

```bash
node packaging/linux/build-rpm.mjs --deb target/debian/argus-linux_*_amd64.deb --checksums
rpm -qip target/debian/argus-linux-*.x86_64.rpm
rpm -qpR target/debian/argus-linux-*.x86_64.rpm
```

正式 RPM 可使用 `sudo dnf install ./argus-linux-<version>-1.x86_64.rpm` 安装，普通用户运行 `argus-linux`。RPM 首次验证目标为 Fedora x86_64；其他发行版与 arm64 的 RPM 兼容性未验证。应用内一键更新当前仅支持 `.deb`，RPM 安装用户请下载新版本后通过 `sudo dnf upgrade ./argus-linux-<version>-1.x86_64.rpm` 升级。

Intel NPU 真机测试可构建独立的预览 RPM（不会覆盖正式包，也不携带特权服务）：

```bash
node packaging/linux/build-rpm.mjs --deb target/debian/argus-linux_*_amd64.deb \
  --preview "$(git rev-parse HEAD)" --checksums
sudo dnf install ./argus-linux-npu-preview-*.x86_64.rpm
# 先完全退出已运行的 Argus（包括托盘），再以普通用户启动测试版。
argus-linux-npu-preview
sudo dnf remove argus-linux-npu-preview
```

预览版使用独立配置、缓存及状态目录；仍共用现有单实例保护，故不得同时运行正式版。请勿在预览版中进行特权管理、安装服务或程序更新。预览 RPM 仅用于给测试者验证功能，不是正式发布。


打包脚本会安装 `/usr/bin/argus-linux`（并创建 `/usr/bin/argus` 软链接）、`/usr/libexec/argus-rapl-helper`、`/usr/lib/systemd/system/argus-rapl.{socket,service}`、`resources/icons/` 中的多分辨率图标、`dev.argus.taskmanager.desktop` 桌面入口文件及 `AGPL-3.0-or-later` 版权声明。

`.github/workflows/linux-build.yml` 负责自动化构建与发布：

- 在原生 `ubuntu-24.04`（`x86_64` / `amd64`）与 `ubuntu-24.04-arm`（`arm64`）运行器上执行 `cargo fmt -p argus-linux -- --check`、`cargo test --locked -p argus-linux`、`cargo build --release --locked -p argus-linux` 与 `node packaging/linux/build-deb.mjs --tarball --checksums`。
- 可通过推送 `linux-v*` 标签、`workflow_dispatch` 手动触发或 `workflow_call` 复用触发。
- 当由 `linux-v*` 标签触发或启用 `publish_release` 时，工作流会合并多架构校验文件 `SHA256SUMS.txt` 并创建或更新对应的 GitHub Release（默认标签为 `linux-v<Cargo.toml version>`）。

### 历史与进程观察

在**历史**页选择系统读数，单击读数可更换主轴，使用加号添加右轴或轨道。读数菜单支持分类和搜索。时间范围可选 5 分钟、15 分钟、1 小时、6 小时或 24 小时。拖动缩略时间轴定位历史窗口，单击曲线固定读数，右键或按 Esc 返回最新位置。

拖动图表与进程表之间的分隔条可调整两者高度，双击恢复默认比例。下方进程表支持搜索、排序、列选择和区间平均值。选中进程后单击**观察进程**，或双击进程行查看其曲线。进程以 PID 和启动标识区分。GPU 进程读数依赖驱动提供的 DRM fdinfo，无法归属的共享客户端不会计入。

程序将历史保存至当前用户的 `$XDG_STATE_HOME/argus-linux/history`，未设置时使用 `~/.local/state/argus-linux/history`。通常每 5 秒写入一次，运行期间最近 10 分钟保留每次采样。较早系统读数按 30 秒、进程快照按分钟保留，历史约 24 小时。暂停刷新会暂停记录。历史数据包含进程名称等本机信息，可在退出程序后手动删除该目录。

### 托盘与桌面监控

在**组件**页可以控制托盘图标、关闭主窗口后的后台运行和重新打开时的页面。关闭托盘后，可再次启动 Argus 打开主窗口。系统需要提供 StatusNotifierItem 托盘宿主才能显示图标。

桌面监控支持按设备选择和拖动排列读数，提供面板、横条及列表、曲线、仪表样式。可设置置顶、位置锁定、鼠标穿透和不透明度。双击监控窗口打开主窗口，右键可进入设置或关闭监控。设置保存在 `$XDG_CONFIG_HOME/argus-linux/components.json`，未设置时使用 `~/.config/argus-linux/components.json`。

X11 使用窗口管理器提示和 Shape 扩展。Wayland 优先使用 Layer Shell，合成器不支持该协议时会回退到普通窗口，置顶和位置由窗口管理器决定。桌面监控开启时后台按 1 秒间隔采样。

任务栏监控可独立选择读数、顺序和自定义标签，支持标签、双排曲线、曲线、胶囊和大数字样式、完整文字与简称字母标签、收发/读写双行速率布局、面板色调（自动/浅色/深色）与标签/数值独立配色，以及标准、紧凑、平稳和自定义数值格式。左键单击监控条打开主窗口，鼠标悬停各硬件分组展示实时详情卡片并支持跳转性能页或历史页；右键打开组件设置。

Linux 任务栏没有通用的嵌入接口：X11 通过 override-redirect 窗口按识别到的面板居中定位并在全屏窗口覆盖时自动隐藏，Wayland 使用原生边缘锚定的 Layer Shell 表面显示（不支持 Layer Shell 的合成器会提示创建失败）。托盘避让会根据活跃的 StatusNotifierItem 图标与 KDE 面板布局动态调整，用户也可通过带符号的偏移滑块微调位置，或在 X11 下直接拖动任务栏监控条调整。
