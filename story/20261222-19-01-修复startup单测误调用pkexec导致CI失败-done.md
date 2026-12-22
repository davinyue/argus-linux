# 修复 startup 单元测试误调用 pkexec 导致无头 CI 失败

## 背景

GitHub Actions `Linux Build #1` 在 `ubuntu-24.04-arm`（`arm64`）原生编译成功且 130/131 项单测通过，仅 `startup::tests::systemd_cron_parsing_occurrences_path_and_exec_edge_cases` 在 `crates/argus-linux/src/startup.rs:4503` 失败。

根因：该用例原本意在验证写入 256 KiB 标准输入触发 `BrokenPipe` 时不会掩盖 `exit 126` 对应的 `ActionError::AuthCancelled`，却调用了 `run_command_inner(true, "/bin/sh", ...)`，非 root 环境下会实际执行 `/usr/bin/pkexec /bin/sh -c "exit 126"`；无 Polkit 交互代理或未安装 `pkexec` 的无头 Ubuntu CI 运行器上不会返回 `126`。

## 目标

拆分命令构造与执行逻辑，使该单元测试直接对 `/bin/sh -c "exit 126"` 验证 `BrokenPipe` + 退出码 `126` 映射路径，彻底消除对宿主 `/usr/bin/pkexec` 与桌面 Polkit 代理的依赖。

## 范围

- `crates/argus-linux/src/startup.rs`

## 非目标

- 不改变生产环境下 `run_command_inner` 的提权调用与错误分类行为。

## 关键设计

- 从 `run_command_inner` 抽取内部函数 `run_prepared_command(mut cmd: Command, privileged: bool, stdin_data: Option<&str>)`，生产调用路径保持完全一致。
- 单元测试改为直接构造 `Command::new("/bin/sh")` 执行 `exit 126` 并传入 256 KiB 标准输入，调用 `run_prepared_command(auth_cmd, true, Some(&large_stdin))`。

## 验收标准

- `rustfmt --edition 2024 --check crates/argus-linux/src/startup.rs` 通过。
- `cargo test --offline --locked -p argus-linux` 131/131 全部通过（0 警告）。

## 任务清单

### 分析

- [x] 通过 Chrome 与 GitHub API 定位 `Linux Build #1` ARM64 失败日志及根因

### 实施

- [x] 抽取 `run_prepared_command` 并修正 `startup.rs:4503` 单测

### 验证

- [x] 本地运行 `rustfmt` 与 `cargo test --offline --locked -p argus-linux` 验证全部通过

### 收尾

- [x] 更新进度并归档需求记录

## 当前进度

`rustfmt --edition 2024 --check` 通过，`cargo test --offline --locked -p argus-linux` 131/131 全部通过（0 警告，耗时由 ~10s 降至 1.78s），已本地提交待推送重跑 CI。

## 风险与阻塞

无。
