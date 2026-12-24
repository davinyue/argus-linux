# 实现 CPU RAPL 功耗 systemd socket 按需只读采集服务（含任务栏网络速率布局修复）

## 背景

1. Linux 5.10+ 为缓解 PLATYPUS 功耗侧信道攻击（CVE-2020-8694），将 `/sys/class/powercap/intel-rapl:*/energy_uj` 默认权限限制为 `0400 root:root`。此前 `argus-linux` 仅支持终端显式开启 `ARGUS_RAPL_SUDO=1` 并反复 `sudo -n /usr/bin/cat`，不适合 `.deb` 打包后的桌面用户（无缓存 sudo 凭据、高频 fork 与审计日志刷屏）。
2. 在任务栏监控中，网络收发速率在胶囊、大数字、曲线和标签模式下存在宽度高估导致的明显空白，且在曲线/胶囊单排模式下连成一体导致无法分别观察下载/上传趋势。

## 目标

1. 为 `.deb` 安装与便携/开发运行提供标准的 **systemd Socket 按需激活** 极简只读 CPU RAPL 采集服务（`argus-rapl.socket` + `argus-rapl.service` + `/usr/libexec/argus-rapl-helper`），空闲自动退出、默认零特权运行。
2. 通过硬编码白名单、`O_NOFOLLOW`、`900ms` 限频缓存、`SO_PEERCRED` UID 过滤和 systemd 强沙盒，在保证 1Hz 功耗读数准确的同时严格限制侧信道与提权暴露面。
3. 在 **性能 → CPU 页面** 提供一键 `pkexec` 授权启用入口，启用后立即展示 CPU 封装/核心功耗且开机持续生效。
4. 修复任务栏监控各样式下的网络/磁盘速率宽度与排布：精细化字符宽度估算（兼顾比例与等宽字体）、紧缩双行样式留白，并在曲线/胶囊单排模式下将双向速率拆分为两个相邻的独立格。

## 范围

- 新增 `crates/argus-linux/src/rapl_proto.rs`：纯 `std` 共享协议、路径常量、格式化/解析、`peer_uid_allowed`（排除系统账号、`nobody` 与 systemd `DynamicUser` 区间）及 systemd 单元渲染。
- 新增 `crates/argus-linux/src/bin/argus-rapl-helper.rs`：独立极简 RAPL 采集守护二进制（仅依赖 `std` + `libc`，Release 仅 304 KB），支持 systemd `LISTEN_FDS` 激活、限频缓存、`O_NOFOLLOW` 安全读取、对端 UID 校验（仅授权连接刷新空闲计时）、瞬态 `accept` 容错与 `30s` 空闲退出。
- 新增 `crates/argus-linux/src/rapl.rs`：Unix socket 客户端读取、冷启动重试、硬件/服务状态探测、`.deb` 环境直调 `systemctl enable --now`（并可安全清理旧本地 Argus 覆盖）与开发/便携环境 `--install-rapl-support` 的 `O_NOFOLLOW` + 大小上限 + 标记校验安装。
- 修改 `crates/argus-linux/Cargo.toml`（补充 `default-run = "argus-linux"` 与两个 `[[bin]]`，保留显式 `version = "0.0.2"`）、`main.rs`、`cpu.rs`、`desktop.rs`、`desktop/performance.rs`、`desktop/surface.rs`、`locales/zh-CN/performance.json`。
- 修改 `crates/argus-linux/src/desktop/components_page/taskbar.rs`：实现 `expand_display_items`（单排横条模式将双向速率拆分为独立 RX/TX 或 R/W 格，共享 `HoverTarget` 与并集悬停锚点，`visible_bar` 不拦腰截断拆分对）、精细化 `estimated_char_width`（含等宽字体下界与 Medium 字重系数）、修复完整胶囊圆点对齐与双行速率留白。
- 新增 `packaging/linux/systemd/argus-rapl.socket` 与 `packaging/linux/systemd/argus-rapl.service`，并更新 `packaging/linux/build-deb.mjs`、`.github/workflows/linux-build.yml` 与 `docs/development/build.md`。

## 非目标

- 不给 `/usr/bin/argus-linux` 主二进制赋予 `setuid` 或任何 Linux capability。
- 不修改 `vendor/gpui`、`vendor/gpui-platform-linux`，不新增外部 Cargo 依赖。
- `.deb` 安装后不静默开启特权 socket，默认需用户显式点击授权启用（升级时若已启用则平滑重启）。

## 关键设计

- **独立极简二进制**：`argus-rapl-helper` 仅链接 `libc.so.6` 与 `libgcc_s.so.1`，体积 304 KB，不加载任何图形或 D-Bus 动态库。
- **纯写即关单行协议**：`v1 <monotonic_ms> <pkg_uj> <pkg_max_or_-> <core_uj_or_-> <core_max_or_->\n`；服务端不读客户端输入、`900ms` 限频缓存；客户端命中同一时间戳时沿用上帧功耗避免误算 `0 W`。
- **最小权限 systemd 沙盒**：`User=root` + 空 `CapabilityBoundingSet=` + `ProtectSystem=strict` + `ProtectHome=yes` + `PrivateDevices=yes` + `PrivateNetwork=yes` + `InaccessiblePaths`（屏蔽 shadow/sudoers/ssl private/ssh/var）+ seccomp 系统调用过滤。
- **任务栏速率统一布局**：双排/大数字/竖向面板保持紧凑双行堆叠并消除大留白；曲线/胶囊/矮面板单行回退拆分为独立紧邻的收发双格（各自独立趋势曲线或紧凑徽章）。

## 验收标准

1. `argus-rapl-helper` Release 仅依赖 `libc.so.6` 与 `libgcc_s.so.1`（304 KB），内含二进制标记并全部通过单测。
2. `systemd-analyze verify` 对 `argus-rapl.socket` 与 `argus-rapl.service` 无语法/沙盒错误，且仓库单元文件与代码内置模板一致。
3. 独立代码审查检出的全部 9 项安全/兼容性/布局问题全部修复。
4. `cargo fmt --check`、`cargo test --locked -p argus-linux`（199 passed）、`cargo build --release --locked -p argus-linux` 与 `node packaging/linux/build-deb.mjs --tarball --checksums` 全部通过。

## 任务清单

### 分析

- [x] 明确需求目标、安全边界与现有 CPU 采集 / 内存授权 / 打包架构
- [x] 确认本机 powercap 拓扑、Debian systemd 目录约定与验证工具

### 实施

- [x] 实现共享协议 `rapl_proto.rs`、独立 helper `argus-rapl-helper.rs` 与 systemd 单元文件
- [x] 实现客户端与安装器 `rapl.rs`，接入 `main.rs`、`cpu.rs` 与 CPU 性能页授权横幅
- [x] 修复任务栏胶囊、曲线、大数字与标签模式下的网络/磁盘速率留白与拆格布局
- [x] 更新 `packaging/linux/build-deb.mjs`、CI 工作流与 `docs/development/build.md`

### 验证

- [x] 独立代码审查并修复全部 9 项安全、兼容性与布局问题
- [x] 运行 `cargo fmt --check`、`cargo test --locked`（199 passed）、`cargo build --release --locked`、`ldd`、`systemd-analyze verify` 与 `build-deb.mjs` 打包验证

### 收尾

- [x] 更新当前进度并归档需求记录

## 当前进度

全部实现、审查修复、单元测试、Release 构建、安全校验与 `.deb`/`.tar.gz` 打包验证均已完成。

## 风险与阻塞

- 无阻塞；用户可重启 `./target/release/argus-linux` 或安装 `target/debian/argus-linux_0.0.2_amd64.deb` 后在 **性能 → CPU** 页面点击“授权启用”体验按需激活的 CPU RAPL 功耗读取，并在任务栏监控确认全部 5 种样式下的网络监控效果。
