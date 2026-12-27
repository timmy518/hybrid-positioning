# Replay a positioning session

Run these commands at the repository root. Each invocation starts a fresh, enabled engine without a fix. The binary processes events in delivery order using the supplied timestamps. It does not query sensors, the network or the system clock.

```sh
cargo run --locked -p hp-replay -- examples/replay/tunnel.jsonl
cargo run --locked -p hp-replay -- --max-gap-ms 2000 examples/replay/tunnel.jsonl
```

Compare line 3 of the two outputs. In the [synthetic tunnel](../examples/replay/tunnel.jsonl), the motion at 5,000 ms comes 4,000 ms after the fix. The default 30,000 ms gap permits an `estimated` position. With a 2,000 ms limit, the decision reports `gap_exceeded` and `position` is `null`. The final fix restores a `confirmed` position in both runs.

## Compare decisions in one pass

```sh
cargo run --locked -p hp-replay -- --compare-gap-ms 2000 examples/replay/tunnel.jsonl
cargo run --locked -p hp-replay -- --max-age-ms 15000 examples/replay/parking.jsonl
cargo run --locked -p hp-replay -- examples/replay/arrival.jsonl
```

Use `hp-replay [OPTIONS] <FILE|->`. Place each option at most once before the path.

| Option | Effect |
| --- | --- |
| `--max-gap-ms N` | Set the baseline projection window. Default 30,000 ms. Zero disables bridging. |
| `--max-age-ms N` | Set both delivery and visibility limits. Default 5,000 ms. |
| `--max-error-m N` | Set a finite positive horizontal error limit. Default 50 m. |
| `--compare-gap-ms N` | Run a second engine with this gap limit and all other settings shared. |
| `--version` | Print the CLI, core and schema versions and exit. |

Comparison rows include `baseline` and `candidate`, each with `max_gap_ms`, `state` and `reason`. The flag `changed` reports a difference in state or reason. It does not compare numeric estimates. Coordinates, displacements and height values are omitted. Timing may still be sensitive. Save the command and version alongside a recording for reproducibility.

In the [parking recording](../examples/replay/parking.jsonl), the 15 s age allowance lets the late road fix reach the ordering check. It is rejected as `out_of_order`. In the [arrival recording](../examples/replay/arrival.jsonl), line 4 was measured just before the reset. It is rejected as `before_reset` even though delivery took only 11 ms.

Use `-` to stream standard input. This PowerShell example replays [synthetic permission changes](../examples/replay/privacy.jsonl). The fix between `revoke` and `grant` is blocked. Granting permission leaves the engine without a fix.

```powershell
Get-Content examples/replay/privacy.jsonl | cargo run --locked -p hp-replay -- -
```

## Input

Supply one flat JSON object per UTF-8 line, up to 65,536 bytes excluding LF or CRLF. The last line may omit the newline. Every object requires a lowercase `type`, an observation time `measured_ms` and a delivery time `received_ms`. Both timestamps are unsigned 64-bit integers in milliseconds on the same monotonic clock.

| `type` | Additional numeric fields |
| --- | --- |
| `fix` | WGS84 `latitude_deg`, `longitude_deg`, `horizontal_error_m` and optional mean sea level height `msl_m` (may be `null`) |
| `motion` | Signed increments `east_m`, `north_m` and incremental error bound `error_m` in meters |
| `pressure` | `pressure_pa` in pascals (30,000 to 110,000) |
| `tick`, `reset`, `revoke`, `grant`, `conflict` | None |

```json
{"type":"fix","measured_ms":1000,"received_ms":1000,"latitude_deg":0.0,"longitude_deg":0.0,"horizontal_error_m":4.0,"msl_m":10.0}
```

## Output

Each parsed event produces one JSON object on standard output at the corresponding line. For the fix above, the decision is

```json
{"core_version":"0.1.0","line":1,"measured_ms":1000,"position":{"fix_ms":1000,"horizontal_error_m":4.0,"latitude_deg":0.0,"longitude_deg":0.0,"measured_ms":1000,"msl_m":10.0},"reason":"fix","received_ms":1000,"relative":null,"relative_height":null,"schema":1,"state":"confirmed"}
```

- `core_version` identifies the engine and `schema` identifies the replay format. The current format is version 1.
- `line` starts at 1. Top-level `measured_ms` and `received_ms` always refer to the input event, even if rejected. On line 2 of the tunnel example, subtract 2,000 from 2,020 to get a delivery delay of 20 ms. There is no separate raw event payload.
- `state` is `unknown`, `confirmed`, `estimated`, `relative`, `held` or `disabled`.
- `reason` is the engine's lower snake case [outcome](../src/types.rs) for this event. A rejected observation can leave a previous position visible. Check its `measured_ms`.
- `position` contains the fields shown above for confirmed or estimated positions. The anchor time `fix_ms` remains constant across movement updates. Missing height is `null`.
- `relative` contains accumulated `east_m`, `north_m`, `error_m` and the latest `measured_ms` for local motion without an absolute fix.
- `relative_height` contains `change_m`, the time of the reference reading `reference_ms` and the latest `measured_ms`. See the [decision rules](engine.md) for expiration and segment boundaries.

Unavailable values are `null`. A well-formed observation that fails engine validation still produces a decision. A blank line, malformed JSON, unknown type, extra or duplicate key, missing required field, wrong data type or oversized record stops replay with a one-based line number on standard error and a nonzero exit status. Earlier decisions remain on standard output.

Keep recordings and output private. Revocation clears engine state but cannot erase previously written lines or the input file.
