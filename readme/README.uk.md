<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Логотип Argus">

# Argus

**Швидкий, сучасний та інформативний диспетчер завдань для Linux**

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
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-active-dark.svg"><img src="../docs/images/languages/uk-active-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Платформа](https://img.shields.io/badge/%D0%9F%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Ліцензія](https://img.shields.io/badge/%D0%9B%D1%96%D1%86%D0%B5%D0%BD%D0%B7%D1%96%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Можливості](#features) · [Системні вимоги](#system-requirements) · [Збирання](#build-from-source) · [Скорочення](#keyboard-shortcuts) · [Конфіденційність](#privacy) · [Документація](#documentation)

</div>

Argus для Linux створено на Rust із нативним Linux-бекендом GPUI; програма напряму зчитує інтерфейси `/proc`, `/sys`, `hwmon`, `udev` і `UDisks2` для легкого моніторингу процесів та обладнання в режимі читання.

<a id="features"></a>

## ✨ Можливості

- **Моніторинг процесів**: групування за програмами, дерево та список процесів; сортування, пошук `Ctrl+F`, закріплення, фільтр пам'яті та панель деталей.
- **CPU**: графіки за 60 с (загальний, по логічних ядрах, час ядра); деталі за сокетами й фізичними ядрами, `cpuidle`, температура та опційна потужність Intel RAPL.
- **Пам'ять і таймінги DDR4**: графік використання, смуга складу (використано, Zswap, dirty/writeback, очікування, вільно) і Slab; фільтр слотів, фізичні профілі SPD (JEDEC / XMP 2.0, напруга, попередження CRC) та поточний режим (SMBIOS і таймінги AMD UMC).
- **Диски та SMART**: час активності, швидкість читання/запису, середній час відгуку та дані NVMe / ATA SMART через `UDisks2`.
- **Мережа та GPU**: пропускна здатність, завантаження, температура й споживання GPU з інтервалом 1 / 2 / 5 с.

<a id="system-requirements"></a>

## 💻 Системні вимоги

- **Операційна система**: Linux (x86_64, перевірено на Debian 13)
- **Графіка**: графічний сеанс і драйвер із підтримкою Vulkan
- **Збирання**: Rust 1.100.0 або новішої версії, компілятор C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Збирання з вихідного коду

Запустіть із кореня репозиторію у графічному сеансі з підтримкою Vulkan:

```bash
cargo run --locked -p argus-linux
```

Додаткові параметри зчитування (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` і вбудований DKMS-модуль `crates/argus-linux/dkms`) описано в [нотатках для Linux](../docs/development/build.md#linux-实验版) (китайською).

<a id="keyboard-shortcuts"></a>

## 🔑 Клавіатурні скорочення

| Дія | Клавіші |
| --- | --- |
| Відкрити пошук процесів | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Вставити перший рядок із буфера | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Очистити запит пошуку | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Завершити введення пошуку | <kbd>Enter</kbd> |
| Закрити меню або вийти з пошуку | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Права та конфіденційність

Argus для Linux типово працює з правами звичайного користувача в локальному режимі лише для читання, без телеметрії й автоматичних звітів про збої. Див. [політику конфіденційності](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Документація

- [Нотатки для Linux](../docs/development/build.md#linux-实验版) (китайською)
- [Політика конфіденційності](../PRIVACY.md#english)
- [Сторонні компоненти](../THIRD-PARTY-NOTICES.txt)

## 🙏 Подяки

Створено на основі [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) та оригінального проєкту [Argus](https://github.com/Ray-lea/Argus).

## 📄 Ліцензія

Поширюється за ліцензією [GNU Affero General Public License](../LICENSE) версії 3 або пізнішої (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Диспетчер завдань для Linux · © 2026 Учасники розробки Argus</sub>
</div>
