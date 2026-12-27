# Hybrid Positioning

**English** · [한국어](README.ko.md)

When a vehicle enters a tunnel, how long should an app keep drawing a moving dot? Hybrid Positioning takes a verified fix, subsequent movement and their error bounds. It reports **when a coordinate is still usable, when only local movement is supported, and why the decision changed**.

The Rust core works offline with fixed-size session state and no third-party dependencies. Use it directly, call the [C API](docs/c-api.md), or replay a recording on a PC. The JSON parser lives in the replay tool.

## Try a tunnel crossing

Use Rust 1.85 or newer with Cargo and a native linker. From the repository root, run the same [synthetic trip](examples/replay/tunnel.jsonl) under two policies in a single pass.

```sh
cargo run --locked -p hp-replay -- --compare-gap-ms 2000 examples/replay/tunnel.jsonl
```

The first fix arrives at 1 s. By 5 s the vehicle has moved 12 m east. Both policies saw exactly the same measurements.

| Time | Event | Default limit of 30 s | Limit of 2 s |
| --- | --- | --- | --- |
| 1 s | Verified fix | `confirmed` | `confirmed` |
| 2 s | 3 m east | `estimated` | `estimated` |
| 5 s | Another 9 m east | `estimated` with 7 m accumulated error | `relative` with no coordinate |
| 32 s | No new observations | `unknown` · `gap_exceeded` | `unknown` · `stale` |
| 33 s | New fix | `confirmed` | `confirmed` |

Comparison output shows timestamps, states and reasons without coordinates. Run the default policy alone for the full values. The first build may download Rust dependencies. The compiled program runs offline.

```sh
cargo run --locked -p hp-replay -- examples/replay/tunnel.jsonl
```

## What happens when data goes missing?

- **Late fix** · In the [parking example](examples/replay/parking.jsonl), a road fix measured at 2 s arrives at 12 s. The newer entrance fix measured at 9 s stays in place with its original timestamp.
- **New trip** · A [reset after a flight](examples/replay/arrival.jsonl) clears the departure point and pressure reference. Reconnecting alone supplies no coordinate.
- **Permission and conflict** · [Revocation](examples/replay/privacy.jsonl) clears all readings. Granting permission starts empty. Conflicting evidence holds horizontal output until a fresh fix or reset.
- **Height** · Pressure gives relative height change. Mean sea level height comes only from an explicit fix. Neither implies a floor number.

## Integrate and test

| Component | Start here |
| --- | --- |
| Rust library | [Short-gap example](examples/short_gap.rs) · [Policy and units](docs/engine.md) |
| C ABI v1 | [Header](include/hybrid_positioning.h) · [C example](examples/c/smoke.c) · [Build instructions](docs/c-api.md) |
| JSONL replay | [Input, output and flags](docs/replay.md) · [Synthetic recordings](examples/replay/) |

```sh
cargo run --locked --example short_gap
cargo test --locked --workspace
cargo build --locked --release -p hp-ffi
```

**Scope of 0.1.0** · The host verifies permission and fix provenance, supplies complete east/north increments and advances time. Device adapters, raw satellite processing, radio databases and automatic conflict detection are outside this version. The examples test decisions with synthetic data. Field accuracy and battery use remain unmeasured.

**Privacy** · Full replay output can contain locations. Keep real inputs and outputs in the ignored `local/` directory. Revocation cannot erase files or earlier output.

## License

Hybrid Positioning is licensed under the [Apache License, Version 2.0](LICENSE) (`Apache-2.0`).

Copyright 2026 [timmy518](https://github.com/timmy518).
