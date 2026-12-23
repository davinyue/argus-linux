# 参与贡献

感谢关注 `argus-linux`（[https://github.com/davinyue/argus-linux](https://github.com/davinyue/argus-linux)）。提交 Issue 或拉取请求（PR）之前，请先阅读本指南。

## 报告问题

- Issue 模板分为**缺陷报告**、**读数异常**、**功能建议**与**翻译问题**，每份 Issue 请只聚焦一个具体问题。
- 提交缺陷报告或读数异常时，请完整填写 Linux 发行版、内核版本（`uname -r`）、桌面环境与会话类型（X11 / Wayland）、显卡驱动及安装方式（`.deb` / `.tar.gz` / 源码构建），并附上终端输出（stderr）和相关截图。
- 提交日志或终端输出前，请检查并删去用户名、主机名、敏感路径或硬件序列号。
- 安全漏洞请勿公开提交，请通过[安全策略](/.github/SECURITY.md)中的私密通道报告。

## 拉取请求

- 较大的改动（新功能、采集架构调整、新增依赖或特权边界变化）建议先开 Issue 讨论方案。
- 每个 PR 聚焦单一明确的目标，避免混入无关重构或格式化改动。
- 涉及权限提升（`pkexec`、`sudo`、内核模块或系统配置修改）的新功能，须明确说明必要性、最小权限边界与失败回退行为。
- 涉及界面布局、样式、交互或文案的改动，须在 PR 中附上实际运行环境的截图并说明测试条件（桌面环境、缩放比例、窗口大小等）。

## 开发与构建

本地依赖、运行方式与打包说明见 [Linux 构建与打包](/docs/development/build.md)。

提交前请在仓库根目录按改动范围运行检查：

```bash
cargo fmt --check
cargo test --locked
cargo build --release --locked
```

若修改了 `.deb` / `.tar.gz` 打包脚本、桌面入口或图标资源，请在安装有 `dpkg-dev` 与 `desktop-file-utils` 的环境中验证打包：

```bash
node packaging/linux/build-deb.mjs --tarball --checksums
```

仅修改文档、注释或 GitHub 模板时，核对内容准确性、链接有效性与格式（Markdown / YAML / JSON）即可，无需重新编译 Rust。

## 代码约定

- 默认以普通用户权限通过 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等 Linux 原生接口采集数据，禁止要求以 `sudo` 直接运行整个图形程序。
- 文本文件统一使用 UTF-8 编码与 LF 换行符；代码注释使用英文，界面文案写入 `locales/zh-CN/`。
- 保持 `crates/argus-linux/Cargo.toml` 中的显式 `version = "..."` 字段，供打包脚本与 CI 发布工作流读取。
- 提交信息与 PR 标题请遵循 [Conventional Commits](https://www.conventionalcommits.org/zh-hans/v1.0.0/)（如 `feat(ui): ...`、`fix(cpu): ...`、`docs: ...`、`build: ...`）。
- 增删或更新 Cargo 依赖后，请同步更新 `THIRD-PARTY-NOTICES.txt`。

## AI 辅助贡献

使用 AI 辅助编写的 Issue 或拉取请求，请在正文中注明所使用的模型名称与版本，并确保代码与现象均经过人工核对和本地验证。

## 许可

向本仓库提交的所有贡献均依据与项目相同的 [GNU Affero General Public License v3.0 or later](/LICENSE)（`AGPL-3.0-or-later`）许可证发布。
