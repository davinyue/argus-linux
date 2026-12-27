<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus-Logo">

# Argus

**Ein schneller, moderner und informativer Task-Manager für Linux**

<!-- languages:start -->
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

[![Plattform](https://img.shields.io/badge/Plattform-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Lizenz](https://img.shields.io/badge/Lizenz-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Vorschau](#screenshots) · [Funktionen](#features) · [Systemanforderungen](#system-requirements) · [Installation & Build](#build-from-source) · [Tastenkombinationen](#keyboard-shortcuts) · [Berechtigungen & Datenschutz](#privacy) · [Dokumentation](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Vorschau der Hauptoberfläche von Argus Linux" width="920">
</picture>

</div>

Argus für Linux basiert auf Rust und dem nativen GPUI-Desktop-Backend. Es liest native Linux-Schnittstellen (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) direkt aus und bietet eine ressourcenschonende Prozessüberwachung, Hardware-Leistungsanalyse, Verwaltung von Diensten, Autostart-Einträgen und Netzwerkverbindungen, Desktop- und Taskleisten-Widgets sowie umfassende Sprach- und Erscheinungsbild-Anpassungen. Der Projektname geht auf den hundertäugigen Riesen Argus Panoptes aus der griechischen Mythologie zurück.

<a id="screenshots"></a>

## 📸 Vorschau

| Prozessüberwachung (Hell · Navigation oben) | Prozessüberwachung (Dunkel · Navigation seitlich) |
| :---: | :---: |
| ![Prozessüberwachung im hellen Design](../docs/images/screenshots/processes-light.png) | ![Prozessüberwachung im dunklen Design mit seitlicher Navigation](../docs/images/screenshots/processes-dark-side.png) |

| Leistung & Hardware (Dunkel · CPU-Übersicht) | Infobereich, Desktop-/Taskleisten-Monitor & Schwellenwerte (Dunkel) |
| :---: | :---: |
| ![Leistungsüberwachung im dunklen Design](../docs/images/screenshots/performance-dark.png) | ![Widgets und Schwellenwerte im dunklen Design](../docs/images/screenshots/components-dark.png) |

| Sprache & Erscheinungsbild (Hell · 简体中文) | Sprache & Erscheinungsbild (Dunkel · Navigation seitlich · English) |
| :---: | :---: |
| ![Einstellungen für Sprache und Erscheinungsbild im hellen Design](../docs/images/screenshots/settings-appearance-light.png) | ![Einstellungen für Sprache und Erscheinungsbild im dunklen Design auf Englisch](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Funktionen

- **Prozessüberwachung**: Drei Ansichten (Nach Apps, Prozessbaum, Liste); Prozess-Übersichtsleiste (Automatisch / Immer anzeigen / Ausblenden), Gruppierung nach Benutzer (automatische Erkennung mehrerer Benutzer und getrennter Sitzungen / Immer gruppieren / Nicht gruppieren), zwischen Prozessen und Verbindungen geteilte Ausblendregeln für Systemprozesse, Umschalter „Sortierung beim Zeigen pausieren“, Kontextmenü und Bestätigung vor dem Beenden von Prozessen, Warnung bei begrenzten Handle-/Kindprozess-Lecks, 4 native Linux-Namenskennzeichnungen (Root-Rechte, Angehalten / Zombie, Container / Sandbox, Systemdienst / Kernel), Favoriten-Anheftung, Prozess-GPU-Spalte via DRM `fdinfo` sowie Detail-Seitenleiste rechts.
- **Systemverlauf & Prozessbeobachtung**: Zeitlicher Verlauf für CPU, Arbeitsspeicher, Datenträger, Netzwerk, GPU, Akku und Systemmetriken mit Messwertsuche, Doppelachse und mehreren Spuren, Zeitleisten-Navigation, fixierten Messwerten, Prozess-Intervallstatistiken, Spaltenkonfiguration und historischen Prozesskennzeichnungen. Der Verlauf wird lokal pro Benutzer gespeichert und 24 Stunden lang aufbewahrt.
- **Leistung & Hardware-Details**:
  - **CPU**: 60-Sekunden-Verlaufsdiagramme mit Gesamtansicht, Ansicht pro logischem Prozessor und Kernelzeit-Umschaltung; Detailansicht nach Sockel und physischem Kern inklusive Auslastung, Taktfrequenz, `cpuidle`-Zuständen, Temperatursensoren und optionaler schreibgeschützter RAPL-Paket-/Kernleistung.
  - **Arbeitsspeicher & DDR4-Timings**: Verlaufsdiagramm, Aufteilungsleiste (Belegt, Zswap, Dirty/Writeback, Standby, Frei), Slab (`SReclaimable` / `SUnreclaim`) und zugesicherter Speicher; Detailansicht mit Steckplatzfilter, die werksseitige physische SPD-Profile (JEDEC / XMP 2.0 Rate, Takt, Primär-Timings, Spannung und CRC-Prüfhinweis) von der aktiven Konfiguration (SMBIOS-Rate und AMD-UMC-Echtzeit-Timings) trennt.
  - **Datenträger & SMART-Status**: Echtzeit-Anzeige von aktiver Zeit, Lese-/Schreibraten und mittlerer Antwortzeit; schreibgeschütztes Hintergrund-Polling von NVMe-/ATA-SMART-Zustand, verbleibender Lebensdauer, Temperatur und Attributen über `UDisks2` (Dezimal-/Hex-Umschaltung).
  - **Netzwerk & Multi-GPU**: Pro Adapter durchgezogene/gestrichelte Durchsatzkurve, Verbindungstyp, Verbindungsrate sowie Ein-Klick-Kopie für IPv4/IPv6 und MAC-Adresse; pro GPU Multi-Engine-Auslastung (Raster-, Fokus- und Listenlayout mit verstellbarem Teiler), dedizierter/gemeinsamer GPU-Speicher, Takt/Spannung/Temperatur/Lüfter/Leistung, Vulkan-Spezifikationen und PCIe-Link; Abtastintervalle von 1 / 2 / 5 s mit Pause-Funktion sowie Speicherung des jeweiligen Übersichts-/Detail-Tabs pro Gerät.
- **Dienste, Autostart & Netzwerkverbindungen**: Einheitliche Verwaltung von `systemd`-System- und Benutzerdiensten (Start/Stopp/Neustart/Starttyp/Filterung/Anheften & Notizen), XDG-Autostart-Verzeichnissen, Benutzerskripten, Timern und Cron-`@reboot`-Einträgen sowie Live-TCP/UDP-Verbindungen (Ansicht nach App und Liste, geteilte Ausblendregeln, Verbindung trennen und Prozess beenden).
- **Widgets, Infobereich & Schwellenwerte**: Integriertes Symbol im Infobereich, schwebender Desktop-Monitor und ein Taskleisten-Monitor, der sich automatisch an schwebende Taskleisten und helle/dunkle Panel-Farbtöne anpasst (inklusive Hardware-Detailkarten beim Zeigen), mit Warnfarben für die Schwellenwerte „Erhöht“ und „Kritisch“ über 16 Messwerte.
- **Sprache & Erscheinungsbild**: Sofortiger Sprachwechsel zur Laufzeit zwischen Systemstandard und 13 Oberflächensprachen (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); Design nach Systemstandard (XDG Desktop Portal) / Hell / Dunkel, einklappbare Navigationsleiste oben oder seitlich, 80 %–150 % Oberflächenskalierung, 11–20 px proportionale Schriftgröße, benutzerdefinierte Oberflächen- und Monospace-Schrift sowie bereichsübergreifende Live-Suche in den Einstellungen.
- **Autostart & Berechtigungsverwaltung**: Lautloser Start bei Anmeldung und konfigurierbare Startseite; die Hauptoberfläche läuft stets mit Standard-Benutzerrechten, unterstützt die bedarfsgesteuerte Installation des gesandboxten privilegierten Dienstes `argus-privileged` (mit transparentem Fallback auf `pkexec`), einen Laufzeit-Schalter für Kernelsensoren (inklusive Erkennung und Installation/Deinstallation des DKMS-Moduls `argus_memory`) sowie die rootlose Einrichtung von `Ctrl+Shift+Esc` für GNOME, KDE Plasma, XFCE und Cinnamon.

<a id="system-requirements"></a>

## 💻 Systemanforderungen

- **Betriebssystem**: Linux (`x86_64` und `arm64`, verifiziert unter Debian 13 und Ubuntu 24.04)
- **Grafik**: Vulkan-fähige X11-/Wayland-Grafiksitzung und Treiber
- **Build-Abhängigkeiten**: Rust 1.100.0 oder neuer, C-Compiler, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Installation & Build

### Release-Pakete installieren

Passende `.deb`-Pakete oder portable `.tar.gz`-Archive (`amd64` / `arm64`) stehen unter [GitHub Releases](https://github.com/davinyue/argus-linux/releases) zum Download bereit:

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Aus dem Quellcode bauen & paketieren

Im Stammverzeichnis des Repositorys in einer Vulkan-fähigen grafischen Sitzung ausführen:

```bash
cargo run --locked -p argus-linux
```

Release-Build und lokale Paketierung (`.deb` und portables `.tar.gz`):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Optionale schreibgeschützte Erfassung & privilegierter Dienst

- **Einheitlicher privilegierter Dienst (empfohlen)**: Unter **Einstellungen → Berechtigungen** lässt sich bei Bedarf `argus-privileged.socket` autorisieren und installieren, um schreibgeschützte CPU-RAPL-Leistungsmessungen und Systemverwaltungsaktionen in einer Minimal-Sandbox abzuwickeln; ohne Installation erfolgt die Autorisierung bei Bedarf über `pkexec`, während die Hauptoberfläche stets mit Standardrechten läuft.
- **Fallback für Entwicklung / Umgebungen ohne systemd**: Nach Zwischenspeicherung der `sudo`-Anmeldedaten im normalen Terminal lässt sich die schreibgeschützte Erfassung per Umgebungsvariable aktivieren (die grafische Oberfläche niemals direkt mit `sudo` starten):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Details zu Erfassungsmethodik, DKMS-Speichermodul (`crates/argus-linux/dkms`), Sicherheitsgrenzen und Paketparametern finden sich in den [Linux-Build- und Paketierungshinweisen](../docs/development/build.md) (auf Chinesisch).

<a id="keyboard-shortcuts"></a>

## 🔑 Tastenkombinationen

| Aktion | Tasten |
| --- | --- |
| Suche auf der aktuellen Seite öffnen (Prozesse / Dienste / Autostart / Verbindungen / Einstellungen) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Schnell zwischen Hauptseiten wechseln (Prozesse / Leistung / Dienste / Autostart / Verbindungen / Verlauf) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Aktuell sichtbaren ausgewählten Prozess beenden (Prozessseite) | <kbd>Delete</kbd> |
| Erste Zeile aus Zwischenablage in Eingabefeld einfügen | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Aktuelles Eingabefeld leeren | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Eingabe bestätigen oder absenden | <kbd>Enter</kbd> |
| Menü/Dialog schließen oder Suche leeren und beenden | <kbd>Esc</kbd> |
| Argus global aufrufen (Aktivierung unter Einstellungen → Berechtigungen erforderlich) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Berechtigungen und Datenschutz

Die Hauptoberfläche von Argus für Linux läuft stets mit Standard-Benutzerrechten, verarbeitet sämtliche Prozess-, Hardware- und Sensordaten standardmäßig lokal im Nur-Lese-Modus und schreibt weder in Hardware-Register noch in Speicher-EEPROMs. Nur wenn Benutzer ausdrücklich Systemverwaltungs- oder Kernelmodul-Aktionen auslösen, wird eine Autorisierung über den kontrollierten privilegierten Dienst oder `pkexec` angefordert. Die Anwendung enthält keinerlei Nutzungstelemetrie, Werbe-Tracking oder automatische Absturzberichte; siehe [Datenschutzerklärung](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Dokumentation

| Dokument | Inhaltsübersicht |
| --- | --- |
| [Linux-Build- und Paketierungshinweise](../docs/development/build.md) | Build-Abhängigkeiten, Funktionsübersicht der Ansichten, RAPL-/DKMS-Berechtigungsgrenzen, `.deb`/`.tar.gz`-Paketierung & Release-Ablauf (auf Chinesisch) |
| [Datenschutzerklärung](../PRIVACY.md#english) | Hinweise zu lokaler Datenverarbeitung und Berechtigungen |
| [Hinweise zu Drittanbieterkomponenten](../THIRD-PARTY-NOTICES.txt) | Alle Drittanbieter-Abhängigkeiten und deren Lizenzhinweise |

## 🙏 Danksagungen

Dieses Repository baut auf folgenden Open-Source-Projekten auf:

| Projekt | Zweck |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Natives Desktop-Rendering und Linux-Grafik-Backend |
| [serde_json](https://github.com/serde-rs/json) | Verarbeitung von Konfigurationen und mehrsprachigen Texten |
| [Argus](https://github.com/Ray-lea/Argus) | Ursprüngliche Projektarchitektur, UI-Design und Sprachressourcen |

## 📄 Lizenz

Argus ist freie Software und wird unter der [GNU Affero General Public License](../LICENSE), Version 3 oder neuer (`AGPL-3.0-or-later`), veröffentlicht.

<div align="center">
<br>
<sub>Argus · Task-Manager für Linux · © 2026 Argus contributors</sub>
</div>
