<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus-Logo">

# Argus

**Ein schneller, moderner und informativer Task-Manager für Linux**

<!-- languages:start · node scripts/lang-bar.mjs -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-active-dark.svg"><img src="../docs/images/languages/de-active-light.svg" alt="Deutsch" height="32"></picture></a>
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

[![Plattform](https://img.shields.io/badge/Plattform-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Lizenz](https://img.shields.io/badge/Lizenz-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funktionen](#features) · [Systemanforderungen](#system-requirements) · [Aus dem Quellcode bauen](#build-from-source) · [Tastenkombinationen](#keyboard-shortcuts) · [Datenschutz](#privacy) · [Dokumentation](#documentation)

</div>

Argus für Linux basiert auf Rust und dem nativen GPUI-Linux-Backend und liest Linux-Schnittstellen (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) direkt aus, um eine schlanke, schreibgeschützte Prozess- und Leistungsüberwachung bereitzustellen.

<a id="features"></a>

## ✨ Funktionen

- **Prozessüberwachung**: Ansichten nach Anwendung, Prozessbaum und Liste mit Sortierung, `Ctrl+F`-Suche, Favoriten, Speicherfilter und Detailansicht.
- **CPU-Leistung und Details**: 60-Sekunden-Verlauf für Gesamt-, Einzelkern- und Kernelzeit; Detailansicht nach Sockel und physischem Kern inklusive `cpuidle`, Temperatur und optionaler Intel-RAPL-Leistung.
- **Speicher und DDR4-Timings**: Verlaufsdiagramm, Speicheraufteilung (Belegt, Zswap, Dirty/Writeback, Standby, Frei) und Slab; Detailansicht mit Steckplatzfilter, physischen SPD-Profilen (JEDEC / XMP 2.0, Spannung, CRC-Hinweis) und aktiver Konfiguration (SMBIOS-Rate und AMD-UMC-Timings).
- **Datenträger und SMART**: Aktivitätszeit, Lese-/Schreibraten, Antwortzeit sowie schreibgeschützte NVMe-/ATA-SMART-Daten über `UDisks2`.
- **Netzwerk und GPU**: Durchsatz, GPU-Auslastung, Temperatur und Leistung mit 1 / 2 / 5 s Intervall.

<a id="system-requirements"></a>

## 💻 Systemanforderungen

- **Betriebssystem**: Linux (x86_64, getestet unter Debian 13)
- **Grafik**: Vulkan-fähige grafische Sitzung und Treiber
- **Build-Umgebung**: Rust 1.100.0 oder neuer, C-Compiler, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Aus dem Quellcode bauen

Im Stammverzeichnis des Repositorys in einer Vulkan-fähigen grafischen Sitzung ausführen:

```bash
cargo run --locked -p argus-linux
```

Hinweise zu optionaler schreibgeschützter Erfassung (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` und integriertem DKMS-Modul unter `crates/argus-linux/dkms`) finden sich unter [Linux-Build-Hinweise](../docs/development/build.md#linux-实验版) (auf Chinesisch).

<a id="keyboard-shortcuts"></a>

## 🔑 Tastenkombinationen

| Aktion | Tasten |
| --- | --- |
| Prozesssuche öffnen | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Erste Zeile aus Zwischenablage einfügen | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Suchbegriff leeren | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Sucheingabe abschließen | <kbd>Enter</kbd> |
| Menü schließen oder Suche leeren und beenden | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Berechtigungen und Datenschutz

Argus für Linux läuft standardmäßig mit normalen Benutzerrechten, arbeitet rein lokal im Nur-Lese-Modus und enthält keine Telemetrie oder automatische Absturzberichte. Siehe [Datenschutzerklärung](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Dokumentation

- [Linux-Build-Hinweise](../docs/development/build.md#linux-实验版) (auf Chinesisch)
- [Datenschutzerklärung](../PRIVACY.md#english)
- [Hinweise zu Drittanbieterkomponenten](../THIRD-PARTY-NOTICES.txt)

## 🙏 Danksagungen

Aufgebaut auf [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) und dem ursprünglichen [Argus](https://github.com/Ray-lea/Argus)-Projekt.

## 📄 Lizenz

Veröffentlicht unter der [GNU Affero General Public License](../LICENSE), Version 3 oder neuer (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Task-Manager für Linux · © 2026 Argus contributors</sub>
</div>
