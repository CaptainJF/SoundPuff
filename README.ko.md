<p align="center"><img src="docs/banner.png" alt="SoundPuff" width="100%"></p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.ja.md">日本語</a> | <b>한국어</b>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/github/v/release/CaptainJF/SoundPuff?color=ff5500&label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS-333" alt="Platform">
  <img src="https://img.shields.io/badge/built%20with-Rust-b7410e?logo=rust" alt="Rust">
</p>

<p align="center">
  Rust(egui)로 만든 가벼운 Windows·macOS용 SoundCloud 데스크톱 클라이언트입니다.<br>
  <sub>비공식 앱이며 SoundCloud와는 관계가 없습니다.</sub>
</p>

<p align="center">
  <a href="https://github.com/CaptainJF/SoundPuff/releases/latest"><img src="https://img.shields.io/badge/%EC%B5%9C%EC%8B%A0%20%EB%B2%84%EC%A0%84%20%EB%8B%A4%EC%9A%B4%EB%A1%9C%EB%93%9C-ff5500?style=for-the-badge&logo=github&logoColor=white" alt="최신 버전 다운로드" height="40"></a>
  <a href="https://github.com/CaptainJF/SoundPuff/releases"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fcaptainjf.github.io%2FSoundPuff%2Fdownloads.json&style=for-the-badge&label=%EC%B4%9D%20%EB%8B%A4%EC%9A%B4%EB%A1%9C%EB%93%9C&labelColor=1f1f1f&color=ff5500" alt="총 다운로드" height="40"></a>
</p>

<p align="center"><img src="docs/player.gif" alt="비주얼라이저가 있는 재생 화면" width="90%"></p>

## 할 수 있는 것

| | |
|---|---|
| 🎨 **모양** | 테마(라이트/다크/기기 설정에 맞추기), 원하는 배경(이미지·GIF·동영상·Wallpaper Engine) |
| 🎧 **재생** | 비주얼라이저, 입체 음향(3D), 취침 타이머, 커버 옆에 댓글과 가사 |
| 🎚️ **사운드** | 재생 속도(슬로우~나이트코어), 이퀄라이저(저음·보컬·고음 등), 곡 사이 크로스페이드 |
| 📻 **이어서 재생** | 대기열이 끝나면 비슷한 곡을 자동으로 재생 |
| 🌊 **파형** | SoundCloud 스타일의 파형 탐색 바와 해당 시간 위치에 나오는 댓글(켜기·끄기 가능) |
| 🪟 **미니 플레이어** | 가로형 또는 정사각형의 작은 플레이어, 항상 위에 표시 가능 |
| 🔗 **링크** | 설명란과 댓글의 @멘션과 링크 열기 (SoundCloud 링크는 앱 안에서) |
| ⬇️ **다운로드** | 곡을 음악 폴더에 저장 |
| 🎮 **Discord** | 재생 중인 곡을 Discord 프로필에 표시 (Rich Presence) |
| 🌐 **언어** | 한국어/일본어/영어 표시 전환 |
| 🔄 **업데이트** | GitHub Releases를 확인해 자동으로 업데이트(SHA-256으로 검증) |
| 🪶 **가벼움** | Rust로 만든 네이티브 앱으로, 브라우저를 내장하지 않습니다 |

<p align="center"><img src="docs/profile.png" alt="아티스트 페이지" width="90%"></p>

## 사용법 영상

다운로드부터 기본 사용법까지 약 40초로 소개합니다 (음성 포함).

https://github.com/user-attachments/assets/23280f67-3c8a-47ef-9932-7c2c86df0b4a

## 설치

**Windows(10/11):** [Releases](https://github.com/CaptainJF/SoundPuff/releases/latest)에서 `SoundPuff-setup-<버전>.exe`를 다운로드해 실행하세요.
설치 없이 쓰려면 `SoundPuff.zip`을 풀고 `SoundPuff.exe`를 실행합니다.

> **"Windows의 PC 보호"** 가 나오면 **"추가 정보" → "실행"** 을 누르세요. 유료 코드 서명을 하지 않아서 나오는 표시입니다. 소스는 모두 공개되어 있으며, `SHA256SUMS.txt`로 다운로드한 파일을 확인할 수 있습니다.

**macOS(11 이상, Apple 실리콘·Intel 모두 지원):** `SoundPuff-macos.zip`을 다운로드해 풀고 `SoundPuff.app`을 응용 프로그램 폴더로 옮깁니다. Apple 서명이 없으므로 처음 한 번만 오른쪽 클릭 → "열기"로 실행하세요.

> macOS 15 이상에서 "열 수 없습니다"가 나오면 **시스템 설정 → "개인정보 보호 및 보안"** 을 아래로 스크롤해 SoundPuff 옆의 **"그래도 열기"** 를 누르세요.

## 빌드

```
cargo build --release
iscc installer\SoundPuff.iss
```
