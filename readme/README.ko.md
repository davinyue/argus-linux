<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus 로고">

# Argus

**빠르고 현대적이며 다양한 정보를 한눈에 보여 주는 Linux 작업 관리자**

<!-- languages:start -->
<p align="center">
  <a href="../README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-CN-inactive-dark.svg"><img src="../docs/images/languages/zh-CN-inactive-light.svg" alt="简体中文" height="32"></picture></a>
  <a href="README.zh-TW.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/zh-TW-inactive-dark.svg"><img src="../docs/images/languages/zh-TW-inactive-light.svg" alt="繁體中文" height="32"></picture></a>
  <a href="README.en.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/en-inactive-dark.svg"><img src="../docs/images/languages/en-inactive-light.svg" alt="English" height="32"></picture></a>
  <a href="README.es.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/es-inactive-dark.svg"><img src="../docs/images/languages/es-inactive-light.svg" alt="Español" height="32"></picture></a>
  <a href="README.de.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/de-inactive-dark.svg"><img src="../docs/images/languages/de-inactive-light.svg" alt="Deutsch" height="32"></picture></a>
  <a href="README.ja.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ja-inactive-dark.svg"><img src="../docs/images/languages/ja-inactive-light.svg" alt="日本語" height="32"></picture></a>
  <a href="#argus"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ko-active-dark.svg"><img src="../docs/images/languages/ko-active-light.svg" alt="한국어" height="32"></picture></a>
  <br>
  <a href="README.fr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/fr-inactive-dark.svg"><img src="../docs/images/languages/fr-inactive-light.svg" alt="Français" height="32"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ru-inactive-dark.svg"><img src="../docs/images/languages/ru-inactive-light.svg" alt="Русский" height="32"></picture></a>
  <a href="README.tr.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/tr-inactive-dark.svg"><img src="../docs/images/languages/tr-inactive-light.svg" alt="Türkçe" height="32"></picture></a>
  <a href="README.pt-BR.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/pt-BR-inactive-dark.svg"><img src="../docs/images/languages/pt-BR-inactive-light.svg" alt="Português (Brasil)" height="32"></picture></a>
  <a href="README.uk.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/uk-inactive-dark.svg"><img src="../docs/images/languages/uk-inactive-light.svg" alt="Українська" height="32"></picture></a>
  <a href="README.ar.md"><picture><source media="(prefers-color-scheme: dark)" srcset="../docs/images/languages/ar-inactive-dark.svg"><img src="../docs/images/languages/ar-inactive-light.svg" alt="العربية" height="32"></picture></a>
</p>
<!-- languages:end -->

[![플랫폼](https://img.shields.io/badge/%ED%94%8C%EB%9E%AB%ED%8F%BC-Linux%20(x86__64%20%C2%B7%20arm64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![라이선스](https://img.shields.io/badge/%EB%9D%BC%EC%9D%B4%EC%84%A0%EC%8A%A4-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[화면 미리 보기](#screenshots) · [주요 기능](#features) · [시스템 요구 사항](#system-requirements) · [설치 및 빌드](#build-from-source) · [바로 가기 키](#keyboard-shortcuts) · [권한 및 개인정보](#privacy) · [문서](#documentation)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../docs/images/screenshots/processes-dark-side.png">
  <img src="../docs/images/screenshots/processes-light.png" alt="Argus Linux 기본 화면 미리 보기" width="920">
</picture>

</div>

Linux용 Argus는 Rust와 네이티브 GPUI 데스크톱 백엔드로 구축되어 `/proc`, `/sys`, `hwmon`, `udev`, `UDisks2` 등 Linux 네이티브 인터페이스를 직접 읽으며, 낮은 오버헤드의 프로세스 모니터링, 하드웨어 성능 분석, 서비스·시작 프로그램·연결 관리, 바탕 화면 및 작업 표시줄 위젯, 그리고 다국어 및 밝게/어둡게 모양 맞춤 설정 기능을 제공합니다. 프로젝트 이름은 그리스 신화의 백 개의 눈을 가진 거인 아르고스(Argus Panoptes)에서 유래했습니다.

<a id="screenshots"></a>

## 📸 화면 미리 보기

| 프로세스 모니터링(밝게 · 위쪽 탐색 모음) | 프로세스 모니터링(어둡게 · 측면 탐색 모음) |
| :---: | :---: |
| ![프로세스 모니터링 밝은 테마 화면](../docs/images/screenshots/processes-light.png) | ![프로세스 모니터링 어두운 테마 측면 탐색 모음 화면](../docs/images/screenshots/processes-dark-side.png) |

| 성능 및 하드웨어 모니터링(어둡게 · CPU 개요) | 트레이, 바탕 화면/작업 표시줄 모니터 및 임계값(어둡게) |
| :---: | :---: |
| ![성능 모니터링 어두운 테마 화면](../docs/images/screenshots/performance-dark.png) | ![위젯 및 임계값 어두운 테마 화면](../docs/images/screenshots/components-dark.png) |

| 언어 및 모양 설정(밝게 · 简体中文) | 언어 및 모양 설정(어둡게 · 측면 탐색 모음 · English) |
| :---: | :---: |
| ![언어 및 모양 밝은 테마 설정 화면](../docs/images/screenshots/settings-appearance-light.png) | ![언어 및 모양 어두운 테마 영어 설정 화면](../docs/images/screenshots/settings-appearance-dark.png) |

<a id="features"></a>

## ✨ 주요 기능

- **프로세스 모니터링**: 앱별, 프로세스 트리, 목록의 세 가지 보기와 프로세스 요약 표시줄(자동 / 항상 표시 / 숨기기), 사용자별 프로세스 그룹화(다중 사용자 및 연결 끊긴 세션 자동 감지 / 항상 그룹화 / 그룹화 안 함), 프로세스·연결 페이지에서 공유하는 사용자 지정 시스템 프로세스 숨기기 규칙, 마우스를 올리면 정렬 일시 중지 토글, 오른쪽 클릭 메뉴 및 프로세스 종료 전 확인, 제한된 핸들·하위 프로세스 리소스 누수 알림, 4가지 Linux 네이티브 이름 옆 배지(Root 권한, 일시 중단 / 좀비, 컨테이너 / 샌드박스, 시스템 서비스 / 커널), 별표 고정, DRM fdinfo 기반 프로세스 GPU 사용률 열 및 오른쪽 세부 정보 패널을 지원합니다.
- **시스템 기록 및 프로세스 관찰**: 시간에 따른 CPU, 메모리, 디스크, 네트워크, GPU, 배터리 및 시스템 지표를 확인하며, 수치 검색, 이중 축 및 다중 트랙, 타임라인 이동, 수치 고정, 프로세스 구간 통계, 열 구성 및 기록 프로세스 이름 배지를 지원합니다. 기록은 사용자별로 로컬에 저장되며 24시간 동안 유지됩니다.
- **성능 및 하드웨어 세부 정보**:
  - **CPU**: 60초 추세 그래프에서 전체, 논리 프로세서별 보기 및 커널 시간 전환을 지원하며, 소켓과 물리 코어별로 그룹화하여 사용률, 클럭, `cpuidle` 유휴 상태, 온도 센서 및 필요 시 읽기 전용 RAPL 패키지/코어 전력을 표시합니다.
  - **메모리 및 DDR4 타이밍**: 메모리 사용량 그래프, 구성 막대(사용 중, Zswap, 쓰기 대기, 대기, 여유), Slab(`SReclaimable` / `SUnreclaim`) 및 커밋된 메모리를 표시하며, 세부 정보에서 슬롯별 필터링을 통해 출고 물리 SPD(JEDEC / XMP 2.0 전송 속도, 클럭, 기본 타이밍, 전압 및 CRC 검사 알림)와 현재 동작 구성(SMBIOS 속도 및 AMD UMC 실시간 타이밍)을 구분해 보여 줍니다.
  - **디스크 및 SMART 상태**: 전체 디스크 활성 시간, 읽기/쓰기 속도 및 평균 응답 시간을 실시간으로 표시하고, 백그라운드에서 `UDisks2`를 통해 NVMe / ATA SMART 상태, 남은 수명, 온도 및 속성을 읽기 전용으로 폴링합니다(10진수 / 16진수 전환 지원).
  - **네트워크 및 다중 GPU**: 어댑터별로 처리량 실선/점선 이중 그래프, 연결 유형, 링크 속도, IPv4/IPv6 및 물리 주소 원클릭 복사를 제공하고, GPU별로 다중 엔진 사용률(그리드 / 포커스 / 목록 레이아웃 및 크기 조절 분할선), 전용/공유 GPU 메모리, 클럭/전압/온도/팬/전력, Vulkan 사양 및 PCIe 링크를 표시하며, 1 / 2 / 5초 샘플링 간격과 새로 고침 일시 중지, 장치별 개요/세부 정보 탭 기억을 지원합니다.
- **서비스, 시작 프로그램 및 네트워크 연결**: `systemd` 시스템 및 사용자 단위 서비스(시작/중지/다시 시작/시작 유형/필터/고정 및 메모), XDG 자동 시작 디렉터리·사용자 스크립트·타이머·cron `@reboot` 시작 항목, 그리고 TCP/UDP 실시간 연결(앱별 및 목록 보기, 공유 숨기기 규칙, 연결 끊기 및 프로세스 종료)을 통합 관리합니다.
- **위젯, 시스템 트레이 및 임계값 알림**: 시스템 트레이 상주, 바탕 화면 모니터 작은 창, 작업 표시줄 플로팅 상태와 패널 명암에 자동 적응하는 작업 표시줄 모니터(마우스 오버 하드웨어 세부 정보 카드 포함)를 내장하며, 16개 항목의 높음/심각 임계값 초과 시 색상 경고를 지원합니다.
- **언어 및 모양 맞춤 설정**: 시스템 설정 따르기 및 13개 인터페이스 언어의 실행 중 즉시 전환(简体中文, 繁體中文, English, Español, Deutsch, 日本語, 한국어, Français, Русский, Türkçe, Português (Brasil), עברית, Українська)을 지원하며, 시스템 설정 따르기(XDG Desktop Portal) / 밝게 / 어둡게 테마, 접을 수 있는 위쪽·측면 탐색 모음, 80%–150% 전체 인터페이스 배율, 11–20 px 비례 글꼴 크기, 사용자 지정 인터페이스·고정폭 글꼴 및 설정 페이지 섹션 통합 실시간 검색을 제공합니다.
- **시작 및 권한 관리**: 로그인 시 조용히 시작 및 기본 페이지 설정을 지원합니다. 기본 창은 항상 일반 사용자 권한으로 실행되며, 필요 시 샌드박스화된 `argus-privileged` 권한 있는 서비스를 설치할 수 있고(미설치 시 `pkexec`로 투명하게 대체), 실행 중 커널 센서 토글(`argus_memory` DKMS 모듈 감지 및 설치/제거 포함)과 GNOME / KDE Plasma / XFCE / Cinnamon용 root 권한 없는 `Ctrl+Shift+Esc` 단축키 대체를 제공합니다.

<a id="system-requirements"></a>

## 💻 시스템 요구 사항

- **운영 체제**: Linux(`x86_64` 및 `arm64`, Debian 13 및 Ubuntu 24.04에서 검증됨)
- **그래픽**: Vulkan을 지원하는 X11 / Wayland 그래픽 세션 및 드라이버
- **소스 빌드 종속성**: Rust 1.100.0 이상, C 컴파일러, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libxcb1-dev`, `libfreetype-dev`, `libwayland-dev`

<a id="build-from-source"></a>

## 🔧 설치 및 빌드

### 릴리스 패키지 설치

[GitHub Releases](https://github.com/davinyue/argus-linux/releases)에서 아키텍처(`amd64` / `arm64`)에 맞는 `.deb` 패키지 또는 포터블 `.tar.gz` 아카이브를 다운로드할 수 있습니다.

```bash
sudo apt install ./argus-linux_<version>_amd64.deb
```

### 소스에서 빌드 및 패키징

Vulkan을 지원하는 그래픽 세션에서 저장소 루트로부터 실행합니다.

```bash
cargo run --locked -p argus-linux
```

Release 빌드 및 로컬 패키징(`.deb` 및 포터블 `.tar.gz`):

```bash
cargo build --release --locked -p argus-linux
node packaging/linux/build-deb.mjs --tarball --checksums
```

### 선택적 읽기 전용 수집 및 권한 있는 서비스

- **통합 권한 있는 서비스(권장)**: **설정 → 권한**에서 필요 시 `argus-privileged.socket`을 인증·설치하여 최소 권한 샌드박스 방식으로 CPU RAPL 읽기 전용 전력 수집과 시스템 관리 작업을 통합 처리할 수 있습니다. 설치하지 않은 경우 필요 시 `pkexec`로 인증하며, 기본 인터페이스는 항상 일반 사용자 권한으로 실행됩니다.
- **개발 / systemd 미사용 환경 대체 방식**: 일반 터미널에서 `sudo` 자격 증명을 미리 캐시한 뒤 환경 변수로 읽기 전용 수집을 활성화할 수 있습니다(그래픽 프로그램 전체를 `sudo`로 실행하지 마세요).

```bash
sudo -v && ARGUS_RAPL_SUDO=1 ./target/release/argus-linux
sudo -v && ARGUS_MEMORY_SUDO=1 ./target/release/argus-linux
```

자세한 수집 기준, DKMS 메모리 모듈(`crates/argus-linux/dkms`), 보안 경계 및 패키징 매개변수는 [Linux 빌드 및 패키징 안내](../docs/development/build.md)(중국어)를 참고하세요.

<a id="keyboard-shortcuts"></a>

## 🔑 바로 가기 키

| 작업 | 키 |
| --- | --- |
| 현재 페이지에서 검색 열기(프로세스 / 서비스 / 시작 프로그램 / 연결 / 설정) | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 주요 페이지 빠른 전환(프로세스 / 성능 / 서비스 / 시작 프로그램 / 연결 / 기록) | <kbd>Ctrl</kbd>+<kbd>1</kbd> – <kbd>Ctrl</kbd>+<kbd>6</kbd> |
| 현재 표시 중인 선택된 프로세스 종료(프로세스 페이지) | <kbd>Delete</kbd> |
| 입력 상자에 클립보드 첫 줄 붙여넣기 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 현재 입력 상자 내용 지우기 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 현재 입력 확인 또는 제출 | <kbd>Enter</kbd> |
| 메뉴/팝업 닫기 또는 검색어 지우고 검색 종료 | <kbd>Esc</kbd> |
| 전역에서 Argus 열기(설정 → 권한에서 활성화 필요) | <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 권한 및 개인정보

Linux용 Argus의 기본 인터페이스는 항상 일반 사용자 권한으로 실행되며, 기본으로 모든 프로세스·하드웨어·센서 데이터를 로컬에서 읽기 전용으로 처리하고 하드웨어 레지스터나 메모리 EEPROM에 쓰지 않습니다. 사용자가 시스템 관리 또는 커널 모듈 작업을 명시적으로 실행한 경우에만 제어된 권한 있는 서비스 또는 `pkexec`를 통해 필요 시 인증을 요청합니다. 사용 행태 원격 측정, 광고 추적 또는 자동 충돌 보고를 포함하지 않으며, 자세한 내용은 [개인정보 처리방침](../PRIVACY.md#english)을 참고하세요.

<a id="documentation"></a>

## 📚 문서

| 문서 | 내용 개요 |
| --- | --- |
| [Linux 빌드 및 패키징 안내](../docs/development/build.md) | 빌드 종속성, 각 화면 기능 설명, RAPL/DKMS 권한 경계, `.deb`/`.tar.gz` 패키징 및 릴리스 절차(중국어) |
| [개인정보 처리방침](../PRIVACY.md#english) | 로컬 데이터 처리 및 권한 안내 |
| [서드파티 구성 요소 고지](../THIRD-PARTY-NOTICES.txt) | 모든 서드파티 종속성 및 라이선스 고지 |

## 🙏 감사의 글

이 저장소는 다음 오픈 소스 프로젝트를 기반으로 구축되었습니다.

| 프로젝트 | 용도 |
| --- | --- |
| [GPUI](https://www.gpui.rs/) | 네이티브 데스크톱 렌더링 및 Linux 그래픽 백엔드 |
| [serde_json](https://github.com/serde-rs/json) | 구성 및 다국어 문구 구문 분석 |
| [Argus](https://github.com/Ray-lea/Argus) | 원본 프로젝트 아키텍처, UI 디자인 및 다국어 리소스 |

## 📄 라이선스

Argus는 자유 소프트웨어이며 [GNU Affero General Public License](../LICENSE) 버전 3 또는 이후 버전(`AGPL-3.0-or-later`)으로 배포됩니다.

<div align="center">
<br>
<sub>Argus · Linux 작업 관리자 · © 2026 Argus contributors</sub>
</div>
