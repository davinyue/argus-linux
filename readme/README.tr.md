<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus logosu">

# Argus

**Hızlı, modern ve bilgi dolu bir Linux görev yöneticisi**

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
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-active-dark.svg"><img src="../docs/images/languages/tr-active-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Platform](https://img.shields.io/badge/Platform-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Lisans](https://img.shields.io/badge/Lisans-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Özellikler](#features) · [Sistem gereksinimleri](#system-requirements) · [Kaynaktan derle](#build-from-source) · [Kısayollar](#keyboard-shortcuts) · [Gizlilik](#privacy) · [Belgeler](#documentation)

</div>

Linux için Argus, Rust ve yerel GPUI Linux arka ucuyla geliştirilmiştir; `/proc`, `/sys`, `hwmon`, `udev` ve `UDisks2` arayüzlerini doğrudan okuyarak düşük kaynak tüketimli, salt okunur işlem ve donanım izleme sunar.

<a id="features"></a>

## ✨ Özellikler

- **İşlem izleme**: uygulama grupları, işlem ağacı ve liste görünümleri; sıralama, `Ctrl+F` arama, sabitleme, bellek filtresi ve ayrıntı paneli.
- **CPU**: 60 sn eğilim grafikleri (genel, mantıksal çekirdek, çekirdek süresi); soket ve fiziksel çekirdek ayrıntıları, `cpuidle`, sıcaklık ve isteğe bağlı Intel RAPL güç ölçümü.
- **Bellek ve DDR4 zamanlamaları**: kullanım grafiği, bellek bileşim çubuğu (kullanımda, Zswap, dirty/writeback, bekleme, boş) ve Slab; yuva filtresi, fiziksel SPD profilleri (JEDEC / XMP 2.0, voltaj, CRC uyarısı) ve etkin yapılandırma (SMBIOS hızı ile AMD UMC zamanlamaları).
- **Disk ve SMART**: etkin süre, okuma/yazma hızı, ortalama yanıt süresi ve `UDisks2` üzerinden salt okunur NVMe / ATA SMART durumu.
- **Ağ ve GPU**: ağ aktarım hızı ile GPU yük, sıcaklık ve güç eğilimleri (1 / 2 / 5 sn aralığı).

<a id="system-requirements"></a>

## 💻 Sistem gereksinimleri

- **İşletim sistemi**: Linux (x86_64, Debian 13 üzerinde doğrulandı)
- **Grafik**: Vulkan destekli grafik oturumu ve sürücü
- **Derleme ortamı**: Rust 1.100.0 veya üzeri, C derleyicisi, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Kaynaktan derle

Vulkan destekli bir grafik oturumunda depo kök dizininden çalıştırın:

```bash
cargo run --locked -p argus-linux
```

İsteğe bağlı salt okunur ölçüm seçenekleri (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` ve `crates/argus-linux/dkms` modülü) için [Linux derleme notlarına](../docs/development/build.md#linux-实验版) (Çince) bakın.

<a id="keyboard-shortcuts"></a>

## 🔑 Klavye kısayolları

| Eylem | Tuşlar |
| --- | --- |
| İşlem aramasını aç | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Panodaki ilk satırı yapıştır | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Arama metnini temizle | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Arama girişini tamamla | <kbd>Enter</kbd> |
| Menüyü kapat veya aramadan çık | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 İzinler ve gizlilik

Linux için Argus varsayılan olarak standart kullanıcı haklarıyla yerel ve salt okunur çalışır; kullanım telemetrisi veya otomatik çökme raporu içermez. Bkz. [gizlilik politikası](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Belgeler

- [Linux derleme notları](../docs/development/build.md#linux-实验版) (Çince)
- [Gizlilik politikası](../PRIVACY.md#english)
- [Üçüncü taraf bildirimleri](../THIRD-PARTY-NOTICES.txt)

## 🙏 Teşekkürler

[GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) ve özgün [Argus](https://github.com/Ray-lea/Argus) projesi üzerine kurulmuştur.

## 📄 Lisans

[GNU Affero General Public License](../LICENSE) sürüm 3 veya üzeri (`AGPL-3.0-or-later`) altında yayımlanmıştır.

<div align="center">
<br>
<sub>Argus · Linux için görev yöneticisi · © 2026 Argus contributors</sub>
</div>
