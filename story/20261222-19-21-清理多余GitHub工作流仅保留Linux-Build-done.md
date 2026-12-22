# 清理多余 GitHub Actions 工作流仅保留 Linux Build

## 背景

当前仓库 `.github/workflows/` 沿用了上游 Windows 项目共 10 个无关工作流（`check.yml`、`comment-guard.yml`、`issue-ai.yml`、`issue-triage.yml`、`nightly.yml`、`package.yml`、`release.yml`、`signing.yml`、`website.yml`、`winget.yml`），不仅干扰 Actions 页面，还会每日自动运行失败的 `Nightly` 定时任务。用户明确要求仅保留 `Linux Build`。

## 目标

删除 `.github/workflows/` 中除 `linux-build.yml` 外的全部 10 个上游工作流文件。

## 范围

- 删除 `.github/workflows/{check,comment-guard,issue-ai,issue-triage,nightly,package,release,signing,website,winget}.yml`
- 完整保留 `.github/workflows/linux-build.yml`

## 非目标

- 不修改 `.github/workflows/linux-build.yml` 本身，不改动仓库源码或脚本。

## 关键设计

- 确认 `linux-build.yml` 无任何对其他工作流的 `workflow_call` 依赖，直接移除 10 个多余工作流文件即可。

## 验收标准

- `.github/workflows/` 下仅剩 `linux-build.yml` 且 YAML 解析有效。
- 提交信息通过 `scripts/release.mjs lint`。

## 任务清单

### 分析

- [x] 确认 `linux-build.yml` 独立运行且不依赖其余 10 个工作流

### 实施

- [x] 删除 10 个上游多余工作流文件

### 验证

- [x] 确认 `.github/workflows/` 仅余 `linux-build.yml` 且语法有效

### 收尾

- [x] 提交改动并归档需求记录

## 当前进度

已清理多余工作流并在本地提交，待用户确认后推送至 `origin/main`。

## 风险与阻塞

- GitHub Actions 界面对已有历史运行记录的工作流（如 `Nightly #1`）在删除 YAML 后仍可能保留历史入口，删除该条历史 run 后侧边栏即可彻底清空。
