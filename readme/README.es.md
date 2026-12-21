<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logotipo de Argus">

# Argus

**Un administrador de tareas para Linux rápido, moderno y con información detallada**

<!-- languages:start · node scripts/lang-bar.mjs -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-active-dark.svg"><img src="../docs/images/languages/es-active-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="README.ko.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-inactive-dark.svg"><img src="../docs/images/languages/ko-inactive-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Plataforma](https://img.shields.io/badge/Plataforma-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licencia](https://img.shields.io/badge/Licencia-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Funciones](#features) · [Requisitos del sistema](#system-requirements) · [Compilar desde el código fuente](#build-from-source) · [Atajos de teclado](#keyboard-shortcuts) · [Privacidad](#privacy) · [Documentación](#documentation)

</div>

Argus para Linux está desarrollado con Rust y el backend nativo GPUI para Linux. Lee directamente interfaces del núcleo y del sistema (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) para ofrecer supervisión de solo lectura de procesos y hardware.

<a id="features"></a>

## ✨ Funciones

- **Supervisión de procesos**: vistas por aplicación, árbol y lista con ordenación, búsqueda `Ctrl+F`, favoritos, filtro de memoria residente y panel lateral de detalles.
- **CPU**: gráficas de 60 s con vista global, por núcleo lógico y tiempo de núcleo; detalles por zócalo y núcleo físico con `cpuidle`, temperatura y potencia Intel RAPL opcional.
- **Memoria y latencias DDR4**: curva de uso, barra de composición (en uso, Zswap, dirty/writeback, espera, libre) y Slab; detalles con filtro de ranuras, perfiles físicos SPD (JEDEC / XMP 2.0, voltaje y aviso CRC) y configuración activa (velocidad SMBIOS y latencias AMD UMC).
- **Discos y SMART**: tiempo activo, tasas de lectura/escritura, tiempo medio de respuesta y estado SMART NVMe / ATA en solo lectura mediante `UDisks2`.
- **Red y GPU**: rendimiento de red, carga, temperatura y consumo de GPU con intervalos de 1 / 2 / 5 s.

<a id="system-requirements"></a>

## 💻 Requisitos del sistema

- **Sistema operativo**: Linux (x86_64, verificado en Debian 13)
- **Gráficos**: sesión gráfica y controlador compatibles con Vulkan
- **Entorno de compilación**: Rust 1.100.0 o posterior, compilador de C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Compilar desde el código fuente

Ejecutar desde la raíz del repositorio en una sesión gráfica compatible con Vulkan:

```bash
cargo run --locked -p argus-linux
```

Las opciones de telemetría de solo lectura (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` y el módulo DKMS integrado en `crates/argus-linux/dkms`) se detallan en [Notas de Linux](../docs/development/build.md#linux-实验版) (en chino).

<a id="keyboard-shortcuts"></a>

## 🔑 Atajos de teclado

| Acción | Teclas |
| --- | --- |
| Abrir búsqueda de procesos | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Pegar primera línea del portapapeles | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Vaciar consulta de búsqueda | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Confirmar búsqueda | <kbd>Enter</kbd> |
| Cerrar menú o limpiar y salir de la búsqueda | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permisos y privacidad

Argus para Linux se ejecuta por defecto como usuario estándar en modo estrictamente local y de solo lectura, sin telemetría ni envío automático de fallos. Consulte la [política de privacidad](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentación

- [Notas de Linux](../docs/development/build.md#linux-实验版) (en chino)
- [Política de privacidad](../PRIVACY.md#english)
- [Avisos de terceros](../THIRD-PARTY-NOTICES.txt)

## 🙏 Agradecimientos

Construido con [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) y el proyecto original [Argus](https://github.com/Ray-lea/Argus).

## 📄 Licencia

Publicado bajo [GNU Affero General Public License](../LICENSE), versión 3 o posterior (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Administrador de tareas para Linux · © 2026 Argus contributors</sub>
</div>
