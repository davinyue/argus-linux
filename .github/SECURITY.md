# 安全策略

## 支持的版本

安全修复将发布在 `argus-linux` 的最新稳定构建与主分支代码中，旧版本不再单独维护或向后移植补丁。

## 报告漏洞

请勿通过公开 Issue 披露安全漏洞。所有潜在漏洞请通过以下私密渠道提交：

- [GitHub 私密漏洞报告](https://github.com/davinyue/argus-linux/security/advisories/new)

提交报告时，请尽量附带以下信息以便复现与评估：

- 受影响的 `argus-linux` 版本、Linux 发行版与内核版本（`uname -r`）；
- 触发条件与权限前提（例如同机普通用户、特定环境变量、polkit 策略状态、是否已安装 DKMS 模块等）；
- 最小复现步骤或概念验证（PoC）说明；
- 预期行为与实际造成的安全影响（权限提升、任意命令执行、文件篡改等）。

收到报告后会尽快确认、评估并协调修复；在修复发布前请保持信息保密。

## 重点关注范围

以下涉及 Linux 权限边界、外部命令执行或本机进程间通信的模块属于高优先级审计范围：

- **DKMS 内存采集模块安装器**（`crates/argus-linux/src/memory_setup.rs`）：通过 `/usr/bin/pkexec` 以 root 权限运行 `argus-linux --install-memory-support`，向 `/usr/src/argus-memory-1.0` 和 `/etc/modules-load.d/argus-memory.conf` 写入受限文件并调用 `apt-get` / `dkms` / `modprobe`。任何绕过符号链接检查、环境清理、硬件校验或借此实现任意文件写入/命令执行的问题均属于漏洞。
- **按需 `sudo` 只读采集路径**：`cpu.rs`（`ARGUS_RAPL_SUDO=1`）与 `dram.rs`（`ARGUS_MEMORY_SUDO=1`）在用户显式开启环境变量后，通过非交互式 `sudo -n` 执行固定只读查询。任何参数注入或非预期提权执行问题均属于漏洞。
- **特权控制操作**：`connections.rs`、`services.rs` 与 `startup.rs` 中通过 `/usr/bin/pkexec` 执行的结束进程、关闭连接与 `systemd` 单元控制动作（参数校验、脚本注入、TOCTOU 等边界问题）。
- **单实例与桌面托盘 IPC**（`crates/argus-linux/src/tray.rs`）：用户运行时目录下的单实例锁文件、`argus-linux.sock` Unix 域套接字，以及会话总线上的 D-Bus 接口（`dev.argus.TaskManager`、`StatusNotifierItem`、`com.canonical.dbusmenu`）。任何导致非预期目录占用、符号链接劫持、拒绝服务或未授权控制的问题均在关注范围内。

## 不在范围内

- 需要攻击者已具备 root 权限或物理访问权限才能实施的攻击。
- 已通过系统 polkit（`pkexec`）或本地 `sudo` 交互授权执行的预期范围内管理操作（如终止选定进程、启停选定系统服务）。
- 仅在用户主动手动以 `sudo` 直接运行整个图形界面时暴露出的桌面环境风险（官方文档已明确禁止使用 `sudo` 启动整个图形程序）。
