<div dir="rtl">

<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="شعار Argus">

# Argus

**مدير مهام سريع وحديث وغني بالمعلومات لنظام Linux**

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
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-active-dark.svg"><img src="../docs/images/languages/ar-active-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![المنصة](https://img.shields.io/badge/%D8%A7%D9%84%D9%85%D9%86%D8%B5%D8%A9-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![الرخصة](https://img.shields.io/badge/%D8%A7%D9%84%D8%B1%D8%AE%D8%B5%D8%A9-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[الميزات](#features) · [متطلبات النظام](#system-requirements) · [البناء من المصدر](#build-from-source) · [الاختصارات](#keyboard-shortcuts) · [الخصوصية](#privacy) · [التوثيق](#documentation)

</div>

بُني Argus لنظام Linux بلغة Rust وواجهة GPUI الأصلية لنظام Linux، ويقرأ واجهات النظام مباشرة (`/proc` و`/sys` و`hwmon` و`udev` و`UDisks2`) لتوفير مراقبة خفيفة للقراءة فقط للعمليات والعتاد.

<a id="features"></a>

## ✨ الميزات

- **مراقبة العمليات**: عرض حسب التطبيق وشجرة العمليات والقائمة مع الفرز والبحث عبر `Ctrl+F` والتثبيت وتصفية الذاكرة ولوحة التفاصيل.
- **المعالج**: رسوم بيانية لمدة 60 ثانية (شامل، ولكل نواة منطقية، ووقت النواة) مع تفاصيل الأنوية وحالات `cpuidle` والحرارة وقدرة Intel RAPL اختياريًا.
- **الذاكرة وتوقيتات DDR4**: منحنى الاستخدام وشريط التركيب وSlab، مع تفاصيل وتصفية للفتحات تفصل بين ملفات SPD الفيزيائية (JEDEC / XMP 2.0 والجهد وتنبيه CRC) والإعداد النشط (SMBIOS وتوقيتات AMD UMC).
- **الأقراص وSMART**: وقت النشاط ومعدلات القراءة والكتابة وزمن الاستجابة وحالة NVMe / ATA SMART للقراءة فقط عبر `UDisks2`.
- **الشبكة ومعالج الرسوميات**: عرض معدل نقل الشبكة وحمل وحرارة وقدرة GPU بفترات تحديث 1 أو 2 أو 5 ثوانٍ.

<a id="system-requirements"></a>

## 💻 متطلبات النظام

- **نظام التشغيل**: Linux بمعمارية x86_64 (تم التحقق على Debian 13)
- **الرسوميات**: جلسة رسومية ومشغّل يدعمان Vulkan
- **أدوات البناء**: Rust 1.100.0 أو أحدث ومصرّف C وحزمة `pkg-config` وحزم `libfontconfig-dev` و`libxkbcommon-dev` و`libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 البناء من المصدر

شغّل الأمر الآتي من جذر المستودع ضمن جلسة رسومية تدعم Vulkan:

<div dir="ltr">

```bash
cargo run --locked -p argus-linux
```

</div>

تجد خيارات القراءة الاختيارية (`ARGUS_RAPL_SUDO=1` و`ARGUS_MEMORY_SUDO=1` ووحدة DKMS المدمجة في `crates/argus-linux/dkms`) في [ملاحظات Linux](../docs/development/build.md#linux-实验版) (بالصينية).

<a id="keyboard-shortcuts"></a>

## 🔑 اختصارات لوحة المفاتيح

| الإجراء | المفاتيح |
| --- | --- |
| فتح بحث العمليات | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| لصق أول سطر من الحافظة | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| مسح عبارة البحث | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| إنهاء إدخال البحث | <kbd>Enter</kbd> |
| إغلاق القائمة أو إنهاء البحث | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 الأذونات والخصوصية

يعمل Argus لنظام Linux افتراضيًا بصلاحيات مستخدم عادي وبوضع قراءة محلية فقط، دون قياس استخدام أو تتبّع أو إرسال تقارير أعطال. راجع [سياسة الخصوصية](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 التوثيق

- [ملاحظات Linux](../docs/development/build.md#linux-实验版) (بالصينية)
- [سياسة الخصوصية](../PRIVACY.md#english)
- [إشعارات الطرف الثالث](../THIRD-PARTY-NOTICES.txt)

## 🙏 شكر وتقدير

مبني على [GPUI](https://www.gpui.rs/) و[serde_json](https://github.com/serde-rs/json) ومشروع [Argus](https://github.com/Ray-lea/Argus) الأصلي.

## 📄 الرخصة

منشور بموجب [GNU Affero General Public License](../LICENSE) الإصدار 3 أو أي إصدار أحدث (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · مدير مهام لنظام Linux · © 2026 مساهمو Argus</sub>
</div>

</div>
