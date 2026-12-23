# AGENTS.md

本文件面向在 `argus-linux` 仓库工作的 AI 代理，约定仓库结构、关键约束、验证命令与提交流程。面向用户的说明见 [README.md](README.md) 与 [docs/development/build.md](docs/development/build.md)。

## 项目结构

Argus Linux 版（`argus-linux`）是基于 Rust 与 GPUI 原生 Linux 后端构建的系统监控与任务管理器，直接读取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等原生接口。主要目录职责如下：

- `crates/argus-linux`：主程序与全部 Linux 采集、控制及界面实现（含嵌入式 `dkms/` 内核模块源码）。
- `vendor/gpui`：仓库内置的 GPUI 跨平台核心与 Linux 平台后端（通过根 `Cargo.toml` 的 `[patch.crates-io]` 引入）。
- `packaging/linux/build-deb.mjs`：`.deb` 软件包与便携 `.tar.gz` 压缩包打包脚本。
- `.github/workflows/linux-build.yml`：`x86_64` 与 `arm64` 原生构建、测试、打包与 Release 发布工作流。
- `locales/zh-CN/`：界面与原生菜单的中文本地化 JSON 文案。
- `resources/icons/*.png` 与 `resources/icons/logo-48.svg`：应用托盘、窗口及桌面安装包使用的图标资源。

## 关键约束

- **先查工作区状态**：开始前先执行 `git status` 和 `git diff`，识别其他人或其他代理的未提交改动，不得悄悄覆盖。
- **保留显式版本字段**：必须保留 `crates/argus-linux/Cargo.toml` 中 `[package]` 下的显式 `version = "..."`（不要改为 `version.workspace = true`），因为 `.github/workflows/linux-build.yml` 与 `packaging/linux/build-deb.mjs` 会直接解析该字段。
- **克制修改 vendored GPUI**：除非修复明确位于图形后端或窗口层的问题并经过验证，否则不要修改 `vendor/gpui`。
- **权限与安全边界**：默认以普通用户权限只读运行；需要特权的操作（如 DKMS 内存模块安装、systemd 服务/启动项控制、跨用户结束进程或关闭连接）仅在用户明确触发时通过 `/usr/bin/pkexec` 或显式环境变量启用的 `sudo -n`（`ARGUS_RAPL_SUDO=1`、`ARGUS_MEMORY_SUDO=1`）执行。新增需要 root 权限或内核模块的能力前，须先征得用户同意。
- **发布与标签限制**：未经用户明确要求，不得执行 `git push`、打标签或发布操作；推送 `linux-v*` 标签会自动触发正式构建与 Release 发布。
- **隐私与脱敏**：提交进仓库的内容与示例数据不得包含开发者本机私密信息（如用户名、家目录路径、真实硬件序列号、MAC 地址、IP 地址等）；测试与文档示例应使用虚构或文档保留值。
- **编码与格式**：所有文本文件统一使用 UTF-8 编码与 LF 换行符；代码注释使用英文，用户可见界面文案写入 `locales/zh-CN/`。

## 验证命令

按改动范围运行最小且充分的验证，不要无故跳过检查：

```bash
cargo fmt --check
cargo test --locked
cargo build --release --locked
```

涉及打包脚本、桌面文件、图标或发布流程变更时，在具备 Debian 打包工具链（`dpkg-deb`、`dpkg-shlibdeps`、`desktop-file-validate`）的 Linux 环境中补充验证：

```bash
node packaging/linux/build-deb.mjs --tarball --checksums
```

仅修改文档、注释或模板配置时，核对内容准确性、链接有效性与格式（YAML / JSON / Markdown）即可，无需重新编译 Rust。

## 提交规范

- 采用中文编写 **Conventional Commits**：`<type>(<scope>): <简短中文描述>`（跨模块可省略 scope）。
- 常用 `type`：`feat`、`fix`、`docs`、`style`、`refactor`、`perf`、`test`、`build`、`ci`、`chore`、`revert`。
- 提交标题应概括用户或维护者可感知的变化；正文说明原因与影响，不要写入常规检查过程或代理工作说明。
- 提交前检查 `git diff --cached`，确认未夹带临时文件、调试残留或无关改动。
