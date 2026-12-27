# Verification and field testing

## Reproduce the public checks

All paths are relative to the repository root. Use Rust 1.85 or newer, a native linker, Python 3.9+ and Node.js 22+. The engine has no runtime dependency on Python or Node. After the initial toolchain and dependency downloads, Cargo accepts `--offline` for local tests and builds.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --workspace --release
cargo run --locked --release --example profile
python tests/check_native.py target/release
python tests/verify_examples.py target/release
python -m unittest discover -s tools/evaluation
python -m unittest discover -s tools/site
node --test tools/viewer/viewer.test.js
```

The [workflow](../.github/workflows/ci.yml) exercises the public interfaces. Follow the [C](c-api.md), [Swift and C#](bindings.md), [WebAssembly](viewer.md) and [Android](android.md) guides for individual host builds. The Android job builds the device test APK. Installing it and running it on an emulator is a separate step.

| Check | What a pass means |
| --- | --- |
| Rust tests | Exact boundaries, rejection precedence, partial coordinates, provenance, pressure pairing, confirmation and withdrawal obey the tested rules. |
| [Native parity](../tests/check_native.py) | The C layouts, status codes, missing flags and values agree with replay on the synthetic recordings. Base ABI v1 retains its fix-only altitude semantics. |
| [Recorded results](../tests/verify_examples.py) | All published input rows match [expected decisions](../examples/expected/). Solver, site, conversion and evaluation pipelines also run against the real binaries. |
| [Web parity](../tests/check_web.js) | The compiled Rust adapter has no host imports and reproduces every expected row within the documented tolerance. |
| [Delivery timing](evaluation.md#separate-delivery-time-from-hindsight) | Compare receipt order with a hypothetical zero-delay replay, verify original nanosecond clocks and protect segment boundaries. |
| [Synthetic outages](evaluation.md#full-window-regression-with-a-known-reference) | The controlled cases span all six windows and detect unexpected changes in expiration, recovery or the comparison baseline. |

## Size and timing

[The profile example](../examples/profile.rs) warms up on 10,000 events and times 100,000 more. It advances the synthetic measurement clock by 10 ms per event. Each block contains a fix and 999 short motion increments. The program runs as fast as possible. It reports nearest-rank p50, p95 and p99 in nanoseconds including timer overhead and the inline size of the Rust session. Run on an idle system with the same build and toolchain when comparing changes.

The inline size excludes the caller, stack, code, allocator, Java runtime, recordings and charts. A real-time 100 Hz sensor pipeline also incurs queue, conversion, rendering and scheduling costs. The Android build script prints each packaged library's uncompressed byte count separately from the APK. Compare like-for-like build variants. Measure total memory, frame drops, wakeups, heat and battery on the target device.

## Field protocol

1. Use a consenting operator, a private working directory and an independent surveyed reference. Record device, OS, clock epoch, software and policy versions, sensor capabilities, sampling intervals, calibration date, units, orientation and reference datum. Keep original timestamps and callback arrival times. A missing receipt time disqualifies a live-timing comparison.
2. Repeat the same route on different days and a second device. Include open sky, building entry, stairs or an elevator, a parking area and a controlled long gap. A passenger or mounted logger handles vehicle trials. Change one input source at a time during offline replay.
3. Compare independent, device GNSS and system modes separately. Exclude the receiver being evaluated from the reference. Classify delayed observations and intervals without reference truth. Never treat a synthetic signal mask as a physical radio test.
4. Score horizontal and vertical availability, false outputs among those shown, error percentiles and empirical bound coverage with [hp_eval](evaluation.md). Record time to first loss and first accepted fresh recovery. A single run cannot establish a population accuracy claim.
5. Check that no departure position reappears after reset and no buffered observation crosses revocation and reauthorization. Check for missing heights on devices without a barometer or a verified MSL. Calibrate terrain and floor data separately.
6. For power, repeat a matched route with the same screen, network and temperature conditions for baseline, recording only and recording with the engine. Compare duration, battery use and observed sample intervals. Collect only what the operator permits and delete private test files when the trial ends.

The Android sample intentionally has no recorder. Use authorized, independently timestamped input logs for the evaluation tools. Do not include a route, a device identifier, a live radio fingerprint, a private map or a signing key in an issue or pull request.
