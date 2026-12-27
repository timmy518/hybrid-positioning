# Hybrid Positioning

**English** · [한국어](README.ko.md)

Hybrid Positioning is a small Rust library for **estimating position and height from timestamped observations**. Give it a known location, measured movement, pressure or height readings. It reports which coordinates you can use, when each was measured and why a value changed or was withheld.

- **Local XYZ** measures east, north and up in meters from a common origin.
- **Geographic position** uses WGS 84 latitude and longitude in degrees, with mean sea level (MSL) height in meters when available.
- **Partial results** keep a valid axis usable on its own. Without an absolute reference you can still get relative movement. A missing value is `null`.

The core runs offline in fixed-size memory with no third-party dependencies. The host supplies the observations and handles permissions. A network connection or a loss of GPS signal alone gives the engine no measurement of motion.

## Try it with four observations

With Rust 1.85+ and a native linker, run this from the repository root. Cargo may need the network for the first build.

```sh
cargo run --locked -q -p hp-replay -- examples/replay/xyz.jsonl
```

The [synthetic input](examples/replay/xyz.jsonl) starts at 37° N, 127° E and 50 m MSL. Each row below describes one output line.

| Time | Observation | Local XYZ (m) | What the engine knows |
| --- | --- | --- | --- |
| 1 s | Verified 3D position | (0, 0, 0) | The fix defines the origin. |
| 1 s | Pressure of 100,000 Pa | (0, 0, 0) | Pressure is paired with the known height. |
| 2 s | Movement 3 m east and 4 m north | `null` | XY is current. The last height is 1 s older, beyond the default 250 ms limit. |
| 2 s | Pressure of 99,964 Pa | (3, 4, 3.037) | The readings now agree in time. Estimated MSL height is **53.037 m**. |

The last line also gives an estimated latitude of 37.00003604° and longitude of 127.00003370°. **Z is the change in height** from the origin. The pressure model assumes stable atmospheric conditions. The displayed decimals illustrate the calculation. Field accuracy has yet to be measured.

Open [tools/viewer/index.html](tools/viewer/index.html) from a local checkout for a second, interactive example. It works offline, includes English and Korean, and reads the full JSONL **output** of `hp-replay`. The [single-file WebAssembly version](docs/viewer.md#optional-single-file-version-with-the-rust-engine) can also compute raw observations directly in the browser.

![Synthetic ramp replay showing horizontal movement and MSL height over time](docs/images/replay-en.png)

*The viewer's separate ramp example uses supplied horizontal and vertical increments. Shaded gaps show when height is unavailable.*

## What if evidence is incomplete?

| Input or event | Result |
| --- | --- |
| [A delayed fix arrives](examples/replay/parking.jsonl) | A fix measured at 2 s and delivered at 12 s cannot overwrite a fix measured at 9 s. |
| [A new trip starts](examples/replay/arrival.jsonl) | Reset clears the departure position and pressure reference. The next absolute position needs fresh evidence. |
| [Walking or measured vehicle travel](examples/replay/indoor.jsonl) | A known bearing and a distance or calibrated steps become a displacement. Large angular uncertainty can exhaust the projection budget. |
| [Inconsistent fixes after a gap](examples/replay/controls.jsonl) | Enable `--confirm-speed-mps 4` to require a second compatible fix. Choose a speed appropriate for the trip. |
| [Only one axis has support](examples/replay/axes.jsonl) | Horizontal and vertical states expire or enter a hold independently. Matching time alone cannot join different local origins. |
| [Permission is revoked](examples/replay/privacy.jsonl) | Session observations are cleared. Granting access again starts empty. |
| Only an area or a network path is plausible | A candidate may identify an area. Internet latency alone never produces latitude, longitude or height. |

## Integrate

| Task | Entry point |
| --- | --- |
| Use the Rust library | [XYZ example](examples/xyz.rs) · [Decision rules, limits and units](docs/engine.md) |
| Call the native library | [C header](include/hybrid_positioning.h) · [ABI v2 and v1 compatibility](docs/c-api.md) · [C example](examples/c/smoke.c) |
| Try a device adapter | [Android AAR and Kotlin sample](docs/android.md) · [iOS XCFramework](docs/bindings.md#build-the-ios-xcframework) · [Swift and C#](docs/bindings.md) |
| Reproduce decisions | [JSONL schema and CLI](docs/replay.md) · [Synthetic recordings](examples/replay/) · [Expected results](examples/expected/) |
| Solve a position from ranges | [Corrected satellite pseudoranges or surveyed local anchors](docs/solvers.md) |
| Evaluate local evidence | [Radio fingerprints, route hints, terrain and floor checks](docs/site.md) |
| Check the impact of delayed delivery | [Compare receipt order with a separate zero-delay simulation](docs/evaluation.md#separate-delivery-time-from-hindsight) |
| Compare versions or outages | [CSV conversion, reference metrics and signal masking](docs/evaluation.md) |

```sh
cargo run --locked --example xyz
cargo test --locked --workspace
cargo build --locked --release --workspace
python tests/check_native.py target/release
python tests/verify_examples.py target/release
```

**Scope and privacy.** The independent mode accepts verified anchors, satellite solutions and local radio fixes. Device GNSS and system locations have separate comparison modes. The engine needs a trusted source for each absolute reference. It cannot locate an arbitrary device by IP, decode raw radio samples, or guarantee continued tracking during a long outage. The optional solvers, viewer and evaluation tools run separately from the core.

Keep real recordings, site catalogs and replay output in the ignored `local/` directory. Full output may identify a place or movement. Revocation cannot erase files or previously emitted values.

See [verification and field testing](docs/verification.md) and [changes since 0.1.0](CHANGELOG.md) for reproduction steps and migration notes.

## License

[Apache License, Version 2.0](LICENSE) · Copyright 2026 [timmy518](https://github.com/timmy518).
