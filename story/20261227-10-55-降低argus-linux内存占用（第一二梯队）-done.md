# 降低 argus-linux 内存占用（第一、二梯队综合优化）

## 背景

在完成早期历史冷热分离与图标缓存优化后，实测 `argus-linux` Release 版在 X11 软渲染环境下的常驻内存仍约 **240.1 MiB RSS（167.9 MiB PSS，182 线程）**，显著高于 Windows 原版（~90 MB 专用工作集）。经 `/proc/<pid>/smaps` 与源码审计，主要占用来自：
1. `wgpu` 同时初始化 `VULKAN | GL` 导致双套 `llvmpipe`（64 线程）与冗余 EGL/Gallium 库映射。
2. GPUI `LinuxDispatcher` 按宿主机核数无上限创建 32 个 `Worker` 线程，`image` 依赖拉起 32 个 `rayon` 线程，共 182 线程带来大量栈/TLS/堆碎片开销。
3. `CosmicTextSystem` 启动即 `load_system_fonts()` 全盘扫描并触发 86 个字体文件 mmap（23.8 MiB RSS）。
4. 每窗口独立创建 1024×1024 `WgpuAtlas` 与 2 MiB `instance_buffer`。
5. 应用层启动盲目预采 `ServiceCollector`、切页/隐藏未释放页面与采集器快照及字体缓存、10 份 `i18n::cloned()` JSON DOM 副本、全量 2,000 条图标路径表、以及历史每帧无上限记录全部进程。

同时，后期需在设置页支持“数据与历史”的可配置采集（记录开关、分项记录内容勾选、每帧记录进程数上限、保留上限、较早记录合并精度），优化必须完整保留该扩展能力。

## 目标

实施第一梯队（应用层）与第二梯队（vendored GPUI / `gpui_renderer_wgpu` / 线程 / 字体 / 渲染缓冲，并对替代分配器进行实测验证择优决定）综合优化，在保持所有功能、13 语言、安全边界与未来“数据与历史”可配置采集架构完整的前提下，大幅降低 `argus-linux` 线程数与常驻内存（RSS / PSS）。

## 范围

### 第一梯队（`crates/argus-linux`）
- `crates/argus-linux/src/memory_tuning.rs`：收紧 glibc 分配器参数（`M_ARENA_MAX=2`、`M_MMAP_THRESHOLD=128 KiB`、`M_TRIM_THRESHOLD=128 KiB`、`M_TOP_PAD=64 KiB`），并在启动早期（未建线程前）设置默认 `LP_NUM_THREADS=2`、`RAYON_NUM_THREADS=2`、`GPUI_WORKER_THREADS=4`（仅在用户未显式设置时生效）。
- `crates/argus-linux/src/history.rs`：新增 `HistoryRecordConfig`（完整覆盖后续“数据与历史”的 `enabled` 开关、全部指标分项开关、每帧记录进程数上限默认 `Some(20)` 的多维度 Top-N 选择、热窗口时长默认 5 分钟、`Arc<AtomicU64>` 动态保留上限等），保持全量磁盘 JSONL 持久化与所有指标字段完整可扩展。
- `crates/argus-linux/src/icons.rs`：改为紧凑按需解析 + 有界 256 条路径缓存，带路径穿越/绝对路径安全校验、大小写不敏感回退与多 `.desktop` 候选容错，避免常驻 ~2,000 条未使用 `PathBuf`。
- `crates/argus-linux/src/services.rs`、`crates/argus-linux/src/startup.rs`：新增 `clear_caches()` 释放采集器内部缓存。
- `crates/argus-linux/src/desktop.rs` 及各页面模块：取消启动时无条件预采 `ServiceCollector`；切页与隐藏至托盘时释放非活跃页面快照（同步递增 `refresh_seq` 防竞态）、采集器缓存、图标缓存与 `cached_fonts` 并触发 `malloc_trim`；为异步管理操作完成回调补齐页面/窗口可见性守卫；将 10 处 `i18n::cloned()` 改为零拷贝 `&'static serde_json::Value`。

### 第二梯队（`vendor/*`、`Cargo.toml`、`Cargo.lock`）
- `vendor/gpui-platform-linux/src/linux/dispatcher.rs`：将默认背景 `Worker` 线程数上限收敛至 4（支持 `GPUI_WORKER_THREADS` 覆盖），同步记录至 `vendor/gpui-platform-linux/ARGUS-PATCHES.md`。
- `vendor/gpui/Cargo.toml`：移除 `image` 的无用 `rayon` 特性，消除 32 核 `rayon` 线程池。
- `vendor/gpui-renderer-wgpu`（从 `gpui_renderer_wgpu 0.3.0` 引入 vendor 并通过 `[patch.crates-io]` 接管，配套 `ARGUS-PATCHES.md`）：
  - `wgpu_context.rs` / `wgpu_renderer.rs`：改为硬件 Vulkan 优先；仅当 `/dev/dri/renderD*` 可读写且无硬件 Vulkan 适配器（老旧纯 OpenGL 显卡）时探测硬件 GL；若主机无可用硬加速或处于远程虚拟显示面则复用 Vulkan 实例走 Lavapipe 并跳过冗余 EGL/Gallium 加载，最后按需降级软件 GL（尊重 `WGPU_BACKEND`）。
  - `wgpu_renderer.rs` / `wgpu_atlas.rs`：保留每窗口独立 `WgpuAtlas` 契约（避免跨窗口图集失效与关窗至托盘后字形滞留），并将初始图集尺寸从 1024×1024 降至 512×512（独立纹理阈值 256，按需扩展）、初始 `instance_buffer` 从 2 MiB 降至 256 KiB（按需翻倍）。
  - `cosmic_text_system.rs`：基于 `fc-match` / `fc-list`（含 `--` 参数终止符、`'-'` 转义、完整 BCP-47 区域语言子标签如 `zh-cn`/`zh-tw`）实现按需系统字体加载（启动仅加载默认 sans/bold/mono/bold/多语言回退字体文件，设置页字体列表通过 `fc-list` 获取而不 mmap 字体文件，自定义字体字重与缺字按精确 `char` 集合按需加载；无 fontconfig 时自动回退 `FontSystem::new()`）。
- **分配器实测结论**：在同口径 Release 进程上实测对比调优 glibc 与 `libjemalloc`（`narenas:2,dirty_decay_ms:1000`）：调优 glibc 为 **151.2 MiB RSS / 90.5 MiB PSS**，`libjemalloc` 为 **202.7 MiB RSS / 132.7 MiB PSS（反而高出 +35 MiB 以上）**；由于当前 Rust 堆本身已压缩至约 10 MiB，且 Mesa/LLVM/freetype 仍使用系统 glibc，引入第二套 Rust 分配器（如 `mimalloc`/`jemalloc`）会产生负收益与额外依赖，故基于实测数据保留调优 glibc 方案。

## 实测效果对比（同机同 X11 `:10.0` 无环境变量覆盖，Release）

| 指标 | 优化前基线 | 最终优化实测 | 降幅 |
|---|---:|---:|---:|
| **VmRSS** | 240.1 MiB | **151.2 MiB** | **−88.9 MiB（−37.0%）** |
| **PSS（实际分摊）** | 167.9 MiB | **90.5 MiB** | **−77.4 MiB（−46.1%）** |
| **RssAnon（私有匿名内存）** | 99.2 MiB | **43.1 MiB** | **−56.1 MiB（−56.6%）** |
| **`[heap]` + 匿名映射** | 58.1 + 31.6 MiB | **26.6 + 8.9 MiB** | **−54.2 MiB（−60.4%）** |
| **字体 mmap** | 23.8 MiB（86 个文件） | **8.3 MiB（6 个文件，PSS 1.3 MiB）** | **−15.5 MiB（−65.1%）** |
| **Mesa / Vulkan / LLVM** | 74.3 MiB | **63.7 MiB** | **−10.6 MiB** |
| **Vulkan `memfd`** | 22.6 MiB | **16.1 MiB** | **−6.5 MiB（−28.8%）** |
| **线程数** | 182 线程 | **27 线程** | **−155 线程（−85.2%）** |

## 验收标准

- [x] `cargo fmt -p argus-linux -- --check`、`cargo test --locked`（356 项全绿）、`cargo build --release --locked` 全部通过且 0 警告。
- [x] `HistoryRecordConfig` 单元测试覆盖全部采集分项开关与 Top-N 进程选择，不破坏现有历史读写与查询行为。
- [x] 在相同运行环境下实测对比优化前后 Release 进程 RSS、PSS 与线程数，记录量化结果与分配器实测对照结论。
- [x] 独立代码审查发现的 8 项问题（含共享图集契约、图标路径穿越、硬件 OpenGL 优先级、fontconfig 转义/字重/精确字符回退、切页刷新竞态）均已全部修复并复测通过。

## 任务清单

### 分析

- [x] 现场 `/proc/<pid>/smaps` 拆解与源码内存审计
- [x] 结合后期“数据与历史”可配置采集需求确定一、二梯队方案

### 实施

- [x] 第二梯队：vendored `gpui-renderer-wgpu`（Vulkan 优先、小图集/缓冲、按需字体）与 GPUI 线程/rayon 裁剪
- [x] 第一梯队（底层）：`memory_tuning`、`history` 可配置采集模型、紧凑安全按需 `icons` 与 collector 缓存清理
- [x] 第一梯队（UI 层）：零拷贝 `&'static` i18n、取消启动预采服务、切页/隐藏释放非活跃快照与字体缓存
- [x] 实测对比调优 glibc 与替代分配器，基于实测净收益结论保留调优 glibc

### 验证

- [x] 实测 Release 进程 RSS / PSS / 线程数并记录对比
- [x] 全量 `cargo fmt --check`、`cargo test --locked`（356 项）、`cargo build --release --locked`（0 警告）
- [x] 独立代码审查并修复全部 8 项问题

### 收尾

- [x] 更新进度并重命名需求文档为 `-done.md`

## 当前进度

全部优化、独立审查修复、全量回归测试、Release 构建与实测对比均已完成。

## 风险与阻塞

- 无新增阻塞项；在具备硬件 GPU（Vulkan/OpenGL）的实体 Linux 桌面上因无需加载 `libLLVM.so.19.1`（54.7 MiB），实际 RSS 还将显著低于本机软渲染实测的 151.2 MiB。
