<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logo d’Argus">

# Argus

**Un gestionnaire de tâches rapide, moderne et riche en informations pour Linux**

<!-- languages:start -->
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

[![Plateforme](https://img.shields.io/badge/Plateforme-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licence](https://img.shields.io/badge/Licence-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Aperçu](#screenshots) · [Fonctionnalités](#features) · [Configuration requise](#system-requirements) · [Installation et compilation](#build-from-source) · [Raccourcis](#keyboard-shortcuts) · [Autorisations et confidentialité](#privacy) · [Documentation](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Aperçu de l’interface principale d’Argus Linux" width="920">
</picture>

</div>

Argus pour Linux est conçu en Rust avec le backend natif de bureau GPUI. Il lit directement les interfaces natives Linux (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) afin d’offrir une surveillance des processus à faible surcharge, une analyse des performances matérielles, la gestion des services, des éléments de démarrage et des connexions, des widgets de bureau et de barre des tâches, ainsi qu’une personnalisation complète des langues et de l’apparence clair/sombre. Le nom du projet provient du géant aux cent yeux de la mythologie grecque, Argus Panoptès.

<a id="screenshots"></a>

## 📸 Aperçu

| Processus (Clair · Barre en haut) | Processus (Sombre · Barre latérale) |
| :---: | :---: |
| ![Interface Processus en thème clair](../docs/images/screenshots/processes-light.png) | ![Interface Processus en thème sombre avec barre latérale](../docs/images/screenshots/processes-dark-side.png) |

| Performances et matériel (Sombre · Vue CPU) | Zone de notification, widgets bureau/barre des tâches et seuils (Sombre) |
| :---: | :---: |
| ![Interface Performances en thème sombre](../docs/images/screenshots/performance-dark.png) | ![Interface Widgets et seuils en thème sombre](../docs/images/screenshots/components-dark.png) |

| Langue et apparence (Clair · 简体中文) | Langue et apparence (Sombre · Barre latérale · English) |
| :---: | :---: |
| ![Paramètres Langue et apparence en thème clair](../docs/images/screenshots/settings-appearance-light.png) | ![Paramètres Langue et apparence en thème sombre et anglais](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Fonctionnalités

- **Surveillance des processus** : trois vues (Par application, Arborescence et Liste) ; bandeau de synthèse des processus (Automatique / Toujours afficher / Masquer), regroupement par utilisateur (détection automatique des sessions multiples et déconnectées / Toujours regrouper / Ne pas regrouper), règles personnalisées de masquage des processus système partagées entre Processus et Connexions, option de pause du tri au survol, menu contextuel et confirmation avant de terminer un processus, alerte bornée de fuite de descripteurs ou de processus enfants, 4 badges natifs Linux à côté des noms (Droits Root, Suspendu / Zombie, Conteneur / Bac à sable, Service système / Noyau), épinglage en favori, colonne d’utilisation GPU par processus via DRM `fdinfo` et panneau de détails à droite.
- **Historique système et suivi des processus** : consultation dans le temps du CPU, de la mémoire, des disques, du réseau, du GPU, de la batterie et des indicateurs système, avec recherche de mesures, double axe et pistes multiples, navigation sur la chronologie, valeurs épinglées, statistiques par intervalle de processus, configuration des colonnes et badges historiques. L’historique est conservé localement par utilisateur pendant 24 heures.
- **Performances et détails matériels** :
  - **CPU** : courbes sur 60 secondes avec vue globale, vue par processeur logique et bascule du temps noyau ; détails regroupés par socket et cœur physique affichant l’utilisation, la fréquence, les états `cpuidle`, les capteurs thermiques et la puissance RAPL en lecture seule à la demande (package et cœurs).
  - **Mémoire et timings DDR4** : courbe d’utilisation, barre de répartition (utilisée, Zswap, dirty/writeback, veille, libre), Slab (`SReclaimable` / `SUnreclaim`) et mémoire validée ; page de détails avec filtre par emplacement distinguant les profils SPD physiques d’usine (débit JEDEC / XMP 2.0, horloge, timings primaires, tension et indicateur d’erreur CRC) de la configuration active (débit SMBIOS et timings AMD UMC en temps réel).
  - **Disques et état SMART** : affichage en temps réel du temps d’activité global du disque, des débits lecture/écriture et du temps de réponse moyen ; interrogation en lecture seule en arrière-plan via `UDisks2` de l’état SMART NVMe / ATA, de la durée de vie restante, de la température et des attributs (bascule décimal / hexadécimal).
  - **Réseau et multi-GPU** : graphique double courbe plein/pointillé du débit par carte réseau, type de connexion, vitesse de liaison et copie en un clic des adresses IPv4/IPv6 et MAC ; par carte graphique, utilisation multi-moteurs (dispositions grille / focus / liste et séparateur ajustable), mémoire GPU dédiée/partagée, fréquence/tension/température/ventilateur/puissance, spécifications Vulkan et liaison PCIe ; intervalles d’échantillonnage de 1 / 2 / 5 s avec mise en pause et mémorisation indépendante de l’onglet Aperçu / Détails par périphérique.
- **Services, démarrage et connexions réseau** : gestion unifiée des services `systemd` système et utilisateur (démarrer/arrêter/redémarrer/type de démarrage/filtrage/épinglage et notes), des répertoires de démarrage automatique XDG, scripts utilisateur, minuteurs et tâches cron `@reboot`, ainsi que des connexions TCP/UDP en temps réel (vues par application et liste, règles de masquage partagées, fermeture de connexion et arrêt de processus).
- **Widgets, zone de notification et alertes de seuil** : icône persistante dans la zone de notification, moniteur de bureau flottant et moniteur de barre des tâches s’adaptant automatiquement aux barres flottantes et à la teinte claire/sombre du panneau (avec cartes de détails matériels au survol), prenant en charge les couleurs d’alerte Élevé et Critique sur 16 indicateurs.
- **Langue et apparence** : option Suivre le système et changement instantané à chaud entre 13 langues d’interface (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська) ; thèmes Suivre le système (XDG Desktop Portal) / Clair / Sombre, barre de navigation supérieure ou latérale repliable, mise à l’échelle globale de 80 % à 150 %, taille de police proportionnelle de 11 à 20 px, polices d’interface et à chasse fixe personnalisées, ainsi que recherche instantanée transversale dans les paramètres.
- **Démarrage et gestion des autorisations** : lancement silencieux à l’ouverture de session et configuration de la page par défaut ; l’interface principale s’exécute toujours avec les droits d’utilisateur standard, prend en charge l’installation à la demande du service privilégié cloisonné `argus-privileged` (avec repli transparent sur `pkexec`), un commutateur à chaud des capteurs noyau (incluant la détection et l’installation/désinstallation du module DKMS `argus_memory`) et le remplacement sans droits root du raccourci `Ctrl+Shift+Esc` pour GNOME, KDE Plasma, XFCE et Cinnamon.

<a id="system-requirements"></a>

## 💻 Configuration requise

- **Système d’exploitation** : Linux (`x86_64` et `arm64`, vérifié sous Debian 13 et Ubuntu 24.04)
- **Graphiques** : session graphique X11 / Wayland et pilote compatibles Vulkan
- **Dépendances de compilation** : Rust 1.100.0 ou ultérieur, compilateur C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Installation et compilation

### Installer les paquets distribués

Téléchargez le paquet `.deb` ou l’archive portable `.tar.gz` correspondant à votre architecture (`amd64` / `arm64`) depuis [GitHub Releases](https://github.com/davinyue/argus-linux/releases) :

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Compiler depuis les sources et empaqueter

Exécutez depuis la racine du dépôt dans une session graphique compatible Vulkan :

```bash
cargo run --locked -p argus-linux
```

Compiler la version Release et créer les paquets locaux (`.deb` et `.tar.gz` portable) :

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Collecte en lecture seule optionnelle et service privilégié

- **Service privilégié unifié (recommandé)** : dans **Paramètres → Autorisations**, vous pouvez autoriser et installer `argus-privileged.socket` à la demande afin de gérer dans un bac à sable à privilèges minimaux la lecture de puissance CPU RAPL et les actions d’administration système ; s’il n’est pas installé, l’autorisation passe à la demande par `pkexec`, tandis que l’interface principale fonctionne toujours en utilisateur standard.
- **Solution de repli développement / sans systemd** : mettez en cache vos identifiants `sudo` dans un terminal standard puis activez la collecte en lecture seule via les variables d’environnement (ne lancez jamais l’interface graphique complète avec `sudo`) :

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Les détails sur la méthodologie de collecte, le module mémoire DKMS (`crates/argus-linux/dkms`), les limites de sécurité et les paramètres d’empaquetage figurent dans les [notes de compilation et d’empaquetage Linux](../docs/development/build.md) (en chinois).

<a id="keyboard-shortcuts"></a>

## 🔑 Raccourcis clavier

| Action | Touches |
| --- | --- |
| Ouvrir la recherche sur la page active (Processus / Services / Démarrage / Connexions / Paramètres) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Basculer rapidement entre les pages principales (Processus / Performances / Services / Démarrage / Connexions / Historique) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Terminer le processus visible actuellement sélectionné (page Processus) | <kbd>Delete</kbd> |
| Coller la première ligne du presse-papiers dans le champ de saisie | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Effacer le contenu du champ de saisie actif | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Valider ou soumettre la saisie active | <kbd>Enter</kbd> |
| Fermer le menu/la fenêtre contextuelle, ou effacer et quitter la recherche | <kbd>Esc</kbd> |
| Appeler Argus globalement (doit être activé dans Paramètres → Autorisations) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Autorisations et confidentialité

L’interface principale d’Argus pour Linux fonctionne toujours avec les droits d’utilisateur standard, traite par défaut toutes les données des processus, du matériel et des capteurs localement en lecture seule et n’écrit ni dans les registres matériels ni dans les EEPROM mémoire. Ce n’est que lorsque l’utilisateur déclenche explicitement une action d’administration système ou de module noyau qu’une autorisation est demandée à la demande via le service privilégié contrôlé ou `pkexec`. L’application ne contient aucune télémétrie d’usage, aucun suivi publicitaire ni rapport automatique de plantage ; voir la [politique de confidentialité](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentation

| Document | Aperçu du contenu |
| --- | --- |
| [Notes de compilation et d’empaquetage Linux](../docs/development/build.md) | Dépendances de compilation, présentation des vues, limites de privilèges RAPL/DKMS, empaquetage `.deb`/`.tar.gz` et publication (en chinois) |
| [Politique de confidentialité](../PRIVACY.md#english) | Traitement local des données et gestion des autorisations |
| [Mentions tierces](../THIRD-PARTY-NOTICES.txt) | Liste complète des dépendances tierces et de leurs licences |

## 🙏 Remerciements

Ce dépôt s’appuie sur les projets open source suivants :

| Projet | Rôle |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Rendu bureau natif et backend graphique Linux |
| [serde_json](https://github.com/serde-rs/json) | Analyse de la configuration et des textes multilingues |
| [Argus](https://github.com/Ray-lea/Argus) | Architecture du projet d’origine, design d’interface et ressources linguistiques |

## 📄 Licence

Argus est un logiciel libre publié sous licence [GNU Affero General Public License](../LICENSE), version 3 ou ultérieure (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Gestionnaire de tâches pour Linux · © 2026 Argus contributors</sub>
</div>
