<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus 標誌">

# Argus

**快速、現代、資訊豐富的 Linux 工作管理員**

<!-- languages:start · node scripts/lang-bar.mjs -->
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

[![平台](https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![授權條款](https://img.shields.io/badge/%E6%8E%88%E6%AC%8A%E6%A2%9D%E6%AC%BE-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[功能](#features) · [系統需求](#system-requirements) · [從原始碼建置](#build-from-source) · [快速鍵](#keyboard-shortcuts) · [權限與隱私](#privacy) · [文件](#documentation)

</div>

Argus Linux 版採用 Rust 與 GPUI 原生桌面後端建構，直接讀取 `/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` 等 Linux 原生介面，提供低負擔、唯讀的處理程序監控與硬體效能檢視。

<a id="features"></a>

## ✨ 功能

- **處理程序監控**：支援應用程式分組、處理程序樹與清單三種檢視，提供欄排序、指標停駐鎖定列序、`Ctrl+F` 搜尋（名稱、PID、路徑與服務）、星標置頂、依記憶體駐留篩選與右側詳情面板。
- **CPU 效能與詳情**：60 秒趨勢曲線支援整體、多核邏輯處理器與核心時間切換；詳情依插槽與實體核心分組，顯示使用率、頻率、`cpuidle` 狀態、溫度與選用 Intel RAPL 功耗。
- **記憶體監控與 DDR4 時序**：顯示使用量曲線、記憶體組成條（使用中、Zswap、待寫回、備用、空閒）、Slab 與已提交記憶體；詳情頁支援依插槽篩選（已安裝 / 全部），區分出廠實體 SPD（JEDEC / XMP 2.0 速率、時脈、主時序、電壓與基礎區 CRC 警示）與目前執行設定（SMBIOS 速率及 AMD UMC 通道即時時序）。
- **磁碟速率與 SMART 健康**：即時顯示整碟活動時間、讀寫速率與平均回應時間；背景經 `UDisks2` 唯讀輪詢 NVMe / ATA SMART 健康狀態、剩餘壽命、溫度與屬性。
- **網路與 GPU 概況**：彙整非迴環介面吞吐量與 GPU 負載、溫度、功耗趨勢，支援 1 / 2 / 5 秒取樣間隔與暫停重新整理。

<a id="system-requirements"></a>

## 💻 系統需求

- **作業系統**：Linux（x86_64，已在 Debian 13 驗證）
- **圖形**：支援 Vulkan 的圖形工作階段與驅動程式
- **建置環境**：Rust 1.100.0 及以上、C 編譯器、`pkg-config`，以及 `libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 從原始碼建置

在支援 Vulkan 的圖形工作階段中，從存放庫根目錄執行：

```bash
cargo run --locked -p argus-linux
```

選用唯讀權限選項（RAPL 功耗 `ARGUS_RAPL_SUDO=1`、DDR4 SPD / AMD UMC 內建唯讀 DKMS 模組或 `ARGUS_MEMORY_SUDO=1`）見 [Linux 實驗版](../docs/development/build.md#linux-实验版)（簡體中文）。

<a id="keyboard-shortcuts"></a>

## 🔑 快速鍵

| 操作 | 按鍵 |
| --- | --- |
| 開啟處理程序搜尋 | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 貼上剪貼簿首行至搜尋欄 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 清除目前搜尋詞 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 完成搜尋輸入 | <kbd>Enter</kbd> |
| 關閉選單，或清除搜尋詞並結束搜尋 | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 權限與隱私

Argus Linux 版預設以一般使用者權限執行，僅在本地唯讀擷取系統與硬體資訊，不寫入硬體暫存器或記憶體 EEPROM，不含遙測、廣告追蹤與自動當機回報。詳見[隱私權政策](../PRIVACY.md#简体中文)。

<a id="documentation"></a>

## 📚 文件

- [Linux 實驗版](../docs/development/build.md#linux-实验版)（簡體中文）
- [隱私權政策](../PRIVACY.md#简体中文)
- [第三方元件聲明](../THIRD-PARTY-NOTICES.txt)

## 🙏 致謝

本存放庫建構於 [GPUI](https://www.gpui.rs/)、[serde_json](https://github.com/serde-rs/json) 與原始 [Argus](https://github.com/Ray-lea/Argus) 專案之上。

## 📄 授權條款

依據 [GNU Affero General Public License](../LICENSE) 第 3 版或任何更高版本（`AGPL-3.0-or-later`）發布。

<div align="center">
<br>
<sub>Argus · Linux 工作管理員 · © 2026 Argus contributors</sub>
</div>
