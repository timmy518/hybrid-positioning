# Replay a positioning session

From the repository root, use Rust 1.85+ with Cargo and a native linker. Each invocation starts a fresh, enabled engine with an empty history. Replay runs entirely in delivery order and never fetches a map or reads a sensor.

```sh
cargo run --locked -q -p hp-replay -- examples/replay/xyz.jsonl
cargo run --locked -q -p hp-replay -- --confirm-speed-mps 4 examples/replay/controls.jsonl
cargo run --locked -q -p hp-replay -- --max-age-ms 15000 examples/replay/parking.jsonl
```

The [first example](../examples/replay/xyz.jsonl) illustrates a partial and a complete result. Line 3 has a new horizontal displacement and an older vertical reading. Line 4 supplies pressure at the time of the movement. See the [complete expected output](../examples/expected/xyz.jsonl). The joined result on line 4, rounded here, contains

```json
{"x_m":3.0,"y_m":4.0,"z_m":3.036865,"reference_ms":1000,"horizontal_ms":2000,"vertical_ms":2000}
```

The [second example](../examples/replay/controls.jsonl) uses a 4 m/s speed limit. The first pair crosses the antimeridian by just over two meters. The next fix appears over 1,000 km away one second later. The engine withholds position until two consistent fixes arrive. The [third example](../examples/replay/parking.jsonl) raises the age allowance to 15 s so a delayed road fix reaches the ordering check. The engine reports `out_of_order` and retains the newer entrance fix. The default age limit rejects that same event as `stale`.

## Command line

Use `hp-replay [OPTIONS] <FILE|->`. Each option may occur once, before the path. Use `-` for standard input.

| Option | Default | Effect |
| --- | --- | --- |
| `--mode MODE` | `independent` | Source filter. Also accepts `device_gnss` and `system`. |
| `--max-age-ms N` | 5,000 | Horizontal delivery and visibility age |
| `--max-gap-ms N` | 30,000 | Time budget for horizontal projection |
| `--max-error-m N` | 50 | Horizontal error limit in meters |
| `--vertical-age-ms N` | 5,000 | Vertical delivery and visibility age |
| `--vertical-gap-ms N` | 30,000 | Time budget for vertical propagation |
| `--vertical-error-m N` | 25 | Known vertical error limit in meters |
| `--sync-ms N` | 250 | Maximum measurement skew for joins |
| `--confirm-speed-mps N` | Off | Require a pair of consistent horizontal fixes using this speed limit |
| `--confirm-interval-ms N` | 5,000 | Maximum interval between the two fixes. Requires `--confirm-speed-mps`. |
| `--compare-gap-ms N` | Off | Run a second engine with only its horizontal gap changed |
| `--version`, `--help` | | Print versions or usage and exit |

Time limits are unsigned integer milliseconds. Error limits and the optional speed and confirmation interval must be positive. For the [short-gap regression](../examples/replay/tunnel.jsonl), line 3 arrives more than two seconds after the accepted fix. Compare the default 30 s window with a 2 s window.

```sh
cargo run --locked -q -p hp-replay -- --compare-gap-ms 2000 examples/replay/tunnel.jsonl
```

The `baseline` and `candidate` summaries contain `max_gap_ms`, `state` and `reason`. The `changed` flag compares the two horizontal states and event reasons. Comparison rows omit numeric estimates, raw readings and vertical components. Use [evaluation diff](evaluation.md) for complete decision comparisons. Record the options with each comparison. Timing can itself be sensitive.

## Input schema

Use a flat JSON object per UTF-8 line up to 65,536 bytes excluding LF or CRLF. A UTF-8 BOM is supported only at the start. The last record can omit its newline. Supply lowercase `type`, unsigned 64-bit `measured_ms` and `received_ms` on one monotonic clock. File order breaks ties. Preserve timestamps as integers. The optional `schema` defaults to 2. Version 1 accepts legacy fix, motion, pressure, tick, reset, revoke, grant and horizontal conflict with default metadata. Output always uses version 2.

| `type` | Extra fields |
| --- | --- |
| `fix` | WGS 84 `latitude_deg`, `longitude_deg`, `horizontal_error_m`. Optional `msl_m` and `vertical_error_m`. |
| `motion` | Complete signed increments `east_m`, `north_m` and incremental `error_m`. |
| `travel` | Straight segment `distance_m`, `heading_deg`, `distance_error_m`, `heading_error_deg`. |
| `steps` | Positive integer `count`, calibrated `step_m`, `heading_deg`, `step_error_m`, `heading_error_deg`. |
| `altitude` | Absolute `msl_m` and optional `vertical_error_m`. |
| `climb` | Signed `up_m` and nonnegative `error_m`. |
| `pressure` | `pressure_pa` (30,000–110,000 Pa) and optional `pressure_error_pa`. |
| `candidate` | `area_id` as an unsigned 32-bit integer. |
| `tick`, `reset`, `revoke`, `grant`, `conflict`, `vertical_conflict` | No additional fields. Use current monotonic time for both timestamps. |

For absolute evidence, `source` defaults to `verified`. Use `satellite`, `radio`, `device_gnss` or `system` when appropriate. For motion and pressure, use `inertial` or `barometer` or leave the natural defaults. The [engine rules](engine.md) describe the filters. For steps and travel, use clockwise degrees from true north in [0, 360), heading error in [0, 180] and nonnegative distance errors. Missing orientation cannot be inferred. The adapter converts these two types to a motion event before processing.

```json
{"schema":2,"type":"fix","source":"satellite","measured_ms":1000,"received_ms":1010,"latitude_deg":37.0,"longitude_deg":127.0,"horizontal_error_m":4.0,"msl_m":50.0,"vertical_error_m":1.5}
```

## Output schema 2

- `core_version`, `schema`, `mode` and `policy` record the engine and limits. The policy object has a separate format version and nullable confirmation settings.
- `line` starts at one. Top-level `measured_ms`, `received_ms` and `input_source` describe the incoming event, including the default source tag when omitted. There is no raw sensor payload.
- `state` classifies the horizontal result as `confirmed`, `estimated`, `candidate`, `relative`, `unknown`, `held` or `disabled`. `reason` is the [outcome](../src/types.rs) of this event. `source` names the latest visible horizontal update. A pressure event can retain an inertial XY result.
- `position` includes `latitude_deg`, `longitude_deg`, `horizontal_error_m`, optional `msl_m`, `fix_ms` and `measured_ms`. Look at these times when a delayed event is rejected.
- `local` contains east, north, local error, measurement time and reference time. `relative` retains the earlier unanchored displacement format. `area_id` can identify a candidate without a position.
- `vertical` has its own `state`, `reason`, `source`, `msl_m`, `up_m`, `error_m`, `measured_ms` and `reference_ms`. `relative_height` tracks change from the barometer's own zero.
- `synchronized` checks the time difference. `xyz` additionally requires a shared reference. Missing values are `null`. A measured value of zero stays zero.

A valid event failing the engine's quality checks produces a decision. A malformed JSON line, unknown schema, unknown source, missing, duplicate or extra field, invalid travel conversion or oversized record stops the stream. Diagnostics identify the line and omit raw values. Treat a nonzero status as a failed run even if earlier rows have been printed. Aborting a replay does not revoke an external device's permissions. Keep real inputs and outputs private.

## Verify all published examples

```sh
cargo build --release --locked --workspace
python tests/verify_examples.py target/release
python tests/check_native.py target/release
```

[Expected results](../examples/expected/) use default settings except `controls.jsonl`, which uses `--confirm-speed-mps 4`. The check compares all keys, states, reasons, flags and integer timestamps exactly. It allows absolute differences up to 10⁻⁹ or relative differences up to 10⁻¹² for floating-point values. These tolerances measure reproducibility of arithmetic. They imply no field accuracy.

See the [viewer](viewer.md) to step through a recording and [evaluation tools](evaluation.md) to convert CSV, compare versions, score a reference trajectory or mask selected sources.
