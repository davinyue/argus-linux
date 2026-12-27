<div dir="rtl">

<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="شعار Argus">

# Argus

**مدير مهام سريع وحديث وغني بالمعلومات لنظام Linux**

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
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-active-dark.svg"><img src="../docs/images/languages/ar-active-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![المنصة](https://img.shields.io/badge/%D8%A7%D9%84%D9%85%D9%86%D8%B5%D8%A9-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![الرخصة](https://img.shields.io/badge/%D8%A7%D9%84%D8%B1%D8%AE%D8%B5%D8%A9-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[معاينة الواجهة](#screenshots) · [الميزات](#features) · [متطلبات النظام](#system-requirements) · [التثبيت والبناء](#build-from-source) · [الاختصارات](#keyboard-shortcuts) · [الأذونات والخصوصية](#privacy) · [التوثيق](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="معاينة الواجهة الرئيسية لـ Argus على Linux" width="920">
</picture>

</div>

بُني Argus لنظام Linux بلغة Rust والواجهة المكتبية الأصلية GPUI، ويقرأ واجهات Linux مباشرة (`/proc` و`/sys` و`hwmon` و`udev` و`UDisks2`) لتوفير مراقبة منخفضة العبء للعمليات، وتحليل أداء العتاد، وإدارة الخدمات وعناصر بدء التشغيل واتصالات الشبكة، وودجات سطح المكتب وشريط المهام، إلى جانب تخصيص متكامل للغات والمظهر الفاتح والداكن. ويُستمد اسم المشروع من العملاق ذي المئة عين في الأساطير اليونانية، أرغوس بانوبتيس (Argus Panoptes).

<a id="screenshots"></a>

## 📸 معاينة الواجهة

| مراقبة العمليات (فاتح · تنقّل علوي) | مراقبة العمليات (داكن · تنقّل جانبي) |
| :---: | :---: |
| ![واجهة مراقبة العمليات بالمظهر الفاتح](../docs/images/screenshots/processes-light.png) | ![واجهة مراقبة العمليات بالمظهر الداكن والتنقل الجانبي](../docs/images/screenshots/processes-dark-side.png) |

| مراقبة الأداء والعتاد (داكن · نظرة عامة على المعالج) | أيقونة الصينية، ودجات سطح المكتب وشريط المهام والعتبات (داكن) |
| :---: | :---: |
| ![واجهة مراقبة الأداء بالمظهر الداكن](../docs/images/screenshots/performance-dark.png) | ![واجهة المكونات والعتبات بالمظهر الداكن](../docs/images/screenshots/components-dark.png) |

| إعدادات اللغة والمظهر (فاتح · 简体中文) | إعدادات اللغة والمظهر (داكن · تنقّل جانبي · English) |
| :---: | :---: |
| ![صفحة إعدادات اللغة والمظهر بالمظهر الفاتح](../docs/images/screenshots/settings-appearance-light.png) | ![صفحة إعدادات اللغة والمظهر بالإنجليزية بالمظهر الداكن](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ الميزات

- **مراقبة العمليات**: تدعم ثلاثة أنماط عرض: التجميع حسب التطبيق، وشجرة العمليات، والقائمة؛ مع شريط ملخص العمليات (تلقائي / إظهار دائم / إخفاء)، والتجميع حسب المستخدم (كشف تلقائي لتعدد المستخدمين والجلسات المنفصلة / تجميع دائم / دون تجميع)، وقواعد مخصصة لإخفاء عمليات النظام مشتركة بين صفحتي العمليات والاتصالات، ومفتاح إيقاف الفرز مؤقتًا عند تمرير المؤشر، وقائمة سياقية وتأكيد قبل إنهاء العملية، وتنبيهات محدودة لتسرب المقابض أو العمليات الفرعية، و4 شارات أصلية في Linux بجانب الاسم (صلاحيات Root، متوقف مؤقتًا/زومبي، حاوية/بيئة معزولة، خدمة نظام/نواة)، والتثبيت بالنجمة، وعمود استخدام GPU للعملية عبر DRM fdinfo، ولوحة تفاصيل جانبية على اليمين.
- **سجل النظام ومراقبة العمليات**: استعراض مؤشرات المعالج والذاكرة والأقراص والشبكة ومعالج الرسوميات والبطارية والنظام عبر الزمن، مع البحث في القراءات، والمحور المزدوج والمسارات المتعددة، والتمرير على الخط الزمني، وتثبيت القراءات، وإحصاءات العمليات خلال فترة محددة، وتخصيص الأعمدة، وشارات أسماء العمليات التاريخية. يُحفظ السجل محليًا لكل مستخدم لمدة 24 ساعة.
- **الأداء وتفاصيل العتاد**:
  - **المعالج**: رسم بياني للاتجاهات لمدة 60 ثانية يدعم العرض الشامل وعرض المعالجات المنطقية متعددة الأنوية وتبديل وقت النواة؛ وتُجمّع التفاصيل حسب المقبس والنواة الفيزيائية لعرض نسبة الاستخدام والتردد وحالات الخمول `cpuidle` ومستشعرات الحرارة واستهلاك طاقة RAPL للحزمة/الأنوية للقراءة فقط عند الطلب.
  - **الذاكرة وتوقيتات DDR4**: تعرض منحنى استخدام الذاكرة وشريط تركيبها (قيد الاستخدام، وZswap، والمعدّل قيد الكتابة، والاحتياطي، والحر) وذاكرة Slab (`SReclaimable` / `SUnreclaim`) والذاكرة المحجوزة؛ وتدعم صفحة التفاصيل التصفية حسب الفتحة مع الفصل بين ملفات SPD الفيزيائية المصنعية (سرعة JEDEC / XMP 2.0 والتردد والتوقيتات الأساسية والجهد وتنبيه عدم تطابق CRC) والإعداد النشط حاليًا (سرعة SMBIOS وتوقيتات AMD UMC الفورية).
  - **الأقراص وصحة SMART**: تعرض لحظيًا زمن نشاط القرص بالكامل ومعدلات القراءة والكتابة ومتوسط زمن الاستجابة؛ وتستعلم دوريًا في الخلفية للقراءة فقط عبر `UDisks2` عن حالة صحة NVMe / ATA SMART والعمر المتبقي ودرجة الحرارة والسمات (مع دعم التبديل بين النظام العشري والست عشري).
  - **الشبكة وتعدد معالجات الرسوميات**: تعرض لكل محول شبكة مخططًا ثنائي الخطوط (متصل ومتقطع) لمعدل النقل، ونوع الاتصال، وسرعة الرابط، ونسخ عناوين IPv4/IPv6 والعنوان الفيزيائي بنقرة واحدة؛ وتعرض لكل بطاقة رسوميات استخدام المحركات المتعددة (تخطيط شبكة / تركيز / قائمة مع فاصل قابل للسحب)، وذاكرة GPU المخصصة والمشتركة، والتردد والجهد والحرارة والمروحة والطاقة، ومواصفات Vulkan ورابط PCIe؛ كما تدعم فترات أخذ عينات 1 / 2 / 5 ثوانٍ، وإيقاف التحديث مؤقتًا، وحفظ تبويب النظرة العامة / التفاصيل لكل جهاز على حدة.
- **الخدمات وبدء التشغيل واتصالات الشبكة**: إدارة موحدة لخدمات `systemd` على مستوى النظام والمستخدم (تشغيل/إيقاف/إعادة تشغيل/نوع بدء التشغيل/تصفية/تثبيت وملاحظات)، ومجلد التشغيل التلقائي XDG ونصوص المستخدم والمؤقتات ومهام cron `@reboot`، واتصالات TCP/UDP الفورية (عرض حسب التطبيق والقائمة، وقواعد إخفاء مشتركة، وإغلاق الاتصال وإنهاء العملية).
- **المكونات وصينية النظام وتنبيهات العتبات**: وجود مدمج ومستمر في صينية النظام، ونافذة عائمة لمراقبة سطح المكتب، وشريط مراقبة لشريط المهام يتكيف مع الوضع العائم والسمة الفاتحة أو الداكنة للوحة (مع بطاقة تفاصيل العتاد عند التمرير)، ويدعم تلوين تنبيهات العتبة المرتفعة والحرجة لـ 16 مؤشرًا.
- **تخصيص اللغة والمظهر**: يدعم اتباع لغة النظام والتبديل الفوري أثناء التشغيل بين 13 لغة واجهة (简体中文 و繁體中文 وEnglish وEspañol وDeutsch و日本語 و한국어 وFrançais وРусский وTürkçe وPortuguês (Brasil) وעברית وУкраїнська)؛ ويدعم مظهر النظام (XDG Desktop Portal) / الفاتح / الداكن، وشريط تنقّل علوي أو جانبي قابل للطي، ومقياس واجهة من 80% إلى 150%، وحجم خط متناسب من 11 إلى 20 بكسل، وتخصيص خط الواجهة والخط أحادي العرض، وبحثًا فوريًا عبر أقسام صفحة الإعدادات.
- **بدء التشغيل وإدارة الأذونات**: يدعم التشغيل الصامت عند تسجيل الدخول وتعيين صفحة البدء الافتراضية؛ وتعمل الواجهة الرئيسية دائمًا بصلاحيات المستخدم العادي، مع دعم تثبيت خدمة الامتيازات المعزولة `argus-privileged` عند الطلب (والرجوع الشفاف إلى `pkexec` عند عدم تثبيتها)، ومفتاح تشغيل مستشعرات النواة أثناء العمل (بما في ذلك كشف وحدة DKMS `argus_memory` وتثبيتها/إزالتها)، واستبدال اختصار `Ctrl+Shift+Esc` دون صلاحيات root لبيئات GNOME / KDE Plasma / XFCE / Cinnamon.

<a id="system-requirements"></a>

## 💻 متطلبات النظام

- **نظام التشغيل**: Linux (`x86_64` و`arm64`، تم التحقق على Debian 13 وUbuntu 24.04)
- **الرسوميات**: جلسة رسومية X11 / Wayland ومشغّل يدعمان Vulkan
- **اعتماديات البناء من المصدر**: Rust 1.100.0 أو أحدث، ومصرّف C، و`pkg-config`، وحزم `libfontconfig-dev` و`libxkbcommon-dev` و`libxkbcommon-x11-dev` و`libxcb1-dev` و`libfreetype-dev` و`libwayland-dev`

<a id="build-from-source"></a>

## 🔧 التثبيت والبناء

### تثبيت حزم الإصدارات

يمكنك تنزيل حزمة `.deb` المناسبة لمعماريتك (`amd64` / `arm64`) أو الأرشيف المحمول `.tar.gz` من [GitHub Releases](https://github.com/davinyue/argus-linux/releases):

<div dir="ltr">

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

</div>

### البناء من المصدر والتحزيم

شغّل الأمر الآتي من جذر المستودع ضمن جلسة رسومية تدعم Vulkan:

<div dir="ltr">

```bash
cargo run --locked -p argus-linux
```

</div>

لبناء نسخة Release وإنشاء الحزم المحلية (`.deb` و`.tar.gz` المحمول):

<div dir="ltr">

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

</div>

### الجمع الاختياري للقراءة فقط وخدمة الامتيازات

- **خدمة الامتيازات الموحّدة (موصى بها)**: يمكنك من **الإعدادات ← الأذونات** تفويض وتثبيت `argus-privileged.socket` عند الطلب لتولي قراءة طاقة CPU RAPL وإجراءات إدارة النظام مركزيًا ضمن بيئة معزولة بأدنى الصلاحيات؛ وعند عدم تثبيتها يُطلب التفويض عند الحاجة عبر `pkexec`، وتظل الواجهة الرئيسية تعمل دائمًا بصلاحيات المستخدم العادي.
- **خيار بديل للتطوير أو البيئات الخالية من systemd**: يمكنك تخزين بيانات اعتماد `sudo` مسبقًا في طرفية عادية ثم تفعيل القراءة فقط عبر متغير البيئة (لا تشغّل الواجهة الرسومية كاملة عبر `sudo`):

<div dir="ltr">

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

</div>

تجد تفاصيل طرق الجمع ووحدة ذاكرة DKMS (`crates/argus-linux/dkms`) والحدود الأمنية ومعاملات التحزيم في [ملاحظات البناء والتحزيم لنظام Linux](../docs/development/build.md) (بالصينية).

<a id="keyboard-shortcuts"></a>

## 🔑 اختصارات لوحة المفاتيح

| الإجراء | المفاتيح |
| --- | --- |
| فتح البحث في الصفحة الحالية (العمليات / الخدمات / بدء التشغيل / الاتصالات / الإعدادات) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| التبديل السريع بين الصفحات الرئيسية (العمليات / الأداء / الخدمات / بدء التشغيل / الاتصالات / السجل) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| إنهاء العملية المحددة الظاهرة حاليًا (صفحة العمليات) | <kbd>Delete</kbd> |
| لصق أول سطر من الحافظة في حقل الإدخال | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| مسح محتوى حقل الإدخال الحالي | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| تأكيد الإدخال الحالي أو إرساله | <kbd>Enter</kbd> |
| إغلاق القائمة أو النافذة المنبثقة، أو مسح عبارة البحث والخروج منه | <kbd>Esc</kbd> |
| استدعاء Argus من أي مكان (يجب تفعيله من الإعدادات ← الأذونات) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 الأذونات والخصوصية

تعمل الواجهة الرئيسية لـ Argus على Linux دائمًا بصلاحيات المستخدم العادي، وتعالج افتراضيًا جميع بيانات العمليات والعتاد والمستشعرات محليًا في وضع القراءة فقط دون الكتابة في سجلات العتاد أو ذاكرة EEPROM؛ ولا تُطلب الصلاحيات إلا عند الطلب عبر خدمة الامتيازات الخاضعة للرقابة أو `pkexec` عندما يبادر المستخدم صراحةً بإجراء إداري للنظام أو عملية على وحدة النواة. لا يحتوي البرنامج على أي قياس لسلوك الاستخدام أو تتبع إعلاني أو إرسال تلقائي لتقارير الأعطال؛ لمزيد من التفاصيل راجع [سياسة الخصوصية](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 التوثيق

| المستند | ملخص المحتوى |
| --- | --- |
| [ملاحظات البناء والتحزيم لنظام Linux](../docs/development/build.md) | اعتماديات البناء، وسلوك كل عرض، وحدود صلاحيات RAPL/DKMS، وتحزيم `.deb`/`.tar.gz` وإجراءات الإصدار (بالصينية) |
| [سياسة الخصوصية](../PRIVACY.md#english) | توضيح معالجة البيانات محليًا والأذونات |
| [إشعارات الطرف الثالث](../THIRD-PARTY-NOTICES.txt) | جميع الاعتماديات الخارجية وإشعارات تراخيصها |

## 🙏 شكر وتقدير

يعتمد هذا المستودع على المشاريع مفتوحة المصدر الآتية:

| المشروع | الغرض |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | التصيير المكتبي الأصلي والواجهة الخلفية الرسومية لنظام Linux |
| [serde_json](https://github.com/serde-rs/json) | تحليل الإعدادات ونصوص الواجهة متعددة اللغات |
| [Argus](https://github.com/Ray-lea/Argus) | البنية الأصلية للمشروع وتصميم الواجهة والموارد متعددة اللغات |

## 📄 الرخصة

Argus برنامج حر، منشور بموجب رخصة [GNU Affero General Public License](../LICENSE) الإصدار 3 أو أي إصدار أحدث (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · مدير مهام لنظام Linux · © 2026 مساهمو Argus</sub>
</div>

</div>
