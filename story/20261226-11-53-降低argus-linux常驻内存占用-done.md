# 降低 argus-linux 常驻内存占用

## 背景

实测正在运行的 `argus-linux` 进程在 20 余分钟内 `VmRSS` 达到 ~774–791 MB（`RssAnon` 达 668 MB），明显高于常驻系统监控工具的合理水位。现场 `smaps` 与源码审计定位出三大根因：
1. **历史数据 24 小时全量常驻与容量泄漏（~471 MB）**：启动时将 24 小时 JSONL（本机 446 MB）全部进程快照一次性反序列化驻留内存，且 `compact()` 使用 `r.processes.clear()` 未释放底层容量；每秒构建全量 766 个进程（含数百个零资源内核线程）及重复 `String`。
2. **图标选型过大与缓存无上限（~50–150 MB）**：`icons.rs` 在 `32x32` 之前优先扫描 `128x128`/`256x256@2`/`scalable`，且各列表直接通过 `img(PathBuf)` 写入 GPUI 全局永不淘汰的 `App::loading_assets`。
3. **多线程 glibc arena 膨胀与动态阈值滞留**：GPUI 拉起 32 个后台工作线程导致 73 个 64 MB glibc arena 碎片滞留，动态 `M_MMAP_THRESHOLD`/`M_TRIM_THRESHOLD` 爬升至 32 MiB 后释放的大缓冲难以归还内核。

## 目标

在不改动 `vendor/gpui`、不新增 Cargo 依赖、保持既有磁盘历史 JSONL 格式完全兼容与所有界面功能完整可用的前提下，落实以下三项优化：
1. 重构历史模块内存留存与流式按需加载，消除启动 470+ MB 内存尖峰与持续容量泄漏，并缩小磁盘 JSONL 体积。
2. 调整图标扫描尺寸优先级并引入有界 LRU `ImageCache`（含帧后延迟安全淘汰及切页/隐藏到托盘主动 `drop_image`），彻底绕开无界 `App::loading_assets`。
3. 接入进程启动初期 glibc `mallopt` arena/阈值调优与关键生命周期节点的 `malloc_trim(0)`。

## 范围

- 新增 `crates/argus-linux/src/memory_tuning.rs`：glibc `mallopt` 初始化（`M_ARENA_MAX=4`、`M_MMAP_THRESHOLD=256 KiB`、`M_TRIM_THRESHOLD=256 KiB`）与 `trim_now()` / 限频 `trim_throttled()` 工具及单测。
- 修改 `crates/argus-linux/src/history.rs`、`crates/argus-linux/src/desktop/history_page.rs`、`crates/argus-linux/src/desktop.rs`、`crates/argus-linux/src/main.rs`：
  - `compact_memory` / `compact_disk` 替换 `.clear()` 为 `Vec::new()`；内存仅保留 24h 系统指标与近 10 分钟 5s 步长非空转进程快照。
  - `Process.name` / `Metric.device` 改为 `Arc<str>` 配合有界 `NameInterner` 去重驻留，紧凑字段（`Option<f32>` / `Option<u32>`）与兼容 `#[serde(default, skip_serializing_if = ...)]` 序列化，过滤零资源内核线程。
  - 启动加载先嗅探行首 `"time"`，对 10 分钟前 JSONL 直接反序列化为 `MetricsOnlyRecord`（跳过 `"processes"` 零分配）；流式化 `compact_hour`（按新增读入行数触发压缩，避免 `O(N²)`）并在后台自动压缩未压缩的过期小时文件。
  - 历史页长时段（15m/1h/6h/24h 或回溯）采用单遍后台流式按需查询（瞬时/范围平均/60 桶趋势/单进程曲线/独立 CPU 与 GPU Top-3），拆分请求键 `disk_query_key` 与结果键 `disk_result_key` 防止旧数据串图，离开历史页或隐藏主窗口时释放缓存并 `trim`。
- 修改 `crates/argus-linux/src/icons.rs`，新增 `crates/argus-linux/src/desktop/icon_cache.rs`，并接入 `desktop.rs`、`connections_page.rs`、`startup_page.rs`、`taskbar.rs`、`taskbar_hover.rs`：
  - `32x32` / `48x48` 优先于大尺寸图标，保持 `breeze/status/22` 位于搜索列表末尾兜底。
  - 实现共享有界 `LruIconCache`（96 条 / 12 MiB，帧内记录 `active_keys` 并经 `cx.defer` 延迟至帧后安全 `drop_image`），切页与隐藏到托盘时主动缩容释放。

## 非目标

- 不修改 `vendor/gpui` 或 `vendor/gpui-platform-linux`（不改 GPUI 后台线程数或 `WgpuAtlas` 内部实现）。
- 不新增外部 Cargo 依赖（复用已有 `libc = "0.2"`，保持 `--locked`）。
- 不更改进程表“内存”列的 `VmRSS` 展示口径。

## 关键设计

- **历史冷热分离 + 零分配启动加载**：`History::load` 严格匹配行首 `{"time":` 整数，早于 `now - DETAIL` 的记录直接反序列化为 `MetricsOnlyRecord`（serde 跳过 `"processes"`，零堆分配）；近 10 分钟仅按 `PROCESS_PERIOD = 5s` 保留非空转进程。长时段历史查询在 `background_executor` 上按需流式扫描对应小时 `.jsonl` 并与内存快照去重合并；通过 `disk_query_key` / `disk_result_key` 分离、`disk_query_seq` 取消、Pin 实时漂移按窗口时长节流、实时内存 `cached` 防回退以及 `[cutoff - 90s, cutoff)` 边界最近时间戳择优，保证图表与 Tooltip 准确且低 I/O。
- **帧后延迟安全淘汰的有界 LRU `ImageCache`**：鉴于 Argus 内置 GPUI 的 `Window::drop_image` 会立即从 `sprite_atlas` 移除瓦片，`LruIconCache::load` 在 `paint` 阶段仅记录本帧访问的 `active_keys` 并通过 `cx.defer` 在 `draw()` + `present()` 后统一淘汰非活跃旧条目，绝不淘汰当前帧任何已绘制图标；直接挂在 `img(path).image_cache(&icon_cache)` 而非根容器，保留 GPUI `SpliceContext` 视图缓存优化。
- **glibc arena 与大块直还调优**：在 `main()` 最早阶段（任意线程创建前）调用 `memory_tuning::init_allocator()`，遵循外部 `MALLOC_ARENA_MAX` 覆盖；在历史加载完成与主窗口隐藏到托盘时执行 `trim_now()`，在小时压缩、离开历史页、图标淘汰与后台 5 分钟稳态周期执行限频 `trim_throttled()`。

## 验收标准

1. `history.rs`、`history_page.rs`、`memory_tuning.rs`、`icons.rs`、`icon_cache.rs` 均具备覆盖核心优化逻辑、审查边界与旧格式兼容的单元测试。
2. 历史页 5m/15m/1h/6h/24h 切换、瞬时/范围平均、趋势折线、单进程观察、多轨 CPU/GPU 悬停 Top-3 及向后兼容读取旧 `.jsonl` 全部正常。
3. 进程/连接/启动/任务栏悬停卡片图标全部经由有界 `LruIconCache` 加载并在帧后/切页/隐藏到托盘时安全释放。
4. `cargo fmt --check`、`cargo test --locked`（247 passed）、`cargo build --release --locked`（零警告）全部通过，并完成独立代码审查与全部 12 项问题及 1 处死代码警告修复。

## 任务清单

### 分析

- [x] 采集线上进程 `smaps`/线程数据并定位 791 MB 内存根因
- [x] 梳理历史模块、GPUI `ImageCache` API 与 `libc` 调优约束

### 实施

- [x] 阶段一：实现 `memory_tuning.rs`、重构 `history.rs` / `history_page.rs` 并接入 `main.rs` / `desktop.rs`
- [x] 阶段二：优化 `icons.rs` 尺寸优先级、实现 `desktop/icon_cache.rs` 并接入全部图标渲染点

### 验证

- [x] 执行 `cargo fmt --check`、`cargo test --locked`（247 passed, 0 failed, 0 warnings）与 `cargo build --release --locked`（0 warnings）
- [x] 完成独立代码审查并修复全部 12 项高/中/低优先级问题与 1 处 `dead_code` 警告

### 收尾

- [x] 核对最终 `git diff` 并更新当前进度
- [x] 将需求记录重命名为 `-done.md`

## 当前进度

全部三项内存优化实现、独立代码审查 12 项修复、`cargo fmt --check`、`cargo test --locked`（247 passed, 0 failed, 0 warnings）与 `cargo build --release --locked`（0 warnings）均已完成。

## 风险与阻塞

- `mallopt` / `malloc_trim` 仅在 `#[cfg(all(target_os = "linux", target_env = "gnu"))]` 生效，非 gnu 目标自动回退为安全空操作。
- 尚未重启本机正在运行的旧版 `argus-linux` 实例（PID `2074297`）以实测新版 Release 二进制的桌面运行期 `VmRSS`；历史加载、磁盘压缩、按需查询、LRU 延迟淘汰与分配器调优均已通过单元测试验证。
