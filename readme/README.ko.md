<div align="center">

<img src="../resources/logo.svg" width="112" height="112" alt="Argus 로고">

# Argus

**빠르고 현대적이며 다양한 정보를 한눈에 보여 주는 Linux 작업 관리자**

<!-- languages:start · node scripts/lang-bar.mjs -->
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

[![플랫폼](https://img.shields.io/badge/%ED%94%8C%EB%9E%AB%ED%8F%BC-Linux%20(x86__64%20%C2%B7%20Vulkan)-FCC624?logo=linux&logoColor=black)](#system-requirements)
[![라이선스](https://img.shields.io/badge/%EB%9D%BC%EC%9D%B4%EC%84%A0%EC%8A%A4-AGPL--3.0--or--later-A42E2B?logo=gnu&logoColor=white)](../LICENSE)

[주요 기능](#features) · [시스템 요구 사항](#system-requirements) · [소스에서 빌드](#build-from-source) · [바로 가기 키](#keyboard-shortcuts) · [개인정보](#privacy) · [문서](#documentation)

</div>

Linux용 Argus는 Rust와 네이티브 GPUI Linux 백엔드로 구축되어 `/proc`, `/sys`, `hwmon`, `udev`, `UDisks2` 등 Linux 인터페이스를 직접 읽으며 가볍고 읽기 전용인 프로세스·하드웨어 모니터링을 제공합니다.

<a id="features"></a>

## ✨ 주요 기능

- **프로세스 모니터링**: 앱 그룹, 프로세스 트리, 목록 보기와 정렬, `Ctrl+F` 검색, 즐겨찾기 고정, 메모리 필터 및 세부 정보 패널 지원.
- **CPU 성능 및 상세**: 전체·논리 코어별·커널 시간 60초 추이 그래프, 소켓/물리 코어별 사용률·클럭·`cpuidle`·온도 및 선택적 Intel RAPL 전력 표시.
- **메모리 및 DDR4 타이밍**: 사용량 그래프, 구성 막대(사용 중·Zswap·Dirty/Writeback·대기·여유), Slab 표시; 상세 화면에서 슬롯 필터, 물리 SPD(JEDEC / XMP 2.0 속도·클럭·타이밍·전압·CRC 경고)와 현재 동작 설정(SMBIOS 속도 및 AMD UMC 타이밍) 구분 표시.
- **디스크 및 SMART**: 활성 시간, 읽기/쓰기 속도, 평균 응답 시간 및 `UDisks2` 기반 읽기 전용 NVMe / ATA SMART 상태와 속성 표시.
- **네트워크 및 GPU**: 처리량과 GPU 사용률·온도·전력 추이, 1 / 2 / 5초 주기 및 일시 중지 지원.

<a id="system-requirements"></a>

## 💻 시스템 요구 사항

- **운영 체제**: Linux(x86_64, Debian 13에서 검증됨)
- **그래픽**: Vulkan을 지원하는 그래픽 세션 및 드라이버
- **빌드 환경**: Rust 1.100.0 이상, C 컴파일러, `pkg-config`, `libfontconfig-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`

<a id="build-from-source"></a>

## 🔧 소스에서 빌드

Vulkan을 지원하는 그래픽 세션에서 저장소 루트로부터 실행합니다.

```bash
cargo run --locked -p argus-linux
```

선택적 읽기 전용 수집 옵션(`ARGUS_RAPL_SUDO=1`, `ARGUS_MEMORY_SUDO=1`, `crates/argus-linux/dkms` 내장 모듈)은 [Linux 빌드 안내](../docs/development/build.md#linux-实验版)(중국어)을 참고하세요.

<a id="keyboard-shortcuts"></a>

## 🔑 바로 가기 키

| 작업 | 키 |
| --- | --- |
| 프로세스 검색 열기 | <kbd>Ctrl</kbd>+<kbd>F</kbd> |
| 클립보드 첫 줄 붙여넣기 | <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| 현재 검색어 지우기 | <kbd>Ctrl</kbd>+<kbd>U</kbd> |
| 검색 입력 완료 | <kbd>Enter</kbd> |
| 메뉴 닫기 또는 검색 종료 | <kbd>Esc</kbd> |

<a id="privacy"></a>

## 🔒 권한 및 개인정보

Linux용 Argus는 기본으로 일반 사용자 권한의 로컬 읽기 전용으로 동작하며 원격 측정이나 자동 충돌 보고를 포함하지 않습니다. [개인정보 처리방침](../PRIVACY.md#english)을 참고하세요.

<a id="documentation"></a>

## 📚 문서

- [Linux 빌드 안내](../docs/development/build.md#linux-实验版)(중국어)
- [개인정보 처리방침](../PRIVACY.md#english)
- [서드파티 고지](../THIRD-PARTY-NOTICES.txt)

## 🙏 감사의 글

[GPUI](https://www.gpui.rs/), [serde_json](https://github.com/serde-rs/json) 및 원본 [Argus](https://github.com/Ray-lea/Argus) 프로젝트를 기반으로 구축되었습니다.

## 📄 라이선스

[GNU Affero General Public License](../LICENSE) 버전 3 이상(`AGPL-3.0-or-later`)으로 배포됩니다.

<div align="center">
<br>
<sub>Argus · Linux 작업 관리자 · © 2026 Argus contributors</sub>
</div>
