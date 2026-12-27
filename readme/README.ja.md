<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus ロゴ">

# Argus

**高速でモダンな、情報豊富な Linux タスク マネージャー**

<!-- languages:start -->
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

[![プラットフォーム](https://img.shields.io/badge/%E3%83%97%E3%83%A9%E3%83%83%E3%83%88%E3%83%95%E3%82%A9%E3%83%BC%E3%83%A0-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![ライセンス](https://img.shields.io/badge/%E3%83%A9%E3%82%A4%E3%82%BB%E3%83%B3%E3%82%B9-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[スクリーンショット](#screenshots) · [機能](#features) · [動作環境](#system-requirements) · [インストールとビルド](#build-from-source) · [ショートカット](#keyboard-shortcuts) · [権限とプライバシー](#privacy) · [ドキュメント](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Argus Linux メイン画面プレビュー" width="920">
</picture>

</div>

Linux 版 Argus は Rust と GPUI ネイティブ デスクトップ バックエンドで構築され、`/proc`、`/sys`、`hwmon`、`udev`、`UDisks2` などの Linux ネイティブ インターフェースを直接読み取ることで、低負荷のプロセス監視、ハードウェア パフォーマンス分析、サービス／スタートアップ／接続管理、デスクトップ／タスクバー コンポーネント、そして充実した多言語・ライト／ダーク外観カスタマイズを提供します。プロジェクト名はギリシャ神話の百眼の巨人アルゴス（Argus Panoptes）に由来しています。

<a id="screenshots"></a>

## 📸 スクリーンショット

| プロセス監視（ライト · 上部ナビゲーション） | プロセス監視（ダーク · サイドナビゲーション） |
| :---: | :---: |
| ![プロセス監視ライト画面](../docs/images/screenshots/processes-light.png) | ![プロセス監視ダークサイドナビゲーション画面](../docs/images/screenshots/processes-dark-side.png) |

| パフォーマンスとハードウェア監視（ダーク · CPU 概要） | トレイ、デスクトップ／タスクバーモニターとしきい値（ダーク） |
| :---: | :---: |
| ![パフォーマンス監視ダーク画面](../docs/images/screenshots/performance-dark.png) | ![コンポーネントとしきい値ダーク画面](../docs/images/screenshots/components-dark.png) |

| 言語と外観設定（ライト · 簡体字中国語） | 言語と外観設定（ダーク · サイドナビゲーション · English） |
| :---: | :---: |
| ![言語と外観ライト設定画面](../docs/images/screenshots/settings-appearance-light.png) | ![言語と外観ダーク英語設定画面](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ 機能

- **プロセス監視**：アプリ別・プロセスツリー・リストの 3 表示に対応し、プロセス概要バー（自動 / 常に表示 / 非表示）、ユーザー別グループ化（複数ユーザーおよび切断されたセッションの自動検出 / 常にグループ化 / グループ化しない）、プロセス画面と接続画面で共有するカスタム システムプロセス非表示ルール、ホバー時に並べ替えを一時停止するトグル、右クリックメニューとプロセス終了前の確認、ハンドル／子プロセス リソースリーク警告、4 種類の Linux ネイティブ状態バッジ（Root 権限、一時停止 / ゾンビ、コンテナ / サンドボックス、システムサービス / カーネル）、お気に入り固定、DRM fdinfo プロセス別 GPU 使用率列、詳細サイドバーを備えています。
- **システム履歴とプロセス監視**：CPU、メモリ、ディスク、ネットワーク、GPU、バッテリー、システム指標を時系列で確認でき、計測値検索、2 軸・マルチトラック表示、タイムライン指定、計測値固定、プロセス期間統計、列設定、履歴プロセスバッジに対応しています。履歴はローカルのユーザー単位で保存され、24 時間保持されます。
- **パフォーマンスとハードウェア詳細**：
  - **CPU**：60 秒推移グラフで全体表示・論理プロセッサ表示・カーネル時間切り替えに対応。詳細ではソケットおよび物理コアごとにグループ化し、使用率、周波数、`cpuidle` アイドル状態、温度センサー、オンデマンド読み取り専用の RAPL パッケージ／コア消費電力を表示します。
  - **メモリと DDR4 タイミング**：メモリ使用量グラフ、内訳バー（使用中、Zswap、書き込み待ち、スタンバイ、空き）、Slab（`SReclaimable` / `SUnreclaim`）、コミット済みメモリを表示。詳細画面ではスロット別フィルターに対応し、工場出荷時の物理 SPD（JEDEC / XMP 2.0 転送レート、クロック、主要タイミング、電圧、CRC 整合性チェック表示）と現在の動作設定（SMBIOS 速度および AMD UMC リアルタイムタイミング）を区別して表示します。
  - **ディスクと SMART 健全性**：ディスク全体のアクティブ時間、読み書き速度、平均応答時間をリアルタイム表示。バックグラウンドで `UDisks2` 経由の読み取り専用ポーリングにより NVMe / ATA SMART 健全性、残存寿命、温度、属性（10 進 / 16 進切り替え対応）を取得します。
  - **ネットワークとマルチ GPU**：アダプターごとに実線・破線のスループットグラフ、接続種別、リンク速度、IPv4/IPv6 および MAC アドレスのワンクリックコピーを表示。GPU ごとにマルチエンジン使用率（グリッド / フォーカス / リスト配置と調整可能なスプリッター）、専用／共有 GPU メモリ、周波数／電圧／温度／ファン／消費電力、Vulkan 仕様、PCIe リンクを表示。1 / 2 / 5 秒の更新間隔と一時停止に対応し、デバイスごとの概要／詳細タブ選択を記憶します。
- **サービス、スタートアップ、ネットワーク接続**：`systemd` のシステムレベル／ユーザーレベルサービス（起動・停止・再起動・起動種別・フィルター・固定とメモ）、XDG 自動起動ディレクトリ／ユーザースクリプト／タイマー／cron `@reboot` エントリー、および TCP/UDP リアルタイム接続（アプリ別・リスト表示、共有非表示ルール、接続切断、プロセス終了）を一元管理できます。
- **コンポーネント、システムトレイ、しきい値アラート**：システムトレイ常駐、デスクトップモニター フローティングウィンドウ、タスクバーのフローティング状態と明暗コントラストに追従するタスクバーモニターバー（ホバー時のハードウェア詳細カード付き）を内蔵し、16 項目の指標について警告／重大しきい値による色分けアラートに対応しています。
- **言語と外観のカスタマイズ**：システムに従う設定と 13 種類の表示言語（简体中文、繁體中文、English、Español、Deutsch、日本語、한국어、Français、Русский、Türkçe、Português (Brasil)、עברית、Українська）の実行時即時切り替えに対応。システムに従う（XDG Desktop Portal）/ ライト / ダーク テーマ、上部と折りたたみ可能なサイド ナビゲーションバー、80%–150% の全体 UI スケール、11–20 px の比例フォントサイズ、カスタム UI フォント・等幅フォント、設定画面の横断リアルタイム検索をサポートします。
- **起動と権限管理**：ログイン時のバックグラウンド起動と起動時ページ設定に対応。メイン UI は常に標準ユーザー権限で動作し、サンドボックス化された `argus-privileged` 特権サービスのオンデマンド導入（未導入時は `pkexec` へ透過的にフォールバック）、実行時のカーネルセンサー切り替え（`argus_memory` DKMS モジュールの検出とインストール／アンインストールを含む）、および root 不要で GNOME / KDE Plasma / XFCE / Cinnamon に対応する `Ctrl+Shift+Esc` ショートカット置き換えを提供します。

<a id="system-requirements"></a>

## 💻 動作環境

- **OS**：Linux（`x86_64` および `arm64`、Debian 13 と Ubuntu 24.04 で検証済み）
- **グラフィックス**：Vulkan 対応の X11 / Wayland グラフィカル セッションとドライバー
- **ソースビルド依存パッケージ**：Rust 1.100.0 以降、C コンパイラ、`pkg-config`、`libfontconfig-dev`、`libxkbcommon-dev`、`libxkbcommon-x11-dev`、`libxcb1-dev`、`libfreetype-dev`、`libwayland-dev`

<a id="build-from-source"></a>

## 🔧 インストールとビルド

### リリースパッケージのインストール

[GitHub Releases](https://github.com/davinyue/argus-linux/releases) からお使いのアーキテクチャ（`amd64` / `arm64`）向けの `.deb` パッケージまたはポータブル `.tar.gz` アーカイブをダウンロードできます：

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### ソースからのビルドとパッケージ作成

Vulkan 対応のグラフィカル セッションでリポジトリ ルートから実行します：

```bash
cargo run --locked -p argus-linux
```

Release ビルドおよびローカル パッケージ作成（`.deb` とポータブル `.tar.gz`）：

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### 任意の読み取り専用収集と特権サービス

- **統合特権サービス（推奨）**：**設定 → 権限**からオンデマンドで認証し `argus-privileged.socket` をインストールすることで、最小権限サンドボックス内で CPU RAPL 読み取り専用電力収集とシステム管理操作を一括処理できます。未インストール時はオンデマンドで `pkexec` 認証を行い、メイン UI は常に標準ユーザーとして動作します。
- **開発／非 systemd 環境向けフォールバック**：通常端末で `sudo` 認証をキャッシュしたうえで環境変数を指定して読み取り専用収集を有効化できます（GUI 本体を `sudo` で起動しないでください）：

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

詳細な収集仕様、DKMS メモリモジュール（`crates/argus-linux/dkms`）、セキュリティ境界、パッケージ作成オプションについては [Linux ビルド・パッケージ手順書](../docs/development/build.md)（中国語）を参照してください。

<a id="keyboard-shortcuts"></a>

## 🔑 キーボード ショートカット

| 操作 | キー |
| --- | --- |
| 現在の画面で検索を開く（プロセス / サービス / スタートアップ / 接続 / 設定） | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 主要画面を素早く切り替える（プロセス / パフォーマンス / サービス / スタートアップ / 接続 / 履歴） | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| 表示中の選択済みプロセスを終了（プロセス画面） | <kbd>Delete</kbd> |
| クリップボードの先頭行を入力欄へ貼り付け | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 現在の入力欄の内容をクリア | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 現在の入力を確定または送信 | <kbd>Enter</kbd> |
| メニュー／ダイアログを閉じる、または検索語をクリアして検索を終了 | <kbd>Esc</kbd> |
| グローバルで Argus を呼び出す（設定 → 権限で有効化が必要） | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 権限とプライバシー

Linux 版 Argus のメイン UI は常に標準ユーザー権限で動作し、既定ではすべてのプロセス・ハードウェア・センサーデータをローカルで読み取り専用処理し、ハードウェア レジスタやメモリ EEPROM への書き込みは行いません。特権サービスまたは `pkexec` による認証は、ユーザーが明示的にシステム管理やカーネルモジュール操作を実行した場合にのみオンデマンドで要求されます。使用状況テレメトリ、広告トラッキング、自動クラッシュ報告は含まれません。詳細は[プライバシーポリシー](../PRIVACY.md#english)をご覧ください。

<a id="documentation"></a>

## 📚 ドキュメント

| ドキュメント | 概要 |
| --- | --- |
| [Linux ビルド・パッケージ手順書](../docs/development/build.md) | ビルド依存関係、各画面の機能説明、RAPL/DKMS の権限境界、`.deb`/`.tar.gz` パッケージ作成とリリース手順（中国語） |
| [プライバシーポリシー](../PRIVACY.md#english) | ローカルデータ処理と権限に関する説明 |
| [サードパーティ ライセンス](../THIRD-PARTY-NOTICES.txt) | すべてのサードパーティ依存関係とそのライセンス表記 |

## 🙏 謝辞

以下のオープンソースプロジェクトを基盤として構築されています：

| プロジェクト | 用途 |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | ネイティブ デスクトップ描画と Linux グラフィックス バックエンド |
| [serde_json](https://github.com/serde-rs/json) | 設定および多言語リソースの解析 |
| [Argus](https://github.com/Ray-lea/Argus) | オリジナルの設計、UI デザイン、多言語リソース |

## 📄 ライセンス

Argus はフリーソフトウェアであり、[GNU Affero General Public License](../LICENSE) 第 3 版以降（`AGPL-3.0-or-later`）の下で公開されています。

<div align="center">
<br>
<sub>Argus · Linux 用タスク マネージャー · © 2026 Argus contributors</sub>
</div>
