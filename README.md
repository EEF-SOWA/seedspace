# Seedspace

**한국어** | [English](README.en.md)

EON Audio의 시드(seed) 기반 리버브 및 딜레이 플러그인으로, VST3, CLAP 및 스탠드얼론 앱을 제공합니다. 0부터 9999까지의 시드 값이 공간의 숨겨진 구조를 결정합니다. 여덟 개의 에코 경로 길이, 스테레오 필드 내 위치, 각 경로가 어두워지는 속도, 그리고 각 경로가 이동할 수 있는 피치가 시드로부터 만들어집니다. 노브로 그 공간의 크기, 잔향 길이, 밀도와 움직임을 조절하며, 같은 시드는 항상 같은 공간을 그려냅니다.

<p align="center"><img src="docs/seedspace-ui.png" width="860" alt="Seedspace 에디터: 왼쪽에 시드와 스페이스 맵, 중앙에 대형 Size, Decay, Mix 노브, 그리고 Space, Random, Sound, Output 노브가 배치된 화면"></p>

*이 스크린샷은 시드 2961, Prism 70 % 설정으로 플러그인 자체 UI 코드가 렌더링한 화면입니다.*

## 다운로드

**[최신 릴리스 받기](https://github.com/EEF-SOWA/seedspace/releases/latest)**

- **macOS**(Apple silicon): `Seedspace-macOS.zip` (VST3, CLAP, 스탠드얼론 앱). `.vst3`는 `~/Library/Audio/Plug-Ins/VST3/`, `.clap`은 `~/Library/Audio/Plug-Ins/CLAP/`, `.app`은 `/Applications/`에 복사하세요.
- **Windows x64**: `Seedspace-Windows-x64.zip`. `.vst3`는 `C:\Program Files\Common Files\VST3\`, `.clap`은 `C:\Program Files\Common Files\CLAP\`에 복사하세요. `.exe`는 설치 없이 바로 실행할 수 있습니다. 아직 Windows 호스트에서 테스트하지 않았습니다.

macOS 빌드는 ad-hoc 서명만 되어 있고 공증되지 않아 처음에 차단될 수 있습니다. 해결 방법과 전체 설치 경로는 ZIP 안의 `INSTALL.txt`를 참고하세요.

- **노브 하나로 에코에서 리버브까지**: Diffuse가 0 %이면 독립된 여덟 개의 에코를, 100 %이면 조밀한 리버브 테일을 만듭니다.
- **Space map**: 각 스포크(살)는 하나의 에코 경로를 나타냅니다. 길이는 딜레이 타임, 각도는 패닝, 색상은 댐핑(노란색은 오래 지속, 파란색은 빠르게 감쇠)을 뜻합니다. 링이 표시된 경로는 Prism으로 피치 시프트가 적용되는 경로입니다.
- **범위 제한 주사위(Dice)**: 각 노브마다 개별 랜덤 범위와 잠금(lock)을 지정할 수 있어, 원하는 영역 안에서만 탐험할 수 있습니다.
- **11개의 프리셋**: Small Room부터 Shimmer Cathedral까지 제공되며, 프리셋 변경 시 Out 값은 바뀌지 않습니다.

## 신호 흐름

```text
in ──┬────────────────────────────────────────────────────────────── dry ──┐
     └─ 3-step diffuser ─► 8 delay lines ─► Tone / Low Cut ─► Prism ─┬─ wet ┴─ Mix ─ Out ─► out
                             ▲                                       │
                             └── limiter ◄ Shimmer ◄ mixing matrix ◄─┴─► Tune resonators ─► wet
```

엔진은 프레임워크 독립 크레이트 [`dsp/`](dsp/src/lib.rs)에 구현된 FDN(Feedback Delay Network)입니다.

- **Lines**: 4-point Hermite 보간으로 읽는 8개의 프랙셔널 딜레이 라인. Geometry는 라인 길이를 Size의 음악적 분수(1, 3/4, 2/3, 1/2 …)에서 시드가 생성한 길이로 이동시킵니다.
- **Matrix**: 모든 각도에서 에너지를 보존하는 회전 행렬. Diffuse는 믹싱 없음에서 완전한 Hadamard 믹스까지 전환하며, 3단계 입력 디퓨저도 함께 페이드인합니다.
- **Decay**: 각 라인의 피드백 게인을 길이에 맞춰 계산하므로 Decay 값이 T60이 됩니다. Material은 경로마다 잔향 길이와 밝기 차이를 만듭니다.
- **Pitch**: Prism은 개별 라인을 한 옥타브 위/아래, 5도, 4도, 옥타브+5도로 시프트하거나 역재생합니다. Shimmer는 8개의 매트릭스 출력 중 2개를 매 패스마다 한 옥타브 올립니다.
- **Tune**: Key의 마이너 펜타토닉 스케일 음정에 맞춘 6개의 콤 레조네이터로, 음정은 시드가 선택합니다.
- **Level**: 입력 메이크업이 Decay 설정이 바뀌어도 지속음의 레벨을 비슷하게 유지하며, 루프 내부와 웨트 출력의 소프트 리미터는 풀스케일의 절반 이하에서는 투명하게 동작합니다.

시드나 Key를 바꾸면 클릭을 방지하기 위해 웨트 신호를 25 ms씩 페이드아웃 후 페이드인합니다. 버퍼는 호스트가 플러그인을 시작할 때 한 번만 할당되며, 보고되는 레이턴시는 0입니다.

## 조작법

| 컨트롤 | 범위 | 기본값 | 기능 |
|---|---|---|---|
| Size | 10–2000 ms | 120 ms | 가장 긴 에코 경로의 길이 |
| Decay | 0.1–30 s | 3 s | 테일이 60 dB 감쇠하는 데 걸리는 시간 |
| Mix | 0–100 % | 30 % | equal-power 드라이/웨트 비율 |
| Sync | Off / On | Off | Size를 호스트 템포에 동기화 (템포 미제공 시 120 BPM), 10–2000 ms 범위 제한 |
| Division | 1/2, 1/4, 1/8, 1/16; 1/4와 1/8은 점음표 및 셋잇단음표 포함 | 1/8 | Sync에 사용하는 음표 길이 |
| **Space** | | | |
| Diffuse | 0–100 % | 85 % | 분리된 에코에서 조밀한 리버브까지 조절 |
| Tone | 500 Hz–20 kHz | 8 kHz | 루프 내부 고역 댐핑 |
| Low Cut | 20–1000 Hz | 80 Hz | 루프 내부 저역 댐핑 |
| Width | 0–100 % | 100 % | 웨트 신호의 모노 ~ 풀 스테레오 폭 |
| **Random** | | | |
| Seed | 0–9999 | 1234 | 공간 구조 자체를 결정하는 시드 |
| Geometry | 0–100 % | 60 % | 경로 길이를 음악적 분수에서 시드 고유 비율로 전환 |
| Material | 0–100 % | 30 % | 경로 간 잔향 길이와 밝기 차이 정도 |
| Motion | 0–100 % | 15 % | 경로 길이의 완만한 무작위 드리프트 |
| Scatter | 0–100 % | 0 % | 경로가 무작위로 더 짧은 길이로 점프 |
| **Sound** | | | |
| Prism | 0–100 % | 0 % | 피치 시프트 및 역재생 경로를 하나씩 도입 |
| Shimmer | 0–100 % | 0 % | 옥타브 업 피드백 |
| Tune | 0–100 % | 0 % | Key의 음정으로 테일을 공진 |
| Key | C–B | C | Tune에서 사용하는 마이너 펜타토닉 스케일의 근음 |
| Bloom | 0–100 % | 0 % | 연주 중 웨트 신호를 덕킹하고 멈춘 뒤 부풀어 오르게 함 |
| **Output** | | | |
| Out | −24 to +12 dB | 0 dB | 출력 게인 |
| Freeze | Off / On | Off | 새 입력을 차단하고 현재 테일을 감쇠 없이 유지 |

- **마우스**: 노브를 위아래로 드래그하며, Shift를 누르면 10배 세밀하게 조절됩니다. 마우스 휠 스크롤과 더블 클릭 초기화도 지원합니다.
- **키보드**: Tab으로 컨트롤 간 이동합니다. 노브나 주사위 핸들에서 화살표 키는 1 %(Shift와 함께 누르면 0.1 %) 단위로 조절하며, Key는 반음 단위로 이동합니다. Space 또는 Enter로 버튼이나 잠금을 누를 수 있습니다. 일부 호스트는 이 키 입력을 가로챌 수 있습니다.
- **Dice**: 시드와 잠겨 있지 않은 모든 노브를 주황색 범위 내에서 무작위로 굴립니다. 노브 주위의 두 핸들을 드래그해 범위를 설정할 수 있습니다. Mix, Out, Key는 기본적으로 잠겨 있으며, Freeze, Sync, Division은 랜덤 대상에서 제외됩니다.

## 지원 포맷 및 요구 사항

| 포맷 | 상태 |
|---|---|
| VST3, CLAP | macOS, Windows x64(호스트 테스트 전) |
| Standalone | macOS, Windows x64 (테스트용) |
| AU, AAX | 미제공 |

스테레오 및 모노 트랙을 지원합니다. 소스에서 빌드하려면 안정 버전(stable) Rust 툴체인이 필요하며, `scripts/make-pkg.sh` 실행에는 Xcode Command Line Tools도 필요합니다.

## 빌드 및 설치

```sh
cargo xtask bundle seedspace --release
```

`target/bundled/`에 `Seedspace.vst3`, `Seedspace.clap` 및 스탠드얼론 앱이 생성됩니다. 현재 macOS 사용자 계정용으로 플러그인을 설치하려면:

```sh
cp -R target/bundled/Seedspace.vst3 ~/Library/Audio/Plug-Ins/VST3/
cp -R target/bundled/Seedspace.clap ~/Library/Audio/Plug-Ins/CLAP/
```

또는 모든 사용자용 인스톨러 `dist/Seedspace-<version>.pkg`를 빌드하려면:

```sh
bash scripts/make-pkg.sh
```

인스톨러는 `/Library/Audio/Plug-Ins/VST3`와 `/Library/Audio/Plug-Ins/CLAP`에 플러그인을 설치하고, `/Library/Audio/Plug-Ins/Seedspace`에 라이선스 파일을 배치합니다.

## 테스트 및 검증

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
UPDATE_SCREENSHOT=1 cargo test --lib snapshot   # rewrites docs/seedspace-ui.png

pluginval --strictness-level 10 --validate target/bundled/Seedspace.vst3
clap-validator validate --only-failed target/bundled/Seedspace.clap
```

Linux에서 테스트하려면 X11, XCB, OpenGL, ALSA, JACK 개발 패키지도 필요합니다.

| 항목 | 환경 | 결과 |
|---|---|---|
| DSP & 에디터 테스트 (`cargo test --workspace`) | macOS arm64 & Linux x86_64 | Pass (60 passed, 0 failed) |
| Clippy (`cargo clippy --workspace --all-targets`) | macOS arm64 & Linux x86_64 | 이 코드 내 경고 없음; 고정된 nih-plug VST3 매크로에서 future-compatibility 경고 발생 |
| Release bundle (`VST3`, `CLAP`, standalone) | macOS arm64 & Linux x86_64 | 빌드됨 (Builds) |
| `pluginval --strictness-level 10` (VST3) | macOS arm64 | Pass |
| `clap-validator` (CLAP) | macOS arm64 | 30 passed, 4 failed, 10 skipped (실패 4건 모두 업스트림 `nih-plug` rev `de421011`의 알려진 CLAP 상태 버그) |
| DAW 로딩, 오토메이션, 상태 복원 및 키보드 포커스 | macOS | Pending |
| 청취 테스트 | macOS | Pending |

## 알려진 제한 사항

- 인스톨러는 arm64 전용이며 ad-hoc 서명만 되어 있고 공증(notarization)되지 않았습니다. 특히 다른 Mac에서는 macOS Gatekeeper가 차단할 수 있습니다.
- 푸시할 때 도는 CI는 macOS만 빌드하고, Windows는 릴리스 워크플로에서만 빌드합니다. Linux 빌드는 테스트용이며, Windows 빌드는 아직 호스트에서 테스트하지 않았습니다.
- 에디터 크기는 860 × 520으로 고정되어 있습니다.
- Tune은 마이너 펜타토닉 스케일만 지원합니다.
- 주사위 핸들과 노브 잠금 버튼은 다른 컨트롤보다 작습니다. 두 요소 모두 키보드 조작을 지원합니다.
- Diffuse가 0 %에 가깝고 Decay가 길면 지속음이 강하게 공진할 수 있습니다. 소프트 리미터가 웨트 신호를 풀스케일에서 제한합니다.

## 라이선스

Seedspace는 자유 소프트웨어입니다. Free Software Foundation이 공표한 GNU General Public License 버전 3 또는(선택에 따라) 그 이후 버전의 조건에 따라 재배포하거나 수정할 수 있습니다.

이 프로그램은 유용하게 사용될 수 있으리라는 희망에서 배포되지만, 상품성이나 특정 목적에의 적합성에 대한 묵시적 보증을 포함한 어떠한 형태의 보증도 제공하지 않습니다. 전문은 [LICENSE](LICENSE)를 참고하세요.

플러그인 프레임워크는 [nih-plug](https://github.com/robbert-vdh/nih-plug)이며, VST3 바인딩은 GPL-3.0입니다. 내장된 Noto Sans 서체는 SIL Open Font License 1.1을 따르며, 자세한 내용은 [assets/fonts/LICENSE](assets/fonts/LICENSE)를 참고하세요.
