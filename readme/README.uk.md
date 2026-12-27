<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Логотип Argus">

# Argus

**Швидкий, сучасний та інформативний диспетчер завдань для Linux**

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
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-active-dark.svg"><img src="../docs/images/languages/uk-active-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Платформа](https://img.shields.io/badge/%D0%9F%D0%BB%D0%B0%D1%82%D1%84%D0%BE%D1%80%D0%BC%D0%B0-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Ліцензія](https://img.shields.io/badge/%D0%9B%D1%96%D1%86%D0%B5%D0%BD%D0%B7%D1%96%D1%8F-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Перегляд інтерфейсу](#screenshots) · [Можливості](#features) · [Системні вимоги](#system-requirements) · [Встановлення та збирання](#build-from-source) · [Скорочення](#keyboard-shortcuts) · [Конфіденційність](#privacy) · [Документація](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Попередній перегляд головного інтерфейсу Argus Linux" width="920">
</picture>

</div>

Argus для Linux створено на Rust із нативним стільничним бекендом GPUI; програма напряму зчитує інтерфейси Linux (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`), забезпечуючи легкий моніторинг процесів, аналіз продуктивності обладнання, керування службами, автозапуском і мережевими з'єднаннями, віджети для робочого столу й панелі завдань, а також гнучке налаштування мов і світлої/темної теми. Програму названо на честь стоокого велетня Арґоса Панопта з давньогрецької міфології.

<a id="screenshots"></a>

## 📸 Перегляд інтерфейсу

| Моніторинг процесів (Світла · Верхня навігація) | Моніторинг процесів (Темна · Бічна навігація) |
| :---: | :---: |
| ![Інтерфейс моніторингу процесів у світлій темі](../docs/images/screenshots/processes-light.png) | ![Інтерфейс моніторингу процесів із бічною навігацією в темній темі](../docs/images/screenshots/processes-dark-side.png) |

| Продуктивність і моніторинг обладнання (Темна · Огляд CPU) | Системний трей, монітори робочого столу/панелі та пороги (Темна) |
| :---: | :---: |
| ![Інтерфейс продуктивності в темній темі](../docs/images/screenshots/performance-dark.png) | ![Інтерфейс компонентів і порогів у темній темі](../docs/images/screenshots/components-dark.png) |

| Налаштування мови й оформлення (Світла · 简体中文) | Налаштування мови й оформлення (Темна · Бічна навігація · English) |
| :---: | :---: |
| ![Сторінка налаштувань мови та оформлення у світлій темі](../docs/images/screenshots/settings-appearance-light.png) | ![Сторінка налаштувань мови та оформлення англійською в темній темі](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Можливості

- **Моніторинг процесів**: підтримує три подання — за програмами, дерево процесів і список; смугу огляду процесів (Авто / Завжди показувати / Приховати), групування за користувачем (автоматичне виявлення кількох користувачів і відключених сеансів / завжди групувати / не групувати), спільні для сторінок «Процеси» та «З'єднання» власні правила приховування системних процесів, перемикач призупинення сортування при наведенні, контекстне меню та підтвердження перед завершенням процесу, обмежені сповіщення про витік дескрипторів або дочірніх процесів, 4 нативні значки біля назви для Linux (Права Root, Призупинено/Зомбі, Контейнер/Пісочниця, Системна служба/Ядро), закріплення зірочкою, стовпець GPU процесів через DRM fdinfo та бічну панель деталей праворуч.
- **Історія системи та спостереження процесів**: перегляд показників CPU, пам'яті, диска, мережі, GPU, батареї та системи в часі; пошук показників, подвійна вісь і кілька доріжок, навігація за шкалою часу, закріплення значень, статистика процесів за інтервал, налаштування стовпців та історичні значки назв процесів. Історія зберігається локально для кожного користувача протягом 24 годин.
- **Продуктивність і деталі обладнання**:
  - **CPU**: 60-секундний графік трендів підтримує загальний вигляд, вигляд логічних процесорів і перемикання часу ядра; деталі згруповані за сокетами та фізичними ядрами й показують використання, частоту, стани простою `cpuidle`, датчики температури та опційне зчитування потужності пакета/ядер RAPL за вимогою.
  - **Пам'ять і таймінги DDR4**: показує криву використання пам'яті, смугу складу пам'яті (використовується, Zswap, очікує запису, очікування, вільно), Slab (`SReclaimable` / `SUnreclaim`) та виділену пам'ять; сторінка деталей підтримує фільтрування за слотами й розмежовує заводські фізичні профілі SPD (швидкість JEDEC / XMP 2.0, тактова частота, основні таймінги, напруга та попередження про невідповідність CRC) і поточний режим роботи (частота SMBIOS та таймінги AMD UMC у реальному часі).
  - **Диски та стан SMART**: у реальному часі показує час активності диска, швидкість читання/запису та середній час відгуку; у фоновому режимі через `UDisks2` виконує опитування лише для читання стану здоров'я NVMe / ATA SMART, залишку ресурсу, температури та атрибутів (з перемиканням десяткового / шістнадцяткового формату).
  - **Мережа та кілька GPU**: для кожного мережевого адаптера показує подвійний графік пропускної здатності (суцільна й пунктирна лінії), тип з'єднання, швидкість каналу та копіювання IPv4/IPv6 і MAC-адреси в один клік; для кожної відеокарти відображає завантаження кількох рушіїв (сітка / фокус / список із регульованим роздільником), виділену/спільну пам'ять GPU, частоту/напругу/температуру/вентилятор/потужність, специфікації Vulkan і канал PCIe; підтримує інтервали опитування 1 / 2 / 5 с, призупинення оновлення та окреме запам'ятовування вкладок «Огляд» / «Деталі» для кожного пристрою.
- **Служби, автозапуск і мережеві з'єднання**: єдине керування системними й користувацькими службами `systemd` (запуск/зупинка/перезапуск/тип запуску/фільтрація/закріплення й примітки), елементами каталогу автозапуску XDG / сценаріями користувача / таймерами / завданнями cron `@reboot`, а також активними з'єднаннями TCP/UDP (подання за програмами та списком, спільні правила приховування, розрив з'єднання й завершення процесу).
- **Компоненти, системний трей і порогові сповіщення**: вбудована постійна присутність у системному треї, плаваючий монітор робочого столу та монітор панелі завдань, що адаптується до плаваючої панелі та її світлої/темної теми (з карткою деталей обладнання при наведенні), із підтримкою попереджувального та критичного підсвічування порогів для 16 показників.
- **Налаштування мови та оформлення**: підтримує режим «Як у системі» та миттєве перемикання без перезапуску між 13 мовами інтерфейсу (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); тему «Як у системі» (XDG Desktop Portal) / світлу / темну, верхню та згортану бічну панель навігації, масштаб інтерфейсу 80%–150%, пропорційний розмір шрифту 11–20 px, власні шрифти інтерфейсу та моноширинні шрифти, а також миттєвий пошук по всіх розділах налаштувань.
- **Автозапуск і керування дозволами**: підтримує тихий запуск під час входу та вибір типової сторінки; головний інтерфейс завжди працює з правами звичайного користувача, підтримує встановлення за вимогою ізольованої привілейованої служби `argus-privileged` (прозорий перехід на `pkexec`, якщо не встановлено), перемикач датчиків ядра під час роботи (включно з виявленням і встановленням/видаленням модуля DKMS `argus_memory`) та заміну комбінації `Ctrl+Shift+Esc` без прав root для GNOME / KDE Plasma / XFCE / Cinnamon.

<a id="system-requirements"></a>

## 💻 Системні вимоги

- **Операційна система**: Linux (`x86_64` та `arm64`, перевірено на Debian 13 і Ubuntu 24.04)
- **Графіка**: графічний сеанс X11 / Wayland і драйвер із підтримкою Vulkan
- **Залежності для збирання з вихідного коду**: Rust 1.100.0 або новішої версії, компілятор C, `pkg-config`, а також `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Встановлення та збирання

### Встановлення готових пакетів

Зі сторінки [GitHub Releases](https://github.com/davinyue/argus-linux/releases) можна завантажити пакет `.deb` для потрібної архітектури (`amd64` / `arm64`) або портативний архів `.tar.gz`:

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Збирання з вихідного коду та пакування

Запустіть із кореня репозиторію у графічному сеансі з підтримкою Vulkan:

```bash
cargo run --locked -p argus-linux
```

Для збирання release-версії та локального пакування (`.deb` і портативний `.tar.gz`):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Додатковий збір у режимі читання та привілейована служба

- **Єдина привілейована служба (рекомендовано)**: у розділі **Налаштування → Дозволи** можна за вимогою авторизувати й встановити `argus-privileged.socket`, яка в пісочниці з мінімальними привілеями централізовано виконує зчитування потужності CPU RAPL і системні адміністративні дії; якщо службу не встановлено, запити авторизуються через `pkexec`, а головний інтерфейс завжди працює з правами звичайного користувача.
- **Резервний варіант для розробки або систем без systemd**: можна попередньо кешувати облікові дані `sudo` у звичайному терміналі та увімкнути збір у режимі читання змінними середовища (не запускайте всю графічну програму через `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Детальні правила збору даних, модуль пам'яті DKMS (`crates/argus-linux/dkms`), межі безпеки та параметри пакування описано в [інструкції зі збирання та пакування для Linux](../docs/development/build.md) (китайською).

<a id="keyboard-shortcuts"></a>

## 🔑 Клавіатурні скорочення

| Дія | Клавіші |
| --- | --- |
| Відкрити пошук на поточній сторінці (Процеси / Служби / Автозапуск / З'єднання / Налаштування) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Швидке перемикання основних сторінок (Процеси / Продуктивність / Служби / Автозапуск / З'єднання / Історія) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Завершити вибраний процес у поточному списку (сторінка «Процеси») | <kbd>Delete</kbd> |
| Вставити перший рядок із буфера обміну в поле введення | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Очистити вміст поточного поля введення | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Підтвердити або надіслати поточне введення | <kbd>Enter</kbd> |
| Закрити меню/діалог або очистити пошуковий запит і вийти з пошуку | <kbd>Esc</kbd> |
| Глобальний виклик Argus (потрібно увімкнути в «Налаштування → Дозволи») | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Права та конфіденційність

Головний інтерфейс Argus для Linux завжди працює з правами звичайного користувача та типово локально обробляє всі дані процесів, обладнання й датчиків у режимі лише для читання, без запису в апаратні регістри чи EEPROM пам'яті. Лише коли користувач явно ініціює дії системного адміністрування або операції з модулем ядра, авторизація виконується за вимогою через контрольовану привілейовану службу чи `pkexec`. Програма не містить телеметрії використання, рекламного відстеження або автоматичного надсилання звітів про збої. Див. [політику конфіденційності](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Документація

| Документ | Огляд змісту |
| --- | --- |
| [Збирання та пакування для Linux](../docs/development/build.md) | Залежності збирання, опис подань, межі прав RAPL/DKMS, пакування `.deb`/`.tar.gz` та процес випуску (китайською) |
| [Політика конфіденційності](../PRIVACY.md#english) | Пояснення щодо локальної обробки даних і дозволів |
| [Сторонні компоненти](../THIRD-PARTY-NOTICES.txt) | Усі сторонні залежності та повідомлення про їхні ліцензії |

## 🙏 Подяки

Цей репозиторій створено на основі таких проєктів із відкритим вихідним кодом:

| Проєкт | Призначення |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Нативний стільничний рендеринг і графічний бекенд Linux |
| [serde_json](https://github.com/serde-rs/json) | Розбір конфігурації та багатомовних текстів інтерфейсу |
| [Argus](https://github.com/Ray-lea/Argus) | Оригінальна архітектура проєкту, дизайн інтерфейсу та мовні ресурси |

## 📄 Ліцензія

Argus є вільним програмним забезпеченням і поширюється за умовами [GNU Affero General Public License](../LICENSE) версії 3 або будь-якої пізнішої версії (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Диспетчер завдань для Linux · © 2026 Учасники розробки Argus</sub>
</div>
