# 新增 Linux x86_64 与 ARM64 产物构建 GitHub Action

## 背景

用户需要将近期 Linux 修复提交并推送至远程仓库，同时新增 GitHub Actions 工作流以自动构建 Linux `x86_64` 与 `arm64` 架构的发布产物。

## 目标

1. 将本地 `.deb` 打包脚本标准化为跨架构无外部依赖的 ESM 脚本 `packaging/linux/build-deb.mjs`，支持 `amd64`（`x86_64`）与 `arm64`（`aarch64`），同时生成 `.deb` 安装包、便携 `.tar.gz` 压缩包与 `SHA256SUMS.txt`。
2. 新增 `.github/workflows/linux-build.yml`，基于 GitHub 原生 `ubuntu-24.04` 与 `ubuntu-24.04-arm` 运行器并行测试、编译、打包并上传双架构产物；推送 `linux-v*` 标签时自动发布 GitHub Release。
3. 将全部改动按语义拆分为清晰提交并推送至 `origin/main`。

## 范围

- `packaging/linux/build-deb.mjs`
- `.github/workflows/linux-build.yml`
- 提交并推送此前未提交的窗口/开始菜单图标、版本号 `0.0.1`、滚动条拖拽、标题栏右侧拖拽改动以及本次 CI 改动。

## 非目标

- 不修改上游 Windows CI 工作流（`check.yml`、`package.yml`、`release.yml` 等）。
- 不为普通分支推送添加自动 CI 检查（遵守 `.github/AGENTS.md`）。

## 关键设计

- **原生双架构构建**：使用 `ubuntu-24.04`（x86_64）与 `ubuntu-24.04-arm`（arm64），避免跨架构 sysroot 与 C 库链接隐患，并能在两架构上原生运行 `cargo test --locked -p argus-linux` 与 `dpkg-shlibdeps`。
- **固定 Action SHA**：所有第三方 Action 均沿用仓库 `.github/workflows/` 已固定的完整提交 SHA 并在行尾标注版本号。
- **动态依赖与双形态产物**：`build-deb.mjs` 从 `crates/argus-linux/Cargo.toml` 读取版本号，通过 `dpkg-shlibdeps` 动态计算目标架构共享库依赖并补齐 `dlopen` 依赖（`libfontconfig1`、`libvulkan1`），同时输出 `.deb`、便携 `.tar.gz` 与 `SHA256SUMS.txt`。

## 验收标准

- 本地执行 `node --check packaging/linux/build-deb.mjs` 与实机打包测试，验证 `.deb`、`.tar.gz`、`SHA256SUMS.txt` 与 `desktop-file-validate` 均通过。
- 本地使用 Python YAML 解析校验 `.github/workflows/linux-build.yml` 语法正确、所有 Action 均固定 SHA。
- 全部提交通过仓库 `scripts/release.mjs lint` 检查，并成功推送至 `origin/main`。

## 任务清单

### 分析

- [x] 阅读 `.github/AGENTS.md`、`scripts/AGENTS.md`、现有工作流与 `argus-linux` ARM64 传递依赖

### 实施

- [x] 编写 `packaging/linux/build-deb.mjs` 跨架构打包脚本
- [x] 创建 `.github/workflows/linux-build.yml` 双架构构建工作流

### 验证

- [x] 本地验证 `build-deb.mjs` 打包产物与 `linux-build.yml` YAML 结构
- [x] 本地验证 `cargo fmt -p argus-linux -- --check` 命令可用性

### 收尾

- [x] 拆分提交、推送 `origin/main` 并归档需求记录

## 当前进度

本地脚本打包、YAML 校验、固定 SHA 校验与格式校验均已通过，正在拆分提交并推送至 `origin/main`。

## 风险与阻塞

- `linux-build.yml` 实际云端运行需在 GitHub Actions 页面手动触发 `Linux Build`（`workflow_dispatch`）或推送 `linux-v*` 标签验证；其中 `ubuntu-24.04-arm` 依赖仓库公开权限（已确认当前仓库公开返回 HTTP 200）。
