# Hybrid Positioning

[English](README.md) · **한국어**

차가 터널에 들어가면 지도 위의 점을 언제까지 움직여도 될까요? Hybrid Positioning은 확인된 기준 좌표와 이후 이동량, 각각의 오차를 바탕으로 **언제까지 좌표를 표시할 수 있는지, 언제 상대 이동만 표시해야 하는지, 그 판단이 왜 바뀌었는지** 알려 줍니다.

Rust 코어는 인터넷 연결 없이 동작합니다. 세션마다 고정된 크기의 상태를 유지하며 외부 라이브러리에 의존하지 않습니다. Rust에서 직접 쓰거나 [C API](docs/c-api.md)로 연결할 수 있고, PC에서는 기록을 재생할 수 있습니다. JSON 처리는 재생 도구가 맡습니다.

## 터널 통과 예제 실행하기

Rust 1.85 이상과 Cargo, 운영체제에 맞는 링커가 필요합니다. 저장소 루트에서 다음 명령을 실행하면 [같은 합성 주행 기록](examples/replay/tunnel.jsonl)을 두 가지 설정으로 한 번에 비교합니다.

```sh
cargo run --locked -p hp-replay -- --compare-gap-ms 2000 examples/replay/tunnel.jsonl
```

1초에 첫 좌표를 확인하고 5초까지 동쪽으로 총 12m 이동합니다. 두 설정에 들어간 측정값은 같습니다.

| 시각 | 입력 | 기본 한도 30초 | 한도 2초 |
| --- | --- | --- | --- |
| 1초 | 기준 좌표 확인 | `confirmed` | `confirmed` |
| 2초 | 동쪽으로 3m 이동 | `estimated` | `estimated` |
| 5초 | 동쪽으로 9m 더 이동 | `estimated` · 누적 오차 7m | `relative` · 좌표 없음 |
| 32초 | 추가 관측 없음 | `unknown` · 추정 시간 초과 | `unknown` · 관측 만료 |
| 33초 | 새 좌표 확인 | `confirmed` | `confirmed` |

비교 결과에는 좌표를 제외하고 시각과 상태, 판단 사유를 표시합니다. 좌표와 오차까지 확인하려면 아래처럼 기본 설정으로 실행하세요. 처음 빌드할 때는 Rust 패키지를 내려받을 수 있습니다. 빌드한 프로그램은 오프라인에서도 실행됩니다.

```sh
cargo run --locked -p hp-replay -- examples/replay/tunnel.jsonl
```

## 관측이 끊기거나 뒤늦게 들어오면

- **늦게 도착한 좌표** · [주차장 예제](examples/replay/parking.jsonl)에서는 2초에 측정한 도로 좌표가 12초에 도착합니다. 엔진은 9초에 확인한 입구 좌표와 원래 측정 시각을 유지합니다.
- **새 여정** · [장거리 비행 후 초기화](examples/replay/arrival.jsonl)하면 출발지 좌표와 기압 기준이 지워집니다. 통신이 다시 연결돼도 현지 관측이 들어와야 좌표가 생깁니다.
- **권한과 충돌** · [권한을 철회](examples/replay/privacy.jsonl)하면 모든 관측값을 비웁니다. 다시 허용해도 이전 위치는 복원되지 않습니다. 수평 위치가 서로 모순된다는 신호를 받으면 새 좌표를 확인하거나 초기화할 때까지 수평 위치 표시를 보류합니다.
- **높이** · 기압으로는 상대적인 높이 변화를 구합니다. 평균 해수면 기준 고도는 기준 좌표와 함께 받은 경우에만 표시합니다. 층수는 추정하지 않습니다.

## 연결과 시험

| 구성 요소 | 시작하기 |
| --- | --- |
| Rust 라이브러리 | [짧은 단절 예제](examples/short_gap.rs) · [판단 규칙과 단위](docs/engine.md) |
| C ABI v1 | [헤더](include/hybrid_positioning.h) · [C 예제](examples/c/smoke.c) · [빌드 방법](docs/c-api.md) |
| JSONL 재생기 | [입출력과 옵션](docs/replay.md) · [합성 기록](examples/replay/) |

```sh
cargo run --locked --example short_gap
cargo test --locked --workspace
cargo build --locked --release -p hp-ffi
```

**0.1.0의 범위** · 호출 측에서 권한과 기준 좌표의 출처를 확인하고, 두 관측 사이의 동서·남북 이동량과 시각을 전달합니다. 단말 센서 연결, 원시 위성 신호 처리, 무선 지문 DB, 신호 충돌 자동 탐지는 아직 구현하지 않았습니다. 예제는 합성 자료로 판단 규칙을 시험하며 실제 측위 정확도와 배터리 소모는 아직 측정하지 않았습니다.

**개인정보** · 전체 재생 결과에는 위치가 포함될 수 있습니다. 실제 입력과 출력은 Git에서 제외한 `local/` 디렉터리에 보관하세요. 권한을 철회해도 기존 파일이나 이미 출력한 내용은 지워지지 않습니다.

## 라이선스

Hybrid Positioning은 [아파치 라이선스 2.0](LICENSE)에 따라 배포됩니다. SPDX 식별자는 `Apache-2.0`입니다.

Copyright 2026 [timmy518](https://github.com/timmy518).
