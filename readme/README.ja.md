<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus ロゴ">

# Argus

**高速でモダンな、情報豊富な Linux タスク マネージャー**

<!-- languages:start · node scripts/lang-bar.mjs -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-active-dark.svg"><img src="../docs/images/languages/ja-active-light.svg" alt="日本語" height="32"></picture></a>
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

[![プラットフォーム](https://img.shields.io/badge/%E3%83%97%E3%83%A9%E3%83%83%E3%83%88%E3%83%95%E3%82%A9%E3%83%BC%E3%83%A0-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![ライセンス](https://img.shields.io/badge/%E3%83%A9%E3%82%A4%E3%82%BB%E3%83%B3%E3%82%B9-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[機能](#features) · [動作環境](#system-requirements) · [ソースからのビルド](#build-from-source) · [ショートカット](#keyboard-shortcuts) · [プライバシー](#privacy) · [ドキュメント](#documentation)

</div>

Linux 版 Argus は Rust と GPUI の Linux ネイティブ バックエンドで構築され、`/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` などの Linux インターフェースを直接読み取り、低負荷で読み取り専用のプロセス・ハードウェア監視を提供します。

<a id="features"></a>

## ✨ 機能

- **プロセス監視**：アプリ単位・プロセス ツリー・一覧の 3 表示、並び替え、`Ctrl+F` 検索、お気に入り固定、メモリ フィルター、詳細サイドバーに対応。
- **CPU 監視と詳細**：全体・論理コア別・カーネル時間の 60 秒グラフ、ソケット／物理コア別の利用率・周波数・`cpuidle`・温度および任意の Intel RAPL 電力表示。
- **メモリと DDR4 タイミング**：使用量グラフ、内訳バー（使用中・Zswap・Dirty/Writeback・スタンバイ・空き）、Slab 表示。詳細ではスロット絞り込みに対応し、物理 SPD（JEDEC / XMP 2.0 転送レート・クロック・タイミング・電圧・CRC 不一致バッジ）と現在の動作設定（SMBIOS 速度と AMD UMC タイミング）を分けて表示。
- **ディスクと SMART**：アクティブ時間、読み書き速度、平均応答時間、`UDisks2` 経由の読み取り専用 NVMe / ATA SMART 健康状態と属性表示。
- **ネットワークと GPU**：スループットおよび GPU 負荷・温度・電力の推移、1 / 2 / 5 秒更新間隔と一時停止に対応。

<a id="system-requirements"></a>

## 💻 動作環境

- **OS**：Linux（x86_64、Debian 13 で検証済み）
- **グラフィックス**：Vulkan 対応のグラフィカル セッションとドライバー
- **ビルド環境**：Rust 1.100.0 以降、C コンパイラ、`pkg-config`、`libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 ソースからのビルド

Vulkan 対応のグラフィカル セッションでリポジトリ ルートから実行します。

```bash
cargo run --locked -p argus-linux
```

任意の読み取り専用権限オプション（`ARGUS_RAPL_SUDO=1`、`ARGUS_MEMORY_SUDO=1`、および `crates/argus-linux/dkms` 内蔵モジュール）の詳細は [Linux 版ドキュメント](../docs/development/build.md#linux-实验版)（中国語）を参照してください。

<a id="keyboard-shortcuts"></a>

## 🔑 キーボード ショートカット

| 操作 | キー |
| --- | --- |
| プロセス検索を開く | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| クリップボード先頭行を貼り付け | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 検索語をクリア | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 検索入力を確定 | <kbd>Enter</kbd> |
| メニューを閉じる、または検索を終了 | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 権限とプライバシー

Linux 版 Argus は既定で一般ユーザー権限かつローカル読み取り専用で動作し、テレメトリ収集や自動クラッシュ報告は行いません。詳細は[プライバシーポリシー](../PRIVACY.md#english)をご覧ください。

<a id="documentation"></a>

## 📚 ドキュメント

- [Linux 版ドキュメント](../docs/development/build.md#linux-实验版)（中国語）
- [プライバシーポリシー](../PRIVACY.md#english)
- [サードパーティ ライセンス](../THIRD-PARTY-NOTICES.txt)

## 🙏 謝辞

[GPUI](https://www.gpui.rs/)、[serde_json](https://github.com/serde-rs/json)、および元の [Argus](https://github.com/Ray-lea/Argus) プロジェクトを基盤としています。

## 📄 ライセンス

[GNU Affero General Public License](../LICENSE) 第 3 版以降（`AGPL-3.0-or-later`）の下で公開されています。

<div align="center">
<br>
<sub>Argus · Linux 用タスク マネージャー · © 2026 Argus contributors</sub>
</div>
