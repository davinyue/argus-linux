<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus 標誌">

# Argus

**快速、現代、資訊豐富的 Linux 工作管理員**

<!-- languages:start -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-active-dark.svg"><img src="../docs/images/languages/zh-TW-active-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![平台](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![授權條款](https://img.shields.io/badge/%E6%8E%88%E6%AC%8A%E6%A2%9D%E6%AC%BE-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[介面預覽](#screenshots) · [功能](#features) · [系統需求](#system-requirements) · [安裝與建置](#build-from-source) · [快速鍵](#keyboard-shortcuts) · [權限與隱私](#privacy) · [文件](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Argus Linux 主介面預覽" width="920">
</picture>

</div>

Argus Linux 版採用 Rust 與 GPUI 原生桌面後端建構，直接讀取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等 Linux 原生介面，提供低負擔的處理程序監控、硬體效能分析、服務／開機啟動／連線管理、桌面與工作列元件，以及完善的多語言與深淺外觀自訂能力。專案名稱取自希臘神話中的百眼巨人阿爾戈斯（Argus Panoptes）。

<a id="screenshots"></a>

## 📸 介面預覽

| 處理程序監控（淺色 · 頂部導覽） | 處理程序監控（深色 · 側邊導覽） |
| :---: | :---: |
| ![處理程序監控淺色介面](../docs/images/screenshots/processes-light.png) | ![處理程序監控深色側邊導覽介面](../docs/images/screenshots/processes-dark-side.png) |

| 效能與硬體監控（深色 · CPU 概覽） | 系統匣、桌面／工作列元件與閾值（深色） |
| :---: | :---: |
| ![效能監控深色介面](../docs/images/screenshots/performance-dark.png) | ![元件與閾值深色介面](../docs/images/screenshots/components-dark.png) |

| 語言與外觀設定（淺色 · 簡體中文） | 語言與外觀設定（深色 · 側邊導覽 · English） |
| :---: | :---: |
| ![語言與外觀淺色設定頁](../docs/images/screenshots/settings-appearance-light.png) | ![語言與外觀深色英文設定頁](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ 功能

- **處理程序監控**：支援依應用程式分組、處理程序樹與清單三種檢視；提供處理程序概況列（自動 / 一律顯示 / 隱藏）、依使用者分組（自動偵測多使用者與已中斷工作階段 / 一律分組 / 不分組）、處理程序頁與連線頁共用的自訂系統處理程序隱藏規則、指標懸停時暫停排序開關、右鍵選單與結束處理程序前確認、有界控制代碼／子處理程序資源外洩提示、4 項 Linux 原生名稱旁標記（Root 權限、已暫停 / 殭屍、容器 / 沙盒、系統服務 / 核心）、星標置頂、DRM fdinfo 處理程序 GPU 佔用欄及右側詳情面板。
- **系統歷史與處理程序觀察**：依時間檢視 CPU、記憶體、硬碟、網路、顯示卡、電池及系統指標，支援搜尋讀數、雙軸與多軌道、時間軸定位、固定讀數、處理程序區間統計、欄位設定以及歷史處理程序名稱標記。歷史紀錄於本機依使用者保存，保留 24 小時。
- **效能與硬體詳情**：
  - **CPU**：60 秒趨勢曲線支援整體檢視、多核邏輯處理器檢視與核心時間切換；詳情依插槽與實體核心分組，顯示使用率、頻率、`cpuidle` 閒置狀態、溫度感測器與依需求唯讀 RAPL 封裝／核心組功耗。
  - **記憶體與 DDR4 時序**：顯示記憶體使用量曲線、記憶體組成條（使用中、Zswap、待寫回、待命、可用）、Slab（`SReclaimable` / `SUnreclaim`）與已認可記憶體；詳情頁支援依插槽篩選，區分出廠實體 SPD（JEDEC / XMP 2.0 速率、時脈、主時序、電壓與 CRC 校驗提示）與目前執行設定（SMBIOS 速率與 AMD UMC 即時時序）。
  - **硬碟與 SMART 健康**：即時顯示整碟使用時間、讀寫速度與平均回應時間；背景經 `UDisks2` 唯讀輪詢 NVMe / ATA SMART 健康狀態、剩餘壽命、溫度與屬性（支援十進位 / 十六進位切換）。
  - **網路與多顯示卡**：依介面卡逐一顯示吞吐量實虛雙線圖、連線類型、連線速度、IPv4/IPv6 與實體位址一鍵複製；依顯示卡逐張顯示多引擎使用率（格線 / 焦點 / 清單配置與可調分隔條）、專用／共用 GPU 記憶體、頻率／電壓／溫度／風扇／功耗、Vulkan 規格與 PCIe 連線；支援 1 / 2 / 5 秒取樣間隔與暫停重新整理，並獨立記憶各裝置概覽 / 詳情分頁。
- **服務、開機啟動與網路連線**：統一管理 `systemd` 系統級與使用者級服務（啟動／停止／重新啟動／啟動類型／篩選／置頂與備註）、XDG 自動啟動目錄／使用者指令碼／計時器／cron `@reboot` 啟動項目，以及 TCP/UDP 即時連線（依應用程式與清單檢視、共用隱藏規則、中斷連線與結束處理程序）。
- **元件、系統匣與閾值警示**：內建系統匣常駐、桌面監控浮窗、可自適應工作列懸浮與面板明暗的工作列監控條（含游標懸停硬體詳情卡片），支援 16 項指標的偏高／嚴重閾值警示變色。
- **語言與外觀自訂**：支援跟隨系統及 13 種介面語言執行期即時切換（简体中文、繁體中文、English、Español、Deutsch、日本語、한국어、Français、Русский、Türkçe、Português (Brasil)、עברית、Українська）；支援跟隨系統（XDG Desktop Portal）/ 淺色 / 深色佈景主題、頂部與側邊可收合導覽列、80%–150% 整體介面縮放、11–20 px 按比例字型大小、自訂介面字型與等寬字型，以及設定頁跨分區即時搜尋。
- **啟動與權限管理**：支援登入時靜默啟動與預設頁面設定；主介面一律以標準使用者執行，支援依需求安裝沙盒化 `argus-privileged` 特權服務（未安裝時透明退回 `pkexec`）、執行期核心感測器開關（含 `argus_memory` DKMS 模組偵測與安裝／解除安裝），以及無需 root 適配 GNOME / KDE Plasma / XFCE / Cinnamon 的 `Ctrl+Shift+Esc` 快速鍵取代。

<a id="system-requirements"></a>

## 💻 系統需求

- **作業系統**：Linux（`x86_64` 與 `arm64`，已在 Debian 13 與 Ubuntu 24.04 驗證）
- **圖形**：支援 Vulkan 的 X11 / Wayland 圖形工作階段與驅動程式
- **原始碼建置相依套件**：Rust 1.100.0 及以上、C 編譯器、`pkg-config`，以及 `libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libxcb1-dev`、`libfreetype-dev`、`libwayland-dev`

<a id="build-from-source"></a>

## 🔧 安裝與建置

### 安裝發行套件

可自 [GitHub Releases](https://github.com/davinyue/argus-linux/releases) 下載對應架構（`amd64` / `arm64`）的 `.deb` 套件或可攜式 `.tar.gz` 壓縮檔：

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### 從原始碼建置與打包

在支援 Vulkan 的圖形工作階段中，從存放庫根目錄執行：

```bash
cargo run --locked -p argus-linux
```

建置 Release 版本與本機打包（`.deb` 與可攜式 `.tar.gz`）：

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### 選用唯讀擷取與特權服務

- **統一特權服務（建議）**：可在**設定 → 權限**中依需求授權安裝 `argus-privileged.socket`，以最小權限沙盒方式統一承接 CPU RAPL 唯讀功耗擷取與系統管理操作；未安裝時依需求透過 `pkexec` 授權，主介面一律以標準使用者執行。
- **開發／無 systemd 環境備援**：可在一般終端預先快取 `sudo` 憑證後以環境變數啟用唯讀擷取（請勿使用 `sudo` 啟動整個圖形程式）：

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

詳細擷取口徑、DKMS 記憶體模組（`crates/argus-linux/dkms`）、安全邊界與打包參數見 [Linux 建置與打包說明](../docs/development/build.md)（簡體中文）。

<a id="keyboard-shortcuts"></a>

## 🔑 快速鍵

| 操作 | 按鍵 |
| --- | --- |
| 在目前頁面開啟搜尋（處理程序 / 服務 / 開機啟動 / 連線 / 設定） | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 快速切換主要頁面（處理程序 / 效能 / 服務 / 開機啟動 / 連線 / 歷史紀錄） | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| 結束目前可見已選取的處理程序（處理程序頁） | <kbd>Delete</kbd> |
| 向輸入框貼上剪貼簿首行 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 清除目前輸入框內容 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 確認或送出目前輸入 | <kbd>Enter</kbd> |
| 關閉選單／彈窗，或清除搜尋詞並結束搜尋 | <kbd>Esc</kbd> |
| 全域喚醒 Argus（需在設定 → 權限中開啟） | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 權限與隱私

Argus Linux 版主介面一律以標準使用者權限執行，預設以唯讀方式於本機處理全部處理程序、硬體與感測器資料，不寫入硬體暫存器或記憶體 EEPROM；僅在使用者明確觸發系統管理或核心模組操作時，才透過受控特權服務或 `pkexec` 依需求授權。本程式不含使用行為遙測、廣告追蹤或自動當機回報，詳見[隱私權政策](../PRIVACY.md#简体中文)。

<a id="documentation"></a>

## 📚 文件

| 文件 | 內容概覽 |
| --- | --- |
| [Linux 建置與打包說明](../docs/development/build.md) | 建置相依套件、各檢視功能說明、RAPL/DKMS 權限邊界、`.deb`/`.tar.gz` 打包與發布流程（簡體中文） |
| [隱私權政策](../PRIVACY.md#简体中文) | 本機資料處理與權限說明 |
| [第三方元件聲明](../THIRD-PARTY-NOTICES.txt) | 全部第三方相依套件及其授權條款聲明 |

## 🙏 致謝

本存放庫基於以下開源專案建構：

| 專案 | 用途 |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | 原生桌面算繪與 Linux 圖形後端 |
| [serde_json](https://github.com/serde-rs/json) | 設定與多語言文案解析 |
| [Argus](https://github.com/Ray-lea/Argus) | 原專案架構、介面設計與多語言資源 |

## 📄 授權條款

Argus 是自由軟體，依據 [GNU Affero General Public License](../LICENSE) 第 3 版或任何更高版本（`AGPL-3.0-or-later`）發布。

<div align="center">
<br>
<sub>Argus · Linux 工作管理員 · © 2026 Argus contributors</sub>
</div>
