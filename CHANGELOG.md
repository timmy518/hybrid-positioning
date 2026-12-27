# Changes

## 0.2.0

- Expose local east, north and up together when measurement times and origins agree. Report partial axes, vertical error, reference times, candidate areas and source provenance separately.
- Propagate a paired mean sea level reference from pressure or measured vertical increments. Add bounded walking and odometry conversion and optional same-source fix confirmation.
- Add the v2 C API alongside v1. The base ABI version remains 1. The Rust public enums and decision structures have grown. Update exhaustive matches and struct literals when migrating from 0.1.0.
- Read legacy replay inputs and emit schema 2. Update consumers to handle a nullable `xyz`, independent `vertical`, `local`, `policy`, and the difference between the last event and the displayed measurement.
- Add optional satellite and surveyed-range solvers, local radio evidence checks, a bilingual Android sample, Swift and C# examples, a browser viewer and a WebAssembly build.
- Separate the Kotlin library from its foreground app. Verify the standalone AAR in the consumer build and package iOS device and simulator libraries for Swift.
- Compare recorded delivery with a separate zero-delay simulation. Check optional nanosecond clock logs while preserving permission and segment boundaries.
- Supply [expected outputs](examples/expected/), CSV conversion, outage simulations and [verification instructions](docs/verification.md). All published observations are synthetic.

## 0.1.0

Initial offline Rust core, C ABI v1, JSONL replay and synthetic examples.
