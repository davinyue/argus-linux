# 支持手动触发 Linux Build 工作流自动发布 GitHub Release

## 背景

用户在 GitHub Actions 页面手动触发 `Linux Build #2` 后，双架构（`x86_64` 与 `arm64`）均已构建成功，但因原 `release` 任务仅在 `refs/tags/linux-v*` 时执行而被跳过。用户选择方案 2：支持在网页 `Run workflow` 手动触发时直接发布 GitHub Release。

## 目标

扩展 `.github/workflows/linux-build.yml`，在保留 `linux-v*` 标签自动发布的同时，为 `workflow_dispatch`（与 `workflow_call`）增加发布开关与可选标签名输入，实现手动一键构建并发布双架构 Release。

## 范围

- `.github/workflows/linux-build.yml`

## 非目标

- 不修改构建与打包逻辑，不改动上游 Windows 工作流。

## 关键设计

- `workflow_dispatch.inputs` 新增：
  - `publish_release`（布尔，默认 `true`）：构建完成后自动发布 GitHub Release。
  - `release_tag`（字符串，默认空）：留空时从 `crates/argus-linux/Cargo.toml` 读取版本号自动生成 `linux-v<version>`。
- `release` 任务条件扩展为 `startsWith(github.ref, 'refs/tags/linux-v') || inputs.publish_release == true`，且：
  - 首次发布时通过 `--target "$GITHUB_SHA"` 精确绑定本次构建提交，避免并发推送漂移；
  - 同名 Release 已存在时改用 `gh release upload --clobber` 幂等覆盖附件，避免重复点击失败。
- 所有新增与已有第三方 Action 均保持固定完整提交 SHA。

## 验收标准

- `.github/workflows/linux-build.yml` 通过 PyYAML 解析与固定 SHA 检查。
- 版本号提取 `awk` 命令在本地准确读取 `crates/argus-linux/Cargo.toml` 的 `0.0.1` 并生成 `linux-v0.0.1`。
- 提交信息通过 `scripts/release.mjs lint`。

## 任务清单

### 分析

- [x] 核对 `linux-build.yml` 现有条件与重复发布幂等性需求

### 实施

- [x] 扩展 `workflow_dispatch` / `workflow_call` 输入与 `release` 任务逻辑

### 验证

- [x] 本地验证 YAML 语法、固定 SHA 及 `awk` 版本解析脚本

### 收尾

- [x] 提交改动并归档需求记录

## 当前进度

已完成工作流修改与本地校验，已提交至本地 `main` 分支待推送。

## 风险与阻塞

- `gh release create` / `upload` 云端行为将在推送并触发工作流后验证。
