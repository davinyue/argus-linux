# 隐私政策 / Privacy policy

[简体中文](#简体中文) · [English](#english)

## 简体中文

`argus-linux` 是运行在本地 Linux 桌面环境中的系统监控与任务管理器。程序默认以普通用户权限运行，在本机只读处理进程、CPU、内存、磁盘、网络、GPU、系统服务与启动项信息。`argus-linux` 不内置任何使用行为遥测、广告追踪、自动更新检查或自动崩溃上报功能，也不会向外部服务器上传进程列表、命令行、账户名、网络连接或本机硬件信息。

### 本地数据读取与权限控制

- **普通用户只读监控**：默认仅读取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2`（通过 `busctl` 只读查询缓存的 SMART 信息）等系统公开接口，不写入硬件寄存器或内存 EEPROM。
- **本地历史记录**：程序将系统指标、进程名称、PID、启动标识和可读取的资源使用数据写入当前用户的 `XDG_STATE_HOME/argus-linux/history`（默认 `~/.local/state/argus-linux/history`）。记录保留约 24 小时并定期清理，关闭程序后仍可读取。历史数据不会上传。
- **可选的提权操作（由用户主动触发）**：
  - 通过 `pkexec` 弹出系统授权框执行高权限管理动作，包括安装只读 DKMS 内存采集模块（`crates/argus-linux/src/memory_setup.rs`）、控制 `systemd` 服务与启动项，以及终止其他用户进程或关闭网络连接。若未确认授权，相关只读监控功能仍可正常使用。
  - 若需读取受限的 Intel RAPL 功耗计数器或已加载的 `ryzen_smu` / SPD 内存时序接口，用户可在普通终端预先缓存 `sudo` 凭证并显式设置环境变量 `ARGUS_RAPL_SUDO=1` 或 `ARGUS_MEMORY_SUDO=1` 后以普通用户启动界面；程序仅以非交互式 `sudo -n` 执行固定只读查询，不会以 root 运行图形界面。
- **单实例与系统托盘通信**：程序在当前用户的运行时目录（如 `XDG_RUNTIME_DIR`）建立单实例锁文件与 Unix 域套接字，并通过当前用户桌面会话 D-Bus 注册 `StatusNotifierItem` 托盘图标与菜单，仅用于本机桌面交互。

### 联网与外部链接

- **无内置联网请求**：`argus-linux` 本身不发起版本更新检查、驱动下载或遥测请求。
- **手动打开外部链接与提交反馈**：当用户主动在浏览器中打开项目主页、Release 页面、提交 Issue 或安全报告时，请求将由浏览器直接访问 GitHub；公开提交的 Issue、附件、截图或终端输出内容对他人可见，适用 [GitHub 隐私声明](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)。提交诊断输出前，请自行检查并删去用户名、主机名、路径或设备序列号等敏感信息。

隐私相关问题可通过 [GitHub Issues](https://github.com/davinyue/argus-linux/issues) 联系维护者；涉及安全漏洞或敏感材料时，请使用[私密安全报告](https://github.com/davinyue/argus-linux/security/advisories/new)。

## English

`argus-linux` is a local system monitor and task manager for Linux desktops. By default, it runs with standard user privileges and processes information about processes, CPU, memory, disks, networks, GPUs, systemd services, and startup entries locally in read-only mode. `argus-linux` contains no usage telemetry, advertising trackers, automatic update checks, or automatic crash reporting, and never uploads process lists, command lines, account names, network connections, or hardware details.

### Local data collection and privilege controls

- **Standard-user read-only monitoring**: By default, `argus-linux` reads only local system interfaces such as `/proc`, `/sys`, `hwmon`, `udev`, and `UDisks2` (read-only queries of cached SMART data via `busctl`), without writing to hardware registers or memory EEPROMs.
- **Local history**: System metrics, process names, PIDs, start identifiers and available resource usage are saved under the current user’s `XDG_STATE_HOME/argus-linux/history` (default `~/.local/state/argus-linux/history`). Records are retained for approximately 24 hours and periodically removed. History remains available after restart and is never uploaded.
- **Optional user-authorized privilege escalation**:
  - System authorization via `pkexec` is requested only when the user explicitly initiates privileged actions, such as installing the read-only DKMS memory module (`crates/argus-linux/src/memory_setup.rs`), managing systemd services/startup units, or terminating processes / closing network connections owned by other users. Dismissing authorization leaves standard monitoring unaffected.
  - When Intel RAPL energy counters or `ryzen_smu` / SPD interfaces are restricted to root, users may cache `sudo` credentials in a terminal (`sudo -v`) and explicitly launch the GUI as a standard user with `ARGUS_RAPL_SUDO=1` or `ARGUS_MEMORY_SUDO=1`. Only fixed non-interactive `sudo -n` read queries are executed; the GUI itself never needs to run as root.
- **Single-instance and system tray IPC**: The application creates a lock file and Unix domain socket in the user's runtime directory (such as `XDG_RUNTIME_DIR`) and registers a `StatusNotifierItem` tray icon over the user's session D-Bus strictly for local desktop integration.

### Networking and external links

- **No built-in network calls**: `argus-linux` does not perform automatic update checks, driver downloads, or telemetry requests.
- **User-initiated links and feedback**: Opening the project repository, releases, issues, or security advisories in a web browser connects directly to GitHub under the [GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Public issues, attachments, screenshots, and terminal logs are visible to others; please review and redact sensitive usernames, hostnames, paths, or hardware identifiers before submitting.

For privacy questions, contact the maintainers via [GitHub Issues](https://github.com/davinyue/argus-linux/issues). For security vulnerabilities or sensitive reports, use a [private security advisory](https://github.com/davinyue/argus-linux/security/advisories/new).
