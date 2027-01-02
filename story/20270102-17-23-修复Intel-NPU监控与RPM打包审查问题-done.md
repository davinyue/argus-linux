# 修复 Intel NPU 监控与 RPM 打包审查问题

## 背景

对 `feat/intel-npu-monitoring` 分支（提交 `fbba475` 与 `806152d`）进行代码审查后，确认存在以下缺陷与兼容性缺口：

1. `npu::utilization` 对 `> 100.0%` 采用硬丢弃，在持续 100% NPU 推理压测下，任意微秒级时钟/系统调用抖动都会导致利用率退化为 `None`（界面闪现 `—` 且曲线断口）。
2. 在性能页暂停刷新或按住 `Ctrl` 超过一个采样周期时，后台采样循环将暂停视作离开会话并销毁 `npu::Collector`，导致已累积的 60 点 NPU 历史曲线被清空。
3. `npu_page` 根 `column()` 缺少 `.flex_shrink_0()`，且未绑定 `ScrollHandle` 与滚动条指示器，在默认窗口尺寸或高缩放下缺少滚动提示并存在布局压缩风险。
4. `packaging/linux/build-rpm.mjs` 中 `regularWrite` 与 `%defattr(-,root,root,-)` 受构建机 `umask` 影响，严格 `umask` 下会导致预览包可执行文件及私有目录权限收紧；脚本同时拒绝 SemVer 预发布版本号（会阻断未来 beta/rc 的 x86_64 CI 构建），将 `dlopen` 可选的 `libwayland-client` 设为硬 `Requires`，且文件模式为 `100644`、CI 未覆盖 `--preview` 分支。

## 目标

1. 修复 NPU 满载抖动丢点、暂停/Ctrl 冻结丢失历史、NPU 子页布局与滚动条问题，并补齐单元测试。
2. 修复 `build-rpm.mjs` 的权限、预发布版本映射、Wayland 弱依赖与可执行位问题，并在 CI 中增加预览 RPM 冒烟验证及文档说明。
3. 完成格式化、全量单测、Release 构建、脚本自检与双路代码复审后提交并推送至 `origin/feat/intel-npu-monitoring`。

## 范围

- `crates/argus-linux/src/npu.rs`
- `crates/argus-linux/src/desktop.rs`
- `crates/argus-linux/src/desktop/performance.rs`
- `crates/argus-linux/src/desktop/surface.rs`
- `crates/argus-linux/src/desktop/components_page/taskbar.rs`
- `packaging/linux/build-rpm.mjs`
- `.github/workflows/linux-build.yml`
- `docs/development/build.md`

## 非目标

- 不在应用内更新器中新增 RPM 自动安装流程（仅在文档明确说明 RPM 通过 `dnf` 升级）。
- 不修改 `vendor/gpui`、`Cargo.toml` 版本字段或多语言翻译键。

## 关键设计

- `npu::utilization` 允许最高 `105.0%` 的采样抖动并钳制到 `0.0..=100.0`，超过阈值或计数器回退仍返回 `None`。
- `npu::Session::sample(active, paused, generation)` 区分会话存活与临时暂停：仅 `!active` 或 `generation` 变更时丢弃 `Collector`；`paused` 时不读 sysfs 且仅调用 `Collector::reset_baselines()` 清空 `Track.busy`，保留 `Track.history`；恢复刷新时递增 `sample_wake_gen`。
- `Monitor` 增加 `npu_scroll: gpui::ScrollHandle`，`npu_page` 根 `column()` 增加 `.flex_shrink_0()`，接入 `track_scroll`、`npu-scrollbar` 及切页/切设备滚动复位。
- `build-rpm.mjs` 在 `regularWrite` 补齐 `fs.chmodSync`、spec 使用 `%defattr(-,root,root,0755)`、支持 `X.Y.Z-<pre>` 映射为 `X.Y.Z~<pre>`、`libwayland-client.so.0()(64bit)` 改为 `Recommends`、导出纯函数便于单测并添加可执行权限；CI 在临时目录执行 `--preview` 冒烟验证。

## 验收标准

- `npu.rs` 单元测试覆盖满载小抖动钳制、异常跳变过滤、暂停保留历史并重置基线、离开会话销毁采集器。
- `cargo fmt -p argus-linux -- --check`、`cargo test --locked -p argus-linux`、`cargo build --release --locked -p argus-linux` 全部通过。
- `node --check packaging/linux/build-rpm.mjs` 及针对 `mapRpmVersion` / `renderSpec` / `regularWrite` 严格 `umask` 权限测试通过。
- 双路代码复审无未解决的中高危问题，提交并推送到 `origin/feat/intel-npu-monitoring`。

## 任务清单

### 分析

- [x] 明确审查发现的问题根因与影响范围
- [x] 确认本机仓库内 Rust 工具链路径与 ELF 动态依赖事实

### 实施

- [x] 修复 `npu.rs` 满载抖动钳制与暂停保留历史逻辑并补齐单测
- [x] 修复 `desktop.rs` / `performance.rs` / `surface.rs` / `taskbar.rs` 暂停会话与 NPU 布局滚动
- [x] 修复 `build-rpm.mjs`、`.github/workflows/linux-build.yml` 与 `docs/development/build.md`

### 验证

- [x] 运行 `cargo fmt --check`、`cargo test --locked`、`cargo build --release --locked`
- [x] 运行 `build-rpm.mjs` 语法与逻辑/权限单测及 YAML/换行符检查
- [x] 完成双路独立复审并闭环全部有效问题

### 收尾

- [x] 更新需求记录并重命名为 `-done.md`
- [x] 检查 `git diff`，按规范提交并推送至 `origin/feat/intel-npu-monitoring`

## 当前进度

已完成全部代码与打包修复，验证结果如下：
- `cargo fmt --check`：通过
- `cargo test --locked`：全部通过（400 + 13 + 6 = 419 项，0 失败）
- `cargo build --release --locked`：构建通过
- `node --check packaging/linux/build-rpm.mjs` 与版本映射/spec 依赖/严格 `umask` 权限断言：通过
- `.github/workflows/linux-build.yml` YAML 校验与全变更文件 UTF-8/LF 检查：通过
- 双路代码复审已闭环，准备提交并推送至 `origin/feat/intel-npu-monitoring`。

## 风险与阻塞

- 本机未安装 `rpmbuild`，且无 Intel NPU / Fedora 真机环境；RPM 实际构建与安装需依赖 CI 与目标真机进一步确认。
