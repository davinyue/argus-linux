<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus logosu">

# Argus

**Hızlı, modern ve bilgi dolu bir Linux görev yöneticisi**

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
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-active-dark.svg"><img src="../docs/images/languages/tr-active-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Platform](https://img.shields.io/badge/Platform-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Lisans](https://img.shields.io/badge/Lisans-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Ekran görüntüleri](#screenshots) · [Özellikler](#features) · [Sistem gereksinimleri](#system-requirements) · [Kurulum ve derleme](#build-from-source) · [Kısayollar](#keyboard-shortcuts) · [Gizlilik](#privacy) · [Belgeler](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Argus Linux ana arayüz önizlemesi" width="920">
</picture>

</div>

Linux için Argus, Rust ve yerel GPUI masaüstü arka ucuyla geliştirilmiştir; `/proc`, `/sys`, `hwmon`, `udev` ve `UDisks2` gibi Linux yerel arayüzlerini doğrudan okuyarak düşük ek yüklü işlem izleme, donanım performans analizi, hizmet/başlangıç/bağlantı yönetimi, masaüstü ve görev çubuğu bileşenleri ile kapsamlı çoklu dil ve açık/koyu görünüm özelleştirme yetenekleri sunar. Proje adı, Yunan mitolojisindeki yüz gözlü dev Argus Panoptes'ten gelmektedir.

<a id="screenshots"></a>

## 📸 Ekran görüntüleri

| İşlem izleme (Açık · Üst gezinme) | İşlem izleme (Koyu · Yan gezinme) |
| :---: | :---: |
| ![İşlem izleme açık tema arayüzü](../docs/images/screenshots/processes-light.png) | ![İşlem izleme koyu tema yan gezinme arayüzü](../docs/images/screenshots/processes-dark-side.png) |

| Performans ve donanım izleme (Koyu · CPU genel bakış) | Sistem tepsisi, masaüstü/görev çubuğu bileşenleri ve eşikler (Koyu) |
| :---: | :---: |
| ![Performans izleme koyu tema arayüzü](../docs/images/screenshots/performance-dark.png) | ![Bileşenler ve eşikler koyu tema arayüzü](../docs/images/screenshots/components-dark.png) |

| Dil ve görünüm ayarları (Açık · 简体中文) | Dil ve görünüm ayarları (Koyu · Yan gezinme · English) |
| :---: | :---: |
| ![Dil ve görünüm açık tema ayarlar sayfası](../docs/images/screenshots/settings-appearance-light.png) | ![Dil ve görünüm koyu tema İngilizce ayarlar sayfası](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Özellikler

- **İşlem izleme**: Uygulamaya göre gruplama, işlem ağacı ve liste görünümlerini destekler; işlem özet şeridi (Otomatik / Her zaman göster / Gizle), kullanıcıya göre gruplama (çoklu kullanıcı ve bağlantısı kesilmiş oturumları otomatik algılama / her zaman grupla / gruplama), İşlemler ve Bağlantılar sayfaları arasında paylaşılan özel sistem işlemi gizleme kuralları, üzerine gelindiğinde sıralamayı duraklatma anahtarı, sağ tık menüsü ve işlemi sonlandırmadan önce onay, sınırlı tanıtıcı/alt işlem kaynak sızıntısı uyarıları, 4 Linux yerel ad yanı rozeti (Root yetkisi, Askıda/Zombi, Kapsayıcı/Korumalı alan, Sistem hizmeti/Çekirdek), yıldızla üste sabitleme, DRM fdinfo işlem bazlı GPU sütunu ve sağ ayrıntı paneli sunar.
- **Sistem geçmişi ve işlem izleme**: CPU, bellek, disk, ağ, GPU, pil ve sistem metriklerini zamana göre görüntüler; değerlerde arama, çift eksen ve çoklu iz, zaman çizelgesi konumlandırma, değer sabitleme, işlem aralık istatistikleri, sütun yapılandırması ve geçmiş işlem ad yanı rozetlerini destekler. Geçmiş yerel olarak kullanıcı bazında 24 saat boyunca saklanır.
- **Performans ve donanım ayrıntıları**:
  - **CPU**: 60 sn eğilim grafiği genel görünüm, çok çekirdekli mantıksal işlemci görünümü ve çekirdek süresi geçişini destekler; ayrıntılar yuva ve fiziksel çekirdeğe göre gruplanarak kullanım, frekans, `cpuidle` boşta kalma durumları, sıcaklık sensörleri ve isteğe bağlı salt okunur RAPL paket/çekirdek gücünü gösterir.
  - **Bellek ve DDR4 zamanlamaları**: Bellek kullanım eğrisi, bellek bileşim çubuğu (kullanımda, Zswap, dirty/writeback, beklemede, boş), Slab (`SReclaimable` / `SUnreclaim`) ve ayrılmış belleği gösterir; ayrıntılar sayfası yuva filtrelemesini destekleyerek fabrika fiziksel SPD profillerini (JEDEC / XMP 2.0 hızı, saat, ana zamanlamalar, voltaj ve CRC uyuşmazlığı uyarısı) etkin yapılandırmadan (SMBIOS hızı ve AMD UMC anlık zamanlamaları) ayırır.
  - **Disk ve SMART sağlığı**: Tüm diskin etkin süresini, okuma/yazma hızını ve ortalama yanıt süresini gerçek zamanlı gösterir; arka planda `UDisks2` üzerinden salt okunur olarak NVMe / ATA SMART sağlık durumunu, kalan ömrü, sıcaklığı ve öznitelikleri yoklar (ondalık / onaltılık geçiş desteğiyle).
  - **Ağ ve çoklu GPU**: Her ağ bağdaştırıcısı için düz/kesikli çift çizgili aktarım hızı grafiği, bağlantı türü, bağlantı hızı, IPv4/IPv6 ve fiziksel adresin tek tıkla kopyalanmasını sunar; her ekran kartı için çoklu motor kullanımını (ızgara / odak / liste düzeni ve ayarlanabilir ayırıcı), ayrılmış/paylaşılan GPU belleğini, frekans/voltaj/sıcaklık/fan/güç değerlerini, Vulkan özelliklerini ve PCIe bağlantısını gösterir; 1 / 2 / 5 sn örnekleme aralığını, yenilemeyi duraklatmayı ve her aygıt için genel bakış / ayrıntılar sekmesi belleğini destekler.
- **Hizmetler, başlangıç öğeleri ve ağ bağlantıları**: `systemd` sistem ve kullanıcı düzeyi hizmetlerini (başlat/durdur/yeniden başlat/başlangıç türü/filtreleme/sabitleme ve notlar), XDG otomatik başlatma dizini/kullanıcı betikleri/zamanlayıcılar/cron `@reboot` başlangıç öğelerini ve gerçek zamanlı TCP/UDP bağlantılarını (uygulamaya göre ve liste görünümleri, paylaşılan gizleme kuralları, bağlantıyı kapatma ve işlemi sonlandırma) tek yerden yönetir.
- **Bileşenler, sistem tepsisi ve eşik uyarıları**: Yerleşik sürekli sistem tepsisi, masaüstü izleme penceresi ve görev çubuğunun kayan düzeni ile panelin açık/koyu temasına uyum sağlayan görev çubuğu izleme çubuğu (üzerine gelindiğinde donanım ayrıntı kartı dahil) içerir; 16 metrik için yüksek/kritik eşik uyarısı renk değişimini destekler.
- **Dil ve görünüm özelleştirme**: Sistemi izlemeyi ve çalışma zamanında anında değiştirilebilen 13 arayüz dilini destekler (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); sistemi izle (XDG Desktop Portal) / Açık / Koyu tema, üst ve daraltılabilir yan gezinme çubuğu, %80–%150 genel arayüz ölçeği, 11–20 px orantılı yazı tipi boyutu, özel arayüz ve eş aralıklı yazı tipleri ile Ayarlar sayfasında bölümler arası canlı arama sunar.
- **Başlangıç ve izin yönetimi**: Oturum açılışında sessiz başlatma ve varsayılan açılış sayfası yapılandırmasını destekler; ana arayüz her zaman standart kullanıcı olarak çalışır, istek üzerine korumalı alana alınmış `argus-privileged` ayrıcalıklı hizmetinin kurulumunu (kurulu değilken şeffaf biçimde `pkexec` kullanır), çalışma zamanında çekirdek sensörleri anahtarını (`argus_memory` DKMS modülü algılama ve kurma/kaldırma dahil) ve GNOME / KDE Plasma / XFCE / Cinnamon için root gerektirmeyen `Ctrl+Shift+Esc` kısayol değişimini destekler.

<a id="system-requirements"></a>

## 💻 Sistem gereksinimleri

- **İşletim sistemi**: Linux (`x86_64` ve `arm64`, Debian 13 ve Ubuntu 24.04 üzerinde doğrulandı)
- **Grafik**: Vulkan destekli X11 / Wayland grafik oturumu ve sürücü
- **Kaynaktan derleme bağımlılıkları**: Rust 1.100.0 veya üzeri, C derleyicisi, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Kurulum ve derleme

### Sürüm paketlerini kurma

[GitHub Releases](https://github.com/davinyue/argus-linux/releases) üzerinden uygun mimari (`amd64` / `arm64`) için `.deb` paketini veya taşınabilir `.tar.gz` arşivini indirebilirsiniz:

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Kaynaktan derleme ve paketleme

Vulkan destekli bir grafik oturumunda depo kök dizininden çalıştırın:

```bash
cargo run --locked -p argus-linux
```

Release sürümünü derlemek ve yerel paket (`.deb` ile taşınabilir `.tar.gz`) oluşturmak için:

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### İsteğe bağlı salt okunur toplama ve ayrıcalıklı hizmet

- **Birleşik ayrıcalıklı hizmet (önerilen)**: **Ayarlar → İzinler** bölümünden `argus-privileged.socket` hizmetini istek üzerine yetkilendirip kurabilirsiniz; en az ayrıcalıklı korumalı alan içinde CPU RAPL salt okunur güç toplama ve sistem yönetimi işlemlerini tek merkezden yürütür. Kurulu değilken `pkexec` ile istek üzerine yetki ister; ana arayüz her zaman standart kullanıcı olarak çalışır.
- **Geliştirme / systemd olmayan ortamlar için yedek yol**: Normal bir uçbirimde `sudo` kimlik bilgilerini önbelleğe aldıktan sonra ortam değişkeniyle salt okunur toplamayı etkinleştirebilirsiniz (tüm grafik arayüzü `sudo` ile başlatmayın):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Ayrıntılı toplama yöntemleri, DKMS bellek modülü (`crates/argus-linux/dkms`), güvenlik sınırları ve paketleme parametreleri için [Linux derleme ve paketleme notlarına](../docs/development/build.md) (Çince) bakın.

<a id="keyboard-shortcuts"></a>

## 🔑 Klavye kısayolları

| Eylem | Tuşlar |
| --- | --- |
| Geçerli sayfada aramayı aç (İşlemler / Hizmetler / Başlangıç / Bağlantılar / Ayarlar) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Ana sayfalar arasında hızlı geçiş yap (İşlemler / Performans / Hizmetler / Başlangıç / Bağlantılar / Geçmiş) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Geçerli görünümde seçili işlemi sonlandır (İşlemler sayfası) | <kbd>Delete</kbd> |
| Panodaki ilk satırı giriş kutusuna yapıştır | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Geçerli giriş kutusu içeriğini temizle | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Geçerli girişi onayla veya gönder | <kbd>Enter</kbd> |
| Menüyü/iletişim kutusunu kapat veya arama terimini temizleyip aramadan çık | <kbd>Esc</kbd> |
| Argus'u genel olarak öne getir (Ayarlar → İzinler bölümünden etkinleştirilmelidir) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 İzinler ve gizlilik

Linux için Argus ana arayüzü her zaman standart kullanıcı haklarıyla çalışır ve varsayılan olarak tüm işlem, donanım ve sensör verilerini yerelde salt okunur işler; donanım yazmaçlarına veya bellek EEPROM'larına yazmaz. Yalnızca kullanıcı sistem yönetimi veya çekirdek modülü işlemlerini açıkça tetiklediğinde denetlenen ayrıcalıklı hizmet ya da `pkexec` üzerinden istek üzerine yetkilendirme yapar. Kullanım telemetrisi, reklam izleme veya otomatik çökme raporu içermez; ayrıntılar için [gizlilik politikasına](../PRIVACY.md#english) bakın.

<a id="documentation"></a>

## 📚 Belgeler

| Belge | İçerik özeti |
| --- | --- |
| [Linux derleme ve paketleme notları](../docs/development/build.md) | Derleme bağımlılıkları, görünüm özellikleri, RAPL/DKMS izin sınırları, `.deb`/`.tar.gz` paketleme ve yayın süreci (Çince) |
| [Gizlilik politikası](../PRIVACY.md#english) | Yerel veri işleme ve izin açıklamaları |
| [Üçüncü taraf bildirimleri](../THIRD-PARTY-NOTICES.txt) | Tüm üçüncü taraf bağımlılıkları ve lisans bildirimleri |

## 🙏 Teşekkürler

Bu depo aşağıdaki açık kaynak projeler üzerine kurulmuştur:

| Proje | Amaç |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Yerel masaüstü işleme ve Linux grafik arka ucu |
| [serde_json](https://github.com/serde-rs/json) | Yapılandırma ve çoklu dil metin ayrıştırma |
| [Argus](https://github.com/Ray-lea/Argus) | Özgün proje mimarisi, arayüz tasarımı ve çoklu dil kaynakları |

## 📄 Lisans

Argus özgür yazılımdır ve [GNU Affero General Public License](../LICENSE) sürüm 3 veya herhangi bir sonraki sürüm (`AGPL-3.0-or-later`) kapsamında yayımlanmıştır.

<div align="center">
<br>
<sub>Argus · Linux görev yöneticisi · © 2026 Argus contributors</sub>
</div>
