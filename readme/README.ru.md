<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Логотип Argus">

# Argus

**Быстрый, современный и информативный диспетчер задач для Linux**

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
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-active-dark.svg"><img src="../docs/images/languages/ru-active-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Платформа](https://img.shields.io/badge/%D0%9F%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Лицензия](https://img.shields.io/badge/%D0%9B%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Возможности](#features) · [Системные требования](#system-requirements) · [Сборка из исходников](#build-from-source) · [Клавиши](#keyboard-shortcuts) · [Конфиденциальность](#privacy) · [Документация](#documentation)

</div>

Argus для Linux написан на Rust с использованием нативного бэкенда GPUI для Linux и напрямую читает системные интерфейсы (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`), обеспечивая лёгкий мониторинг процессов и оборудования в режиме чтения.

<a id="features"></a>

## ✨ Возможности

- **Мониторинг процессов**: группировка по приложениям, дерево процессов и список; сортировка, поиск `Ctrl+F`, избранное, фильтр по памяти и боковая панель деталей.
- **CPU**: графики за 60 с (общий, по логическим ядрам, время ядра); подробности по сокетам и физическим ядрам, `cpuidle`, температура и опциональная мощность Intel RAPL.
- **Память и тайминги DDR4**: график использования, полоса состава (занято, Zswap, dirty/writeback, ожидание, свободно), Slab; фильтр слотов, физические профили SPD (JEDEC / XMP 2.0, напряжение, предупреждение CRC) и текущий режим работы (SMBIOS и тайминги AMD UMC).
- **Диски и SMART**: время активности, скорости чтения/записи, среднее время отклика и данные NVMe / ATA SMART через `UDisks2`.
- **Сеть и GPU**: пропускная способность, загрузка, температура и энергопотребление GPU с интервалом 1 / 2 / 5 с.

<a id="system-requirements"></a>

## 💻 Системные требования

- **Операционная система**: Linux (x86_64, проверено на Debian 13)
- **Графика**: графическая сессия и драйвер с поддержкой Vulkan
- **Сборка**: Rust 1.100.0 или новее, компилятор C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Сборка из исходников

Выполнить из корня репозитория в графической сессии с поддержкой Vulkan:

```bash
cargo run --locked -p argus-linux
```

Опциональные параметры чтения датчиков (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` и встроенный DKMS-модуль `crates/argus-linux/dkms`) описаны в [заметках по Linux](../docs/development/build.md#linux-实验版) (на китайском).

<a id="keyboard-shortcuts"></a>

## 🔑 Сочетания клавиш

| Действие | Клавиши |
| --- | --- |
| Открыть поиск процессов | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Вставить первую строку из буфера | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Очистить строку поиска | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Завершить ввод поиска | <kbd>Enter</kbd> |
| Закрыть меню или выйти из поиска | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Права и конфиденциальность

Argus для Linux по умолчанию работает с правами обычного пользователя в локальном режиме только для чтения, без телеметрии и автоматических отчётов о сбоях. См. [политику конфиденциальности](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Документация

- [Заметки по Linux](../docs/development/build.md#linux-实验版) (на китайском)
- [Политика конфиденциальности](../PRIVACY.md#english)
- [Сторонние компоненты](../THIRD-PARTY-NOTICES.txt)

## 🙏 Благодарности

Создано на базе [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) и оригинального проекта [Argus](https://github.com/Ray-lea/Argus).

## 📄 Лицензия

Распространяется под лицензией [GNU Affero General Public License](../LICENSE) версии 3 или выше (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Диспетчер задач для Linux · © 2026 Argus contributors</sub>
</div>
