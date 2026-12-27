# Hybrid Positioning

[English](README.md) · **한국어**

Hybrid Positioning은 **측정 시각이 있는 관측값으로 위치와 높이를 추정하는 경량 Rust 라이브러리**입니다. 기기가 확인한 위치, 이동량, 기압이나 높이를 넣으면 지금 쓸 수 있는 좌표와 각 값의 측정 시각, 값을 갱신하거나 보류한 이유를 알려 줍니다.

- **로컬 XYZ**는 한 기준점에서 동쪽(X), 북쪽(Y), 위쪽(Z)으로 얼마나 이동했는지 미터로 나타냅니다.
- **지리 좌표**는 WGS 84 위도와 경도를 도 단위로 표시합니다. 해발고도(MSL)를 구할 근거가 있으면 미터 단위로 함께 제공합니다.
- **일부 값만 확인될 때**는 유효한 축만 따로 제공합니다. 절대 좌표를 몰라도 상대 이동은 계산할 수 있습니다. 알 수 없는 값은 `null`입니다.

코어는 외부 라이브러리 없이 고정 크기 메모리로 오프라인에서 동작합니다. 앱이 권한을 확인하고 관측값을 전달합니다. 인터넷이 연결됐다는 사실이나 GPS 신호가 끊겼다는 사실만으로는 이동량을 알 수 없습니다.

## 관측값 네 개로 확인하기

Rust 1.85 이상과 네이티브 링커를 준비한 뒤 저장소 최상위 폴더에서 실행합니다. 첫 빌드 때는 Cargo가 의존성을 내려받을 수 있습니다.

```sh
cargo run --locked -q -p hp-replay -- examples/replay/xyz.jsonl
```

[합성 입력](examples/replay/xyz.jsonl)의 시작점은 북위 37도, 동경 127도, 해발 50m입니다. 표의 각 행은 출력 한 줄에 해당합니다.

| 시각 | 입력 | 로컬 XYZ (m) | 판정 근거 |
| --- | --- | --- | --- |
| 1초 | 확인된 3차원 위치 | (0, 0, 0) | 현재 위치를 원점으로 정합니다. |
| 1초 | 기압 100,000Pa | (0, 0, 0) | 이 기압을 해발 50m의 기준값으로 연결합니다. |
| 2초 | 동쪽 3m, 북쪽 4m 이동 | `null` | XY는 갱신됐지만 마지막 높이는 1초 전 값입니다. 기본 허용 시차인 250ms를 넘어서 XYZ 결합을 보류합니다. |
| 2초 | 기압 99,964Pa | (3, 4, 3.037) | 두 측정 시각이 일치합니다. 추정 해발고도는 **53.037m**입니다. |

마지막 줄의 추정 위치는 북위 37.00003604도, 동경 127.00003370도입니다. **Z는 시작점부터의 높이 변화량**입니다. 기압 계산은 주변 대기 상태가 안정적이라고 가정합니다. 소수점 자릿수는 계산 과정을 보여 주기 위한 것이며 실제 측위 정확도는 현장 시험이 필요합니다.

저장소를 내려받아 [tools/viewer/index.html](tools/viewer/index.html)을 열면 다른 합성 예제도 직접 재생할 수 있습니다. [오프라인 뷰어](docs/viewer.md)는 한국어와 영어를 지원하며 `hp-replay`의 일반 JSONL **출력 파일**을 읽습니다. [단일 HTML 버전](docs/viewer.md#optional-single-file-version-with-the-rust-engine)은 WebAssembly로 원본 관측값을 브라우저에서 직접 계산할 수도 있습니다.

![합성 경사로 예제에서 시간에 따른 수평 이동과 해발고도를 표시한 뷰어](docs/images/replay-ko.png)

*뷰어의 별도 경사로 예제에는 수평·수직 이동량을 입력했습니다. 회색 구간은 높이를 표시할 근거가 없는 시점입니다.*

## 근거가 부족하면 어떻게 되나요?

| 상황 | 처리 방식 |
| --- | --- |
| [과거 좌표가 뒤늦게 도착](examples/replay/parking.jsonl) | 2초에 측정한 위치가 12초에 도착해도 9초에 측정한 최신 위치를 덮어쓰지 않습니다. |
| [장거리 이동 후 새 구간 시작](examples/replay/arrival.jsonl) | 초기화하면 출발지 좌표와 기압 기준이 지워집니다. 도착지의 절대 위치는 새 근거가 있어야 표시합니다. |
| [보행 또는 차량 이동](examples/replay/indoor.jsonl) | 확인한 진행 방향과 보폭·걸음 수 또는 측정한 거리로 이동량을 계산합니다. 방향 오차가 커져 한도를 넘으면 절대 좌표를 보류합니다. |
| [복구 직후 좌표가 튐](examples/replay/controls.jsonl) | `--confirm-speed-mps 4`를 켜면 초당 4m를 이동 속도 상한으로 삼아 연속 관측을 확인합니다. 이동 수단에 맞게 값을 정하세요. |
| [일부 축만 측정 가능](examples/replay/axes.jsonl) | 수평과 수직을 별도로 만료하거나 보류합니다. 측정 시각이 맞아도 원점이 다르면 로컬 XYZ로 합치지 않습니다. |
| [권한 철회](examples/replay/privacy.jsonl) | 세션의 관측값을 비웁니다. 권한을 다시 허용해도 이전 위치가 복원되지 않습니다. |
| 구역이나 통신 경로만 추정 가능 | 구역 후보까지만 표시합니다. 인터넷 응답 시간만으로 위도·경도·고도를 만들지 않습니다. |

## 연동과 검증

| 목적 | 관련 자료 |
| --- | --- |
| Rust 라이브러리 사용 | [XYZ 예제](examples/xyz.rs) · [판정 규칙·한계·단위](docs/engine.md) |
| 네이티브 라이브러리 호출 | [C 헤더](include/hybrid_positioning.h) · [ABI v2와 v1 호환성](docs/c-api.md) · [C 예제](examples/c/smoke.c) |
| 기기별 연동 | [Android AAR와 Kotlin 예제](docs/android.md) · [iOS XCFramework](docs/bindings.md#build-the-ios-xcframework) · [Swift와 C#](docs/bindings.md) |
| 판정 재현 | [JSONL 형식과 명령어](docs/replay.md) · [합성 기록](examples/replay/) · [기대 결과](examples/expected/) |
| 거리 관측으로 위치 계산 | [보정된 위성 의사거리와 위치를 아는 주변 기준점](docs/solvers.md) |
| 현지 자료 활용 | [무선 지문·통신 경로 후보·지형·층 판정](docs/site.md) |
| 지연 도착의 영향 확인 | [실제 수신 순서와 지연이 없다고 가정한 사후 판정 비교](docs/evaluation.md#separate-delivery-time-from-hindsight) |
| 버전별·단절 구간별 비교 | [CSV 변환·기준 경로 비교·신호 가림 시험](docs/evaluation.md) |

```sh
cargo run --locked --example xyz
cargo test --locked --workspace
cargo build --locked --release --workspace
python tests/check_native.py target/release
python tests/verify_examples.py target/release
```

**범위와 개인정보 보호** · 기본 독립 모드는 검증한 기준점, 위성 관측으로 계산한 위치, 현지 무선 자료로 확인한 위치를 받습니다. 단말 GNSS와 시스템 위치는 별도 비교 모드로 분리합니다. 절대 좌표마다 신뢰할 수 있는 기준이 필요합니다. IP만으로 임의의 기기를 찾거나 원시 전파를 해독할 수 없으며 장시간 단절 중 추적을 보장하지 않습니다. 선택 계산 모듈과 뷰어, 평가 도구는 코어와 분리되어 있습니다.

실제 관측 기록, 현지 자료와 재생 결과는 Git에서 제외한 `local/`에 보관하세요. 전체 출력에는 장소와 이동 경로가 드러날 수 있습니다. 권한을 철회해도 이미 저장한 파일과 이전 출력은 남습니다.

[검증 및 현장 시험 절차](docs/verification.md)와 [0.1.0 이후 변경 사항](CHANGELOG.md)에서 재현 방법과 이전 버전 호환성을 확인할 수 있습니다.

## 라이선스

[Apache License, Version 2.0](LICENSE) · Copyright 2026 [timmy518](https://github.com/timmy518).
