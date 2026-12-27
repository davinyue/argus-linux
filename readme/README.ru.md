<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Логотип Argus">

# Argus

**Быстрый, современный и информативный диспетчер задач для Linux**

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
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-active-dark.svg"><img src="../docs/images/languages/ru-active-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Платформа](https://img.shields.io/badge/%D0%9F%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Лицензия](https://img.shields.io/badge/%D0%9B%D0%B8%D1%86%D0%B5%D0%BD%D0%B7%D0%B8%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Скриншоты](#screenshots) · [Возможности](#features) · [Системные требования](#system-requirements) · [Установка и сборка](#build-from-source) · [Сочетания клавиш](#keyboard-shortcuts) · [Права и конфиденциальность](#privacy) · [Документация](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Главное окно Argus для Linux" width="920">
</picture>

</div>

Argus для Linux написан на Rust с использованием нативного настольного бэкенда GPUI и напрямую читает нативные интерфейсы Linux (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`), обеспечивая мониторинг процессов с минимальной нагрузкой, анализ производительности оборудования, управление службами, автозагрузкой и соединениями, виджеты для рабочего стола и панели задач, а также гибкую настройку языков и светлого/тёмного оформления. Проект назван в честь Аргуса Панопта — стоглазого великана из греческой мифологии.

<a id="screenshots"></a>

## 📸 Скриншоты

| Мониторинг процессов (светлая · верхняя панель) | Мониторинг процессов (тёмная · боковая панель) |
| :---: | :---: |
| ![Мониторинг процессов в светлой теме](../docs/images/screenshots/processes-light.png) | ![Мониторинг процессов в тёмной теме с боковой панелью](../docs/images/screenshots/processes-dark-side.png) |

| Производительность и оборудование (тёмная · обзор CPU) | Трей, виджеты рабочего стола/панели задач и пороги (тёмная) |
| :---: | :---: |
| ![Производительность и CPU в тёмной теме](../docs/images/screenshots/performance-dark.png) | ![Виджеты и пороги в тёмной теме](../docs/images/screenshots/components-dark.png) |

| Настройки языка и внешнего вида (светлая · 简体中文) | Настройки языка и внешнего вида (тёмная · боковая панель · English) |
| :---: | :---: |
| ![Настройки языка и внешнего вида в светлой теме](../docs/images/screenshots/settings-appearance-light.png) | ![Настройки языка и внешнего вида в тёмной теме на английском](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Возможности

- **Мониторинг процессов**: три режима отображения — по приложениям, дерево процессов и список; сводная полоса процессов (авто / всегда показывать / скрыть), группировка по пользователям (автоопределение нескольких пользователей и отключённых сеансов / всегда группировать / не группировать), общие для «Процессов» и «Соединений» пользовательские правила скрытия системных процессов, переключатель паузы сортировки при наведении, контекстное меню и подтверждение перед завершением процесса, предупреждения об утечке дескрипторов или дочерних процессов, 4 нативных для Linux метки рядом с именем (Права root, Приостановлен / Зомби, Контейнер / Песочница, Системная служба / Ядро), закрепление звёздочкой, столбец нагрузки GPU по процессам через DRM fdinfo и правая панель подробностей.
- **История системы и наблюдение процессов**: просмотр показателей CPU, памяти, дисков, сети, GPU, батареи и системы во времени, поиск показателей, двойная ось и несколько дорожек, навигация по временной шкале, закрепление значений, статистика процессов за выбранный интервал, настройка столбцов и исторические метки имён процессов. История сохраняется локально для текущего пользователя и хранится 24 часа.
- **Производительность и сведения об оборудовании**:
  - **CPU**: графики за 60 с с общим видом, режимом по логическим процессорам и переключением времени ядра; подробности сгруппированы по сокетам и физическим ядрам — отображаются загрузка, частота, состояния простоя `cpuidle`, температурные датчики и чтение энергопотребления RAPL для пакета и ядер по запросу.
  - **Память и тайминги DDR4**: график использования памяти, полоса состава (использовано, Zswap, dirty/writeback, ожидание, свободно), Slab (`SReclaimable` / `SUnreclaim`) и выделенная память; страница подробностей поддерживает фильтр по слотам и разделяет заводские физические профили SPD (частота JEDEC / XMP 2.0, тактовая частота, основные тайминги, напряжение и предупреждение проверки CRC) и текущую активную конфигурацию (скорость SMBIOS и тайминги контроллера AMD UMC в реальном времени).
  - **Диски и состояние SMART**: время активности всего диска, скорости чтения/записи и среднее время отклика в реальном времени; фоновый опрос NVMe / ATA SMART через `UDisks2` только для чтения — состояние здоровья, остаточный ресурс, температура и атрибуты (с переключением десятичного / шестнадцатеричного формата).
  - **Сеть и несколько GPU**: для каждого сетевого адаптера — двойной график пропускной способности (сплошная и пунктирная линии), тип подключения, скорость канала и копирование IPv4/IPv6 и MAC-адресов в один клик; для каждого GPU — загрузка нескольких движков (сетка / фокус / список с изменяемым разделителем), выделенная и общая память GPU, частота/напряжение/температура/вентилятор/мощность, спецификации Vulkan и канал PCIe; поддерживаются интервалы опроса 1 / 2 / 5 с, пауза обновления и независимое запоминание вкладки обзора/подробностей для каждого устройства.
- **Службы, автозагрузка и сетевые соединения**: единое управление системными и пользовательскими службами `systemd` (запуск/остановка/перезапуск/тип запуска/фильтрация/закрепление и заметки), элементами автозагрузки XDG / пользовательскими скриптами / таймерами / заданиями cron `@reboot`, а также активными TCP/UDP-соединениями (режимы по приложениям и списком, общие правила скрытия, разрыв соединений и завершение процессов).
- **Виджеты, системный трей и пороговые оповещения**: встроенный значок в трее, плавающий монитор рабочего стола, монитор в панели задач с адаптацией к плавающей панели и светлому/тёмному фону (включая всплывающие карточки подробностей об оборудовании при наведении), а также цветовая индикация высокого и критического порогов для 16 показателей.
- **Настройка языка и внешнего вида**: поддержка системного языка и мгновенного переключения на лету между 13 языками интерфейса (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); тема «Как в системе» (XDG Desktop Portal) / Светлая / Тёмная, верхняя или сворачиваемая боковая панель навигации, глобальное масштабирование интерфейса 80%–150%, пропорциональный размер шрифта 11–20 px, выбор шрифта интерфейса и моноширинного шрифта, а также поиск в реальном времени по всем разделам настроек.
- **Запуск и управление правами доступа**: поддержка тихого запуска при входе в систему и выбора страницы по умолчанию; главный интерфейс всегда работает с правами обычного пользователя, с установкой по запросу изолированной привилегированной службы `argus-privileged` (прозрачный откат к `pkexec`, если служба не установлена), переключателем датчиков ядра во время работы (с обнаружением и установкой/удалением DKMS-модуля `argus_memory`), а также заменой сочетания `Ctrl+Shift+Esc` без прав root для GNOME, KDE Plasma, XFCE и Cinnamon.

<a id="system-requirements"></a>

## 💻 Системные требования

- **Операционная система**: Linux (`x86_64` и `arm64`, проверено на Debian 13 и Ubuntu 24.04)
- **Графика**: графическая сессия X11 / Wayland и драйвер с поддержкой Vulkan
- **Зависимости для сборки**: Rust 1.100.0 или новее, компилятор C, `pkg-config`, а также `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev` и `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Установка и сборка

### Установка готовых пакетов

Скачайте `.deb`-пакет или переносимый архив `.tar.gz` для вашей архитектуры (`amd64` / `arm64`) со страницы [GitHub Releases](https://github.com/davinyue/argus-linux/releases):

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Сборка и упаковка из исходников

Выполните из корня репозитория в графической сессии с поддержкой Vulkan:

```bash
cargo run --locked -p argus-linux
```

Сборка Release-версии и локальная упаковка (`.deb` и переносимый `.tar.gz`):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Опциональный сбор только для чтения и привилегированная служба

- **Единая привилегированная служба (рекомендуется)**: в разделе **Настройки → Права доступа** можно по запросу установить `argus-privileged.socket`, чтобы централизованно и в минимально привилегированной песочнице выполнять чтение энергопотребления CPU RAPL и административные операции; если служба не установлена, при необходимости запрашивается авторизация через `pkexec`, а главный интерфейс всегда остаётся запущенным от обычного пользователя.
- **Резервный вариант для разработки или сред без systemd**: закэшируйте учётные данные `sudo` в обычном терминале и включите чтение датчиков через переменные окружения (не запускайте весь графический интерфейс через `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Подробное описание источников данных, DKMS-модуля памяти (`crates/argus-linux/dkms`), границ безопасности и параметров упаковки приведено в [руководстве по сборке и упаковке для Linux](../docs/development/build.md) (на китайском).

<a id="keyboard-shortcuts"></a>

## 🔑 Сочетания клавиш

| Действие | Клавиши |
| --- | --- |
| Открыть поиск на текущей странице (Процессы / Службы / Автозагрузка / Соединения / Настройки) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Быстро переключить основные страницы (Процессы / Производительность / Службы / Автозагрузка / Соединения / История) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Завершить текущий видимый выбранный процесс (страница «Процессы») | <kbd>Delete</kbd> |
| Вставить первую строку из буфера обмена в поле ввода | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Очистить текущее поле ввода | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Подтвердить или отправить текущий ввод | <kbd>Enter</kbd> |
| Закрыть меню/всплывающее окно или очистить запрос и выйти из поиска | <kbd>Esc</kbd> |
| Глобальный вызов Argus (включается в Настройки → Права доступа) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Права и конфиденциальность

Главный интерфейс Argus для Linux всегда работает с правами обычного пользователя и по умолчанию локально в режиме только для чтения обрабатывает все данные о процессах, оборудовании и датчиках, не записывая ничего в аппаратные регистры или EEPROM памяти. Авторизация через контролируемую привилегированную службу или `pkexec` запрашивается только тогда, когда пользователь явно инициирует управление системой или модулем ядра. В программе отсутствуют телеметрия использования, рекламное отслеживание и автоматическая отправка отчётов о сбоях; подробнее см. в [политике конфиденциальности](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Документация

| Документ | Краткое содержание |
| --- | --- |
| [Руководство по сборке и упаковке для Linux](../docs/development/build.md) (на китайском) | Зависимости сборки, особенности разделов, границы прав RAPL/DKMS, упаковка `.deb`/`.tar.gz` и процесс выпуска |
| [Политика конфиденциальности](../PRIVACY.md#english) | Локальная обработка данных и модель прав доступа |
| [Сторонние компоненты](../THIRD-PARTY-NOTICES.txt) | Полный список сторонних зависимостей и их лицензий |

## 🙏 Благодарности

Проект построен на основе следующих решений с открытым исходным кодом:

| Проект | Назначение |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Нативный рендеринг рабочего стола и графический бэкенд для Linux |
| [serde_json](https://github.com/serde-rs/json) | Разбор конфигурации и файлов локализации |
| [Argus](https://github.com/Ray-lea/Argus) | Исходная архитектура проекта, дизайн интерфейса и ресурсы локализации |

## 📄 Лицензия

Argus — свободное программное обеспечение, распространяемое под лицензией [GNU Affero General Public License](../LICENSE) версии 3 или любой более поздней версии (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Диспетчер задач для Linux · © 2026 Argus contributors</sub>
</div>
