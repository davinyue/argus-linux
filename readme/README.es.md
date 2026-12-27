<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logotipo de Argus">

# Argus

**Un administrador de tareas para Linux rápido, moderno y con información detallada**

<!-- languages:start -->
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

[![Plataforma](https://img.shields.io/badge/Plataforma-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licencia](https://img.shields.io/badge/Licencia-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Capturas de pantalla](#screenshots) · [Funciones](#features) · [Requisitos del sistema](#system-requirements) · [Instalación y compilación](#build-from-source) · [Atajos de teclado](#keyboard-shortcuts) · [Permisos y privacidad](#privacy) · [Documentación](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Vista previa principal de Argus para Linux" width="920">
</picture>

</div>

Argus para Linux está desarrollado con Rust y el backend nativo de escritorio GPUI. Lee directamente interfaces nativas de Linux (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) para ofrecer supervisión de procesos de baja sobrecarga, análisis de rendimiento de hardware, gestión de servicios, inicio y conexiones, widgets de escritorio y barra de tareas, y una amplia personalización de idiomas y apariencia clara/oscura. El proyecto toma su nombre de Argos Panoptes, el gigante de cien ojos de la mitología griega.

<a id="screenshots"></a>

## 📸 Capturas de pantalla

| Supervisión de procesos (claro · barra superior) | Supervisión de procesos (oscuro · barra lateral) |
| :---: | :---: |
| ![Vista clara de supervisión de procesos](../docs/images/screenshots/processes-light.png) | ![Vista oscura con barra lateral de supervisión de procesos](../docs/images/screenshots/processes-dark-side.png) |

| Rendimiento y hardware (oscuro · resumen de CPU) | Bandeja, widgets de escritorio/barra de tareas y umbrales (oscuro) |
| :---: | :---: |
| ![Vista oscura de rendimiento y CPU](../docs/images/screenshots/performance-dark.png) | ![Vista oscura de widgets y umbrales](../docs/images/screenshots/components-dark.png) |

| Ajustes de idioma y apariencia (claro · 简体中文) | Ajustes de idioma y apariencia (oscuro · barra lateral · English) |
| :---: | :---: |
| ![Ajustes claros de idioma y apariencia](../docs/images/screenshots/settings-appearance-light.png) | ![Ajustes oscuros de idioma y apariencia en inglés](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Funciones

- **Supervisión de procesos**: vistas por aplicación, árbol de procesos y lista; franja de resumen de procesos (automático / mostrar siempre / ocultar), agrupación por usuario (detección automática de múltiples usuarios y sesiones desconectadas / agrupar siempre / no agrupar), reglas de ocultación de procesos del sistema compartidas entre Procesos y Conexiones, pausa de ordenación al pasar el cursor, menú contextual y confirmación antes de finalizar procesos, alertas acotadas de fugas de descriptores o procesos hijos, 4 etiquetas junto al nombre nativas de Linux (Privilegios root, Suspendido / Zombi, Contenedor / Sandbox, Servicio del sistema / Núcleo), fijado con estrella, columna de uso de GPU por proceso mediante DRM fdinfo y panel lateral de detalles.
- **Historial del sistema y seguimiento de procesos**: consulta métricas de CPU, memoria, disco, red, GPU, batería y sistema a lo largo del tiempo, con búsqueda de lecturas, doble eje y múltiples pistas, desplazamiento por la línea temporal, fijado de valores, estadísticas por intervalo de procesos, configuración de columnas y etiquetas de nombre históricas. El historial se guarda localmente por usuario durante 24 horas.
- **Rendimiento y detalles de hardware**:
  - **CPU**: gráficas de tendencia de 60 s con vista global, por procesador lógico y modo de tiempo del núcleo; detalles agrupados por zócalo y núcleo físico con uso, frecuencia, estados de reposo `cpuidle`, sensores térmicos y lectura bajo demanda del consumo RAPL de paquete/núcleos.
  - **Memoria y latencias DDR4**: curva de uso de memoria, barra de composición (en uso, Zswap, dirty/writeback, espera, libre), Slab (`SReclaimable` / `SUnreclaim`) y memoria confirmada; la vista de detalles permite filtrar por ranura y distingue los perfiles físicos SPD de fábrica (velocidad JEDEC / XMP 2.0, reloj, latencias principales, voltaje y aviso de comprobación CRC) de la configuración activa (tasa SMBIOS y latencias en tiempo real del controlador AMD UMC).
  - **Discos y estado SMART**: tiempo activo del disco completo, tasas de lectura/escritura y tiempo medio de respuesta en tiempo real; consulta en segundo plano de solo lectura mediante `UDisks2` para el estado de salud SMART NVMe / ATA, vida útil restante, temperatura y atributos (con cambio entre decimal y hexadecimal).
  - **Red y múltiples GPU**: gráfica de doble línea (continua y discontinua) de rendimiento por adaptador, tipo de conexión, velocidad de enlace y copia con un clic de direcciones IPv4/IPv6 y MAC; aprovechamiento multi-motor por GPU (disposiciones en cuadrícula, enfoque o lista con divisor ajustable), memoria dedicada/compartida de GPU, frecuencia/voltaje/temperatura/ventilador/consumo, especificaciones Vulkan y enlace PCIe; admite intervalos de muestreo de 1 / 2 / 5 s, pausa de actualización y memoria independiente de pestaña resumen/detalles por dispositivo.
- **Servicios, inicio y conexiones de red**: gestión unificada de servicios `systemd` de sistema y usuario (iniciar/detener/reiniciar/tipo de inicio/filtros/fijado y notas), entradas de inicio automático XDG / scripts de usuario / temporizadores / cron `@reboot`, y conexiones TCP/UDP en tiempo real (vistas por aplicación y lista, reglas de ocultación compartidas, cierre de conexiones y finalización de procesos).
- **Widgets, bandeja del sistema y alertas por umbral**: icono persistente en la bandeja del sistema, monitor flotante de escritorio, monitor en la barra de tareas adaptable a barras flotantes y al tono claro/oscuro del panel (con tarjetas de detalle al pasar el cursor), además de alertas de color para niveles alto y crítico en 16 métricas.
- **Personalización de idioma y apariencia**: admite seguir al sistema y cambio instantáneo en tiempo de ejecución entre 13 idiomas (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); tema siguiendo al sistema (XDG Desktop Portal) / Claro / Oscuro, barra de navegación superior o lateral contraíble, escala global de la interfaz del 80 % al 150 %, tamaño de fuente proporcional de 11 a 20 px, fuente de interfaz y monoespaciada personalizadas, y búsqueda en tiempo real entre secciones en Ajustes.
- **Inicio y gestión de permisos**: inicio silencioso al iniciar sesión y página predeterminada configurable; la interfaz principal se ejecuta siempre como usuario estándar, con instalación bajo demanda del servicio con privilegios en sandbox `argus-privileged` (respaldo transparente con `pkexec` si no está instalado), interruptor en ejecución de sensores del núcleo (con detección e instalación/desinstalación del módulo DKMS `argus_memory`) y sustitución sin root del atajo `Ctrl+Shift+Esc` en GNOME, KDE Plasma, XFCE y Cinnamon.

<a id="system-requirements"></a>

## 💻 Requisitos del sistema

- **Sistema operativo**: Linux (`x86_64` y `arm64`, verificado en Debian 13 y Ubuntu 24.04)
- **Gráficos**: sesión gráfica X11 / Wayland y controlador compatibles con Vulkan
- **Dependencias de compilación**: Rust 1.100.0 o posterior, compilador de C, `pkg-config`, además de `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev` y `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Instalación y compilación

### Instalar paquetes de lanzamiento

Descarga el paquete `.deb` o el archivo portátil `.tar.gz` para tu arquitectura (`amd64` / `arm64`) desde [GitHub Releases](https://github.com/davinyue/argus-linux/releases):

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Compilar y empaquetar desde el código fuente

Ejecutar desde la raíz del repositorio en una sesión gráfica compatible con Vulkan:

```bash
cargo run --locked -p argus-linux
```

Compilar la versión Release y generar paquetes locales (`.deb` y `.tar.gz` portátil):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Recopilación opcional de solo lectura y servicio con privilegios

- **Servicio con privilegios unificado (recomendado)**: en **Ajustes → Permisos** puedes autorizar bajo demanda la instalación de `argus-privileged.socket`, que centraliza en un entorno sandbox con privilegios mínimos la lectura de consumo RAPL de CPU y las operaciones administrativas del sistema; si no está instalado, se solicita autorización con `pkexec` bajo demanda mientras la interfaz principal se ejecuta siempre como usuario estándar.
- **Respaldo para desarrollo o entornos sin systemd**: guarda credenciales `sudo` en una terminal normal y habilita la lectura mediante variables de entorno (no ejecutes toda la interfaz gráfica bajo `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Consulta [Guía de compilación y empaquetado para Linux](../docs/development/build.md) (en chino) para conocer las fuentes de datos, el módulo de memoria DKMS (`crates/argus-linux/dkms`), los límites de seguridad y las opciones de empaquetado.

<a id="keyboard-shortcuts"></a>

## 🔑 Atajos de teclado

| Acción | Teclas |
| --- | --- |
| Abrir búsqueda en la página actual (Procesos / Servicios / Inicio / Conexiones / Ajustes) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Cambiar rápidamente entre páginas principales (Procesos / Rendimiento / Servicios / Inicio / Conexiones / Historial) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Finalizar el proceso seleccionado visible (página de Procesos) | <kbd>Delete</kbd> |
| Pegar primera línea del portapapeles en el campo de entrada | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Vaciar el campo de entrada actual | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Confirmar o enviar la entrada actual | <kbd>Enter</kbd> |
| Cerrar menú o ventana emergente, o limpiar la búsqueda y salir | <kbd>Esc</kbd> |
| Invocar Argus globalmente (activar en Ajustes → Permisos) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permisos y privacidad

La interfaz principal de Argus para Linux se ejecuta siempre con privilegios de usuario estándar y procesa localmente en modo de solo lectura todos los datos de procesos, hardware y sensores por defecto, sin escribir en registros de hardware ni en memorias EEPROM. Solo solicita autorización bajo demanda mediante el servicio con privilegios controlado o `pkexec` cuando el usuario inicia explícitamente acciones de administración del sistema o del módulo del núcleo. No incluye telemetría de uso, seguimiento publicitario ni envío automático de fallos; consulta la [política de privacidad](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentación

| Documento | Resumen del contenido |
| --- | --- |
| [Guía de compilación y empaquetado para Linux](../docs/development/build.md) (en chino) | Dependencias de compilación, comportamiento de cada vista, límites de permisos RAPL/DKMS, empaquetado `.deb`/`.tar.gz` y flujo de publicación |
| [Política de privacidad](../PRIVACY.md#english) | Detalles sobre el tratamiento local de datos y control de privilegios |
| [Avisos de terceros](../THIRD-PARTY-NOTICES.txt) | Todas las dependencias de terceros y sus avisos de licencia |

## 🙏 Agradecimientos

Este proyecto se apoya en las siguientes iniciativas de código abierto:

| Proyecto | Propósito |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Renderizado nativo de escritorio y backend gráfico para Linux |
| [serde_json](https://github.com/serde-rs/json) | Análisis de configuración y textos multilenguaje |
| [Argus](https://github.com/Ray-lea/Argus) | Arquitectura original del proyecto, diseño de interfaz y recursos de localización |

## 📄 Licencia

Argus es software libre, publicado bajo la [GNU Affero General Public License](../LICENSE), versión 3 o cualquier versión posterior (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Administrador de tareas para Linux · © 2026 Argus contributors</sub>
</div>
