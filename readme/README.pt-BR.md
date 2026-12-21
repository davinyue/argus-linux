<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logotipo do Argus">

# Argus

**Um gerenciador de tarefas para Linux rápido, moderno e rico em informações**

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
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-active-dark.svg"><img src="../docs/images/languages/pt-BR-active-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Plataforma](https://img.shields.io/badge/Plataforma-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licença](https://img.shields.io/badge/Licen%C3%A7a-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Recursos](#features) · [Requisitos do sistema](#system-requirements) · [Compilar](#build-from-source) · [Atalhos](#keyboard-shortcuts) · [Privacidade](#privacy) · [Documentação](#documentation)

</div>

O Argus para Linux é construído em Rust com o backend nativo GPUI para Linux, lendo diretamente interfaces do sistema (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) para monitoramento leve e somente leitura de processos e hardware.

<a id="features"></a>

## ✨ Recursos

- **Monitoramento de processos**: visualizações por aplicativo, árvore e lista com ordenação, busca `Ctrl+F`, favoritos, filtro de memória e painel de detalhes.
- **CPU**: gráficos de 60 s (geral, por núcleo lógico e tempo de kernel); detalhes por soquete e núcleo físico com `cpuidle`, temperatura e potência Intel RAPL opcional.
- **Memória e latências DDR4**: gráfico de uso, barra de composição (em uso, Zswap, dirty/writeback, espera, livre) e Slab; detalhes com filtro de slots, perfis físicos SPD (JEDEC / XMP 2.0, tensão e aviso de CRC) e configuração ativa (taxa SMBIOS e latências AMD UMC).
- **Discos e SMART**: tempo ativo, taxas de leitura/gravação, latência média e dados SMART NVMe / ATA somente leitura via `UDisks2`.
- **Rede e GPU**: vazão de rede, carga, temperatura e potência da GPU com intervalos de 1 / 2 / 5 s.

<a id="system-requirements"></a>

## 💻 Requisitos do sistema

- **Sistema operacional**: Linux (x86_64, verificado no Debian 13)
- **Gráficos**: sessão gráfica e driver compatíveis com Vulkan
- **Compilação**: Rust 1.100.0 ou posterior, compilador C, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 Compilar a partir do código-fonte

Execute na raiz do repositório em uma sessão gráfica compatível com Vulkan:

```bash
cargo run --locked -p argus-linux
```

Opções de telemetria somente leitura (`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1` e módulo DKMS em `crates/argus-linux/dkms`) estão em [Notas de Linux](../docs/development/build.md#linux-实验版) (em chinês).

<a id="keyboard-shortcuts"></a>

## 🔑 Atalhos de teclado

| Ação | Teclas |
| --- | --- |
| Abrir busca de processos | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Colar primeira linha da área de transferência | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Limpar termo de busca | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Concluir entrada de busca | <kbd>Enter</kbd> |
| Fechar menu ou limpar e sair da busca | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permissões e privacidade

O Argus para Linux executa por padrão como usuário comum em modo local e somente leitura, sem telemetria ou envio automático de falhas. Consulte a [política de privacidade](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentação

- [Notas de Linux](../docs/development/build.md#linux-实验版) (em chinês)
- [Política de privacidade](../PRIVACY.md#english)
- [Avisos de terceiros](../THIRD-PARTY-NOTICES.txt)

## 🙏 Agradecimentos

Construído com [GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) e o projeto original [Argus](https://github.com/Ray-lea/Argus).

## 📄 Licença

Licenciado sob [GNU Affero General Public License](../LICENSE), versão 3 ou posterior (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Gerenciador de tarefas para Linux · © 2026 Argus contributors</sub>
</div>
