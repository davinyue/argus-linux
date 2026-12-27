<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Logotipo do Argus">

# Argus

**Um gerenciador de tarefas para Linux rápido, moderno e rico em informações**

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
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-active-dark.svg"><img src="../docs/images/languages/pt-BR-active-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![Plataforma](https://img.shields.io/badge/Plataforma-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![Licença](https://img.shields.io/badge/Licen%C3%A7a-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[Capturas de tela](#screenshots) · [Recursos](#features) · [Requisitos do sistema](#system-requirements) · [Instalação e compilação](#build-from-source) · [Atalhos de teclado](#keyboard-shortcuts) · [Permissões e privacidade](#privacy) · [Documentação](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Prévia principal do Argus para Linux" width="920">
</picture>

</div>

O Argus para Linux é desenvolvido em Rust com o backend nativo de desktop GPUI. Ele lê diretamente interfaces nativas do Linux (`/proc`, `/sys`, `hwmon`, `udev`, `UDisks2`) para oferecer monitoramento de processos com baixo consumo, análise de desempenho de hardware, gerenciamento de serviços/inicialização/conexões, widgets na área de trabalho e na barra de tarefas, além de personalização completa de idioma e aparência clara/escura. O nome do projeto vem de Argos Panoptes, o gigante de cem olhos da mitologia grega.

<a id="screenshots"></a>

## 📸 Capturas de tela

| Monitoramento de processos (claro · navegação superior) | Monitoramento de processos (escuro · barra lateral) |
| :---: | :---: |
| ![Monitoramento de processos em tema claro](../docs/images/screenshots/processes-light.png) | ![Monitoramento de processos em tema escuro com barra lateral](../docs/images/screenshots/processes-dark-side.png) |

| Desempenho e hardware (escuro · visão geral da CPU) | Bandeja, widgets na área de trabalho/barra de tarefas e limites (escuro) |
| :---: | :---: |
| ![Desempenho e CPU em tema escuro](../docs/images/screenshots/performance-dark.png) | ![Widgets e limites em tema escuro](../docs/images/screenshots/components-dark.png) |

| Configurações de idioma e aparência (claro · 简体中文) | Configurações de idioma e aparência (escuro · barra lateral · English) |
| :---: | :---: |
| ![Configurações de idioma e aparência em tema claro](../docs/images/screenshots/settings-appearance-light.png) | ![Configurações de idioma e aparência em tema escuro em inglês](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ Recursos

- **Monitoramento de processos**: visualizações por aplicativo, árvore de processos e lista; faixa de resumo de processos (automático / sempre mostrar / ocultar), agrupamento por usuário (detecção automática de múltiplos usuários e sessões desconectadas / sempre agrupar / não agrupar), regras personalizadas de ocultação de processos do sistema compartilhadas entre Processos e Conexões, botão para pausar ordenação ao passar o cursor, menu de contexto e confirmação antes de encerrar processos, alertas limitados de vazamento de descritores/processos filhos, 4 rótulos nativos do Linux junto ao nome (Privilégios root, Suspenso / Zumbi, Contêiner / Sandbox, Serviço do sistema / Kernel), fixação com estrela, coluna de uso de GPU por processo via DRM fdinfo e painel lateral de detalhes.
- **Histórico do sistema e monitoramento de processos**: acompanhe métricas de CPU, memória, disco, rede, GPU, bateria e sistema ao longo do tempo, com pesquisa de leituras, eixo duplo e múltiplas trilhas, navegação na linha do tempo, fixação de leituras, estatísticas por intervalo de processos, configuração de colunas e rótulos históricos de nome. O histórico é salvo localmente por usuário e mantido por 24 horas.
- **Desempenho e detalhes de hardware**:
  - **CPU**: gráficos de tendência de 60 s com visualização geral, por processador lógico e tempo de kernel; detalhes agrupados por soquete e núcleo físico exibindo uso, frequência, estados `cpuidle`, sensores de temperatura e consumo RAPL de pacote/núcleos em modo somente leitura sob demanda.
  - **Memória e timings DDR4**: gráfico de uso de memória, barra de composição (em uso, Zswap, dirty/writeback, espera, livre), Slab (`SReclaimable` / `SUnreclaim`) e memória confirmada; a aba de detalhes permite filtrar por slot, separando perfis físicos SPD de fábrica (taxa JEDEC / XMP 2.0, clock, timings principais, tensão e aviso de verificação CRC) da configuração ativa (taxa SMBIOS e timings em tempo real do controlador AMD UMC).
  - **Discos e saúde SMART**: tempo ativo do disco inteiro, taxas de leitura/gravação e tempo médio de resposta em tempo real; consulta em segundo plano somente leitura via `UDisks2` para status de saúde SMART NVMe / ATA, vida útil restante, temperatura e atributos (com alternância decimal / hexadecimal).
  - **Rede e múltiplas GPUs**: gráfico de linha dupla (contínua e tracejada) de vazão por adaptador, tipo de conexão, velocidade do link e cópia com um clique de endereços IPv4/IPv6 e MAC; utilização multimotor por GPU (layouts em grade, foco ou lista com divisor ajustável), memória dedicada/compartilhada da GPU, clock/tensão/temperatura/ventoinha/consumo, especificações Vulkan e link PCIe; suporta intervalos de 1 / 2 / 5 s, pausa na atualização e memória independente da aba visão geral/detalhes por dispositivo.
- **Serviços, inicialização e conexões de rede**: gerenciamento unificado de serviços `systemd` do sistema e do usuário (iniciar/parar/reiniciar/tipo de inicialização/filtros/fixação e notas), entradas de inicialização automática XDG / scripts de usuário / timers / cron `@reboot` e conexões TCP/UDP em tempo real (visualizações por aplicativo e lista, regras de ocultação compartilhadas, fechamento de conexões e encerramento de processos).
- **Widgets, bandeja do sistema e alertas de limite**: ícone persistente na bandeja do sistema, monitor flutuante na área de trabalho, barra de monitoramento na barra de tarefas adaptável ao modo flutuante e ao tom claro/escuro do painel (com cartões de detalhes de hardware ao passar o cursor) e alertas por cor para níveis alto e crítico em 16 métricas.
- **Personalização de idioma e aparência**: suporte a seguir o sistema e troca instantânea em tempo de execução entre 13 idiomas (简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська); tema seguindo o sistema (XDG Desktop Portal) / Claro / Escuro, barra de navegação superior ou lateral recolhível, escala global da interface de 80% a 150%, tamanho de fonte proporcional de 11 a 20 px, fontes personalizadas de interface e monoespaçada e pesquisa em tempo real entre seções nas Configurações.
- **Inicialização e gerenciamento de permissões**: suporte a inicialização silenciosa ao entrar na sessão e página padrão configurável; a interface principal sempre executa como usuário padrão, com instalação sob demanda do serviço privilegiado em sandbox `argus-privileged` (fallback transparente via `pkexec` quando não instalado), alternância em execução dos sensores do kernel (com detecção e instalação/remoção do módulo DKMS `argus_memory`) e substituição sem root do atalho `Ctrl+Shift+Esc` no GNOME, KDE Plasma, XFCE e Cinnamon.

<a id="system-requirements"></a>

## 💻 Requisitos do sistema

- **Sistema operacional**: Linux (`x86_64` e `arm64`, verificado no Debian 13 e Ubuntu 24.04)
- **Gráficos**: sessão gráfica X11 / Wayland e driver compatíveis com Vulkan
- **Dependências de compilação**: Rust 1.100.0 ou posterior, compilador C, `pkg-config`, além de `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev` e `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 Instalação e compilação

### Instalar pacotes de lançamento

Baixe o pacote `.deb` ou o arquivo portátil `.tar.gz` correspondente à sua arquitetura (`amd64` / `arm64`) em [GitHub Releases](https://github.com/davinyue/argus-linux/releases):

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### Compilar e empacotar a partir do código-fonte

Execute na raiz do repositório em uma sessão gráfica compatível com Vulkan:

```bash
cargo run --locked -p argus-linux
```

Compilar a versão Release e gerar pacotes locais (`.deb` e `.tar.gz` portátil):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### Coleta opcional somente leitura e serviço privilegiado

- **Serviço privilegiado unificado (recomendado)**: em **Configurações → Permissões**, você pode autorizar sob demanda a instalação de `argus-privileged.socket`, centralizando em sandbox com privilégios mínimos a coleta somente leitura de consumo RAPL da CPU e ações administrativas do sistema; quando não instalado, a autorização ocorre sob demanda via `pkexec`, mantendo a interface principal sempre como usuário padrão.
- **Alternativa para desenvolvimento ou ambientes sem systemd**: armazene credenciais `sudo` em um terminal comum e habilite a coleta somente leitura por variáveis de ambiente (não execute toda a interface gráfica com `sudo`):

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

Consulte o [guia de compilação e empacotamento no Linux](../docs/development/build.md) (em chinês) para detalhes sobre fontes de dados, o módulo de memória DKMS (`crates/argus-linux/dkms`), limites de segurança e parâmetros de empacotamento.

<a id="keyboard-shortcuts"></a>

## 🔑 Atalhos de teclado

| Ação | Teclas |
| --- | --- |
| Abrir pesquisa na página atual (Processos / Serviços / Inicialização / Conexões / Configurações) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| Alternar rapidamente entre páginas principais (Processos / Desempenho / Serviços / Inicialização / Conexões / Histórico) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| Encerrar o processo selecionado visível (página Processos) | <kbd>Delete</kbd> |
| Colar primeira linha da área de transferência no campo de entrada | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| Limpar o campo de entrada atual | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| Confirmar ou enviar a entrada atual | <kbd>Enter</kbd> |
| Fechar menu/janela pop-up ou limpar a pesquisa e sair | <kbd>Esc</kbd> |
| Abrir o Argus globalmente (ativar em Configurações → Permissões) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 Permissões e privacidade

A interface principal do Argus para Linux executa sempre com privilégios de usuário padrão e processa localmente, em modo somente leitura por padrão, todos os dados de processos, hardware e sensores, sem gravar em registradores de hardware ou EEPROMs de memória. A autorização só é solicitada sob demanda, pelo serviço privilegiado controlado ou `pkexec`, quando o usuário aciona explicitamente ações de administração do sistema ou do módulo do kernel. Não há telemetria de uso, rastreamento publicitário nem envio automático de falhas; consulte a [política de privacidade](../PRIVACY.md#english).

<a id="documentation"></a>

## 📚 Documentação

| Documento | Visão geral do conteúdo |
| --- | --- |
| [Guia de compilação e empacotamento no Linux](../docs/development/build.md) (em chinês) | Dependências de compilação, comportamento das visualizações, limites de permissão RAPL/DKMS, empacotamento `.deb`/`.tar.gz` e fluxo de lançamento |
| [Política de privacidade](../PRIVACY.md#english) | Detalhes sobre tratamento local de dados e controle de privilégios |
| [Avisos de terceiros](../THIRD-PARTY-NOTICES.txt) | Todas as dependências de terceiros e suas respectivas licenças |

## 🙏 Agradecimentos

Este repositório é construído sobre os seguintes projetos de código aberto:

| Projeto | Finalidade |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | Renderização nativa de desktop e backend gráfico para Linux |
| [serde_json](https://github.com/serde-rs/json) | Análise de configurações e textos multilíngues |
| [Argus](https://github.com/Ray-lea/Argus) | Arquitetura original do projeto, design de interface e recursos de localização |

## 📄 Licença

O Argus é software livre, licenciado sob a [GNU Affero General Public License](../LICENSE), versão 3 ou qualquer versão posterior (`AGPL-3.0-or-later`).

<div align="center">
<br>
<sub>Argus · Gerenciador de tarefas para Linux · © 2026 Argus contributors</sub>
</div>
