# Metra

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · **한국어** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md)

## 소프트웨어 소개

**AI 코딩 사용량을 한눈에.**

Cursor, Codex, Claude Code, Antigravity CLI(`agy`)의 한도, 토큰 수, 비용을 데스크톱 한쪽에서 확인하세요. **macOS, Windows, Linux**를 지원합니다.

- **작업 흐름을 그대로.** 버블을 자유롭게 이동하거나 화면 가장자리에 접어 두고, 상태 표시줄 모드도 사용하세요.
- **여러 도구를 한곳에서.** 남은 한도와 초기화 시간, 사용량을 빠르게 확인하세요.
- **취향에 맞게.** 서비스 순서, 레이블, 색상, 갱신 주기를 설정하세요. 7개 언어와 자동 감지를 지원합니다.

데스크톱 UI는 GPUI와 GPUI Kit를 사용하며 WebView 런타임이 필요하지 않습니다.

| 사용량 상세 | 표시 설정 |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="사용량 상세" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="표시 설정" width="320"> |

현재 인터페이스를 가상 사용량으로 보여 줍니다. 실제 계정 정보는 포함하지 않습니다. 표시되는 정보는 서비스와 로그인 방식에 따라 다릅니다.

## 사용 방법

**[최신 버전 다운로드](https://github.com/eyotang/Metra/releases/latest)**

| 시스템 | 파일 | 설치 방법 |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | DMG를 열고 Metra를 Applications로 드래그하세요. |
| Windows x64 | `*-windows-x64-setup.exe` | 설치 프로그램을 실행하거나 포터블 EXE를 사용하세요. |
| Linux x64 | `*-linux-x64.deb` | `sudo apt install ./Metra-*-linux-x64.deb`로 설치하세요. |

macOS: Applications로 옮긴 뒤 처음 실행하기 전에 다음 명령으로 격리 속성을 제거하세요.

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

임시 서명 버전에서 Developer ID로 서명한 버전으로 업데이트하면 키체인이 접근 권한을 다시 요청할 수 있습니다. Metra에 대해 **항상 허용**을 선택하면 같은 개발 팀이 서명한 후속 버전에서도 해당 항목의 권한이 유지됩니다.

Metra는 시작할 때 설치된 도구를 검색합니다. **설정**에서 도구 이름 옆의 **로그인**을 누르고 안내에 따라 로그인하면 Metra가 자동으로 다시 확인합니다. 새 도구를 설치한 후에는 **도구 다시 검색**을 누르세요.

사용량 패널에는 로그인한 모든 도구가 표시됩니다. 각 도구는 한 번만 추가되며 로그아웃하거나 삭제해도 기존 순서, 레이블, 색상이 유지됩니다.

**설정 → 서비스 표시**에서 버블과 상태 표시줄에 표시할 서비스를 선택하세요. 선택을 해제한 서비스도 Metra가 자동으로 감지해 사용량 패널에 표시합니다. 다시 시작해도 선택한 설정이 유지됩니다.

버블을 클릭하면 사용량이 표시됩니다. 정확한 Cursor 사용량이 필요하면 설정에서 **Cursor 개인 호환 모드**를 켜고 로컬 인증 정보 읽기에 동의하세요.

버블을 드래그해 위치를 바꿀 수 있으며, Windows에서는 다른 모니터로도 옮길 수 있습니다. 기본적으로 버블을 놓으면 현재 모니터의 가장자리로 미끄러지며 접힙니다. **자동 도킹**을 끄면 다시 시작해도 꺼진 상태가 유지됩니다.

설정에서 언어, 갱신 주기, 자동 시작을 변경하세요. 패널을 닫아도 백그라운드에서 실행됩니다. 종료는 설정이나 트레이 메뉴를 사용하세요.

Metra는 시작할 때와 실행 중 하루에 한 번 업데이트를 확인합니다. 먼저 Cloudflare의 `/metra/latest.json`에서 Metra 업데이트 정보를 가져오고, 실패하면 GitHub Releases에서 같은 파일을 가져옵니다. 양쪽 모두 실패하면 5분, 10분, 20분 간격으로 재시도하며, 서버가 더 긴 대기 시간을 지정하면 그 시간을 따릅니다. 세 번 모두 실패하면 24시간 후에 다시 자동으로 확인합니다.

백그라운드에서 새 버전을 발견하면 버블의 점, 트레이 메뉴 항목, 배너로만 알려 줍니다. 사용량 패널에서 **업데이트 확인**을 누르면 새 버전을 찾는 즉시 다운로드가 시작되고 그 자리에서 진행률과 속도를 확인할 수 있습니다. 이미 최신 버전이면 패널 하단에 6초 동안 안내 메시지가 표시됩니다.

서명 검증이 끝나면 Windows x64 설치 버전에서는 **지금 다시 시작**을 눌러 업데이트를 적용하세요. macOS와 Linux x64에서는 **패키지 열기**로 다운로드 폴더의 DMG 또는 DEB 파일을 열어 직접 설치하세요. Windows x64 포터블 버전에서는 **폴더에서 보기**를 눌러 같은 폴더에 있는 새 EXE 파일을 확인할 수 있습니다. **취소**를 누르면 다운로드한 업데이트가 삭제됩니다. 해당 버전에 맞는 서명된 패키지가 없으면 GitHub 릴리스 페이지가 열립니다.

[Linux 설정](docs/linux.md) · [Omarchy 위젯](integrations/omarchy/README.md)

## 개발 및 기여 가이드

**Node.js 24+**, **안정 버전 Rust**와 아래 시스템 도구를 준비하세요. 저장소를 Fork하고 자신의 Fork를 복제한 뒤 루트에서 실행하세요.

| 시스템 | 개발 도구 |
| --- | --- |
| macOS | Xcode 명령줄 도구 |
| Windows | Visual Studio C++ 빌드 도구, Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

PR 제출 전 확인:

```sh
npm run check
npm test
npm run test:ui
```

UI는 `desktop-gpui/src/`, 수집 로직은 `src/providers/`, 갱신 로직은 `src/service.rs`에서 시작하세요. `METRA_CONFIG_DIR`로 테스트 설정을 분리할 수 있습니다.

Metra는 `agy usage --json`으로 Antigravity 한도를 조회합니다. 특정 `agy` 실행 파일을 사용하려면 `METRA_AGY_PATH`에 전체 경로를 지정하세요.

PR은 한 가지 문제에 집중하고 이유, 변경 내용, 검증 방법을 설명하세요. UI 변경에는 스크린샷을 첨부하고, 관련 번역과 README는 7개 언어를 함께 갱신하세요.

macOS에서는 가져온 Cursor 로그인 토큰을 Metra 전용 시스템 키체인 항목과 메모리에 저장합니다. 로컬 토큰이 바뀌거나 인증이 만료되면 다시 가져오며, Cursor에서 로그아웃하거나 호환 모드를 끄면 캐시를 삭제합니다. Cursor 복호화 키는 복사하지 않으며 인증 정보를 설정 파일이나 로그에 기록하지 않습니다.

Cursor 사용량은 CLI 로그인을 우선 사용하며, 사용할 수 없거나 인증에 실패하면 데스크톱 앱으로 전환합니다. Windows에서는 현재 Windows 계정으로 데스크톱 앱의 토큰을 복호화합니다. 복호화에 실패하면 오류를 표시하고 마지막으로 읽어 온 사용량을 유지합니다.

macOS 로컬 설치는 최초에 `npm run setup:local-signing`을 실행한 뒤 `npm run build`와 `npm run install:local`을 실행하세요. 업데이트에서도 같은 서명 ID를 사용해 키체인 접근 권한을 Metra에 연결합니다.

[빌드·패키징·수집기 참고](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[MIT 라이선스.](LICENSE)
