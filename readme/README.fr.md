<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logo d’Argus">

# Argus

**Un gestionnaire de tâches rapide, moderne et riche en informations pour Linux**

<!-- languages:start · node scripts/lang-bar.mjs -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-active-dark.svg"><img src="../docs/images/languages/fr-active-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Plateforme](https://img.shields.io/badge/Plateforme-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licence](https://img.shields.io/badge/Licence-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Fonctionnalités](#features) · [Configuration requise](#system-requirements) · [Compilation](#build-from-source) · [Raccourcis](#keyboard-shortcuts) · [Confidentialité](#privacy) · [Documentation](#documentation)

</div>

Argus pour Linux est conçu en Rust avec le backend natif GPUI pour Linux. Il lit directement les interfaces système (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) pour assurer une surveillance légère et en lecture seule des processus et du matériel.

<a id="features"></a>

## ✨ Fonctionnalités

- **Processus** : vues par application, arborescence et liste avec tri, recherche `Ctrl+F`, favoris, filtre mémoire et panneau de détails.
- **CPU** : courbes sur 60 s (vue globale, par cœur logique et temps noyau) ; détails par socket et cœur physique avec `cpuidle`, température et puissance Intel RAPL en option.
- **Mémoire et timings DDR4** : courbe d’utilisation, barre de répartition (utilisée, Zswap, dirty/writeback, veille, libre) et Slab ; détails avec filtre d’emplacements, profils SPD physiques (JEDEC / XMP 2.0, tension, alerte CRC) et configuration active (débit SMBIOS et timings AMD UMC).
- **Disques et SMART** : temps actif, débits lecture/écriture, temps de réponse moyen et données SMART NVMe / ATA en lecture seule via `UDisks2`.
- **Réseau et GPU** : débits réseau, charge, température et consommation GPU avec intervalles de 1 / 2 / 5 s.

<a id="system-requirements"></a>

## 💻 Configuration requise

- **Système** : Linux (x86_64, vérifié sur Debian 13)
- **Graphiques** : session graphique et pilote compatibles Vulkan
- **Compilation** : Rust 1.100.0 ou ultérieur, compilateur C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Compilation depuis les sources

Exécuter à la racine du dépôt dans une session graphique compatible Vulkan :

```bash
cargo run --locked -p argus-linux
```

Les options de lecture avancée (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` et le module DKMS intégré dans `crates/argus-linux/dkms`) sont documentées dans [Notes Linux](../docs/development/build.md#linux-实验版) (en chinois).

<a id="keyboard-shortcuts"></a>

## 🔑 Raccourcis clavier

| Action | Touches |
| --- | --- |
| Ouvrir la recherche de processus | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Coller la première ligne du presse-papiers | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Effacer la recherche | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Valider la saisie | <kbd>Enter</kbd> |
| Fermer le menu ou quitter la recherche | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Autorisations et confidentialité

Argus pour Linux fonctionne par défaut en utilisateur standard, localement et en lecture seule, sans télémétrie ni rapports automatiques. Voir la [politique de confidentialité](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentation

- [Notes Linux](../docs/development/build.md#linux-实验版) (en chinois)
- [Politique de confidentialité](../PRIVACY.md#english)
- [Mentions tierces](../THIRD-PARTY-NOTICES.txt)

## 🙏 Remerciements

Basé sur [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) et le projet [Argus](https://github.com/Ray-lea/Argus).

## 📄 Licence

Distribué sous licence [GNU Affero General Public License](../LICENSE), version 3 ou ultérieure (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Gestionnaire de tâches pour Linux · © 2026 Argus contributors</sub>
</div>
