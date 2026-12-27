# Evaluate replay decisions offline

Use Python 3.9+ with the standard library. Run from the repository root. The
[tool](../tools/evaluation/hp_eval.py) reads local files and writes UTF-8
compatible ASCII to standard output. The `outages` command and the separate
timing and continuity studies launch a trusted local build of
[hp-replay](replay.md). All examples here are synthetic.

```sh
python -m unittest discover -s tools/evaluation -v
python tools/evaluation/hp_eval.py --help
cargo build --locked -p hp-replay
```

Use a private scratch directory for recordings and reports. The shell examples
use `local/` (create it first), POSIX redirection and the default Cargo target.
On Windows use `hp-replay.exe` and UTF-8 redirection. A nonzero exit invalidates
the whole run, including any partial output. Never redirect to an input path.
CSV and event exports contain locations. Timing, line numbers and small
aggregates may also identify a trip. Keep originals private, use only authorized
observations and discard data on withdrawal. Masking and revocation do not
erase files. The summary commands omit raw positions and the tool avoids
echoing malformed records. Evaluation holds a session in memory.

## Convert a recording

Save this as `local/events.csv`.

```csv
type,source,measured_ms,received_ms,latitude_deg,longitude_deg,horizontal_error_m,msl_m,vertical_error_m,pressure_hpa
fix,satellite,1000,1010,0,0,4,50,2,
pressure,barometer,1500,1510,,,,,,1000
fix,satellite,2000,2010,0,0,4,50,2,
tick,,8000,8000,,,,,,
fix,satellite,12000,12100,0,0,4,50,2,
```

```sh
python tools/evaluation/hp_eval.py csv local/events.csv > local/events.jsonl
target/debug/hp-replay local/events.jsonl > local/result.jsonl
```

- Use a header and comma separators. Include `type`, `source`, and one pair
  of integer clocks (`measured_ms,received_ms`, `measured_us,received_us` or
  `measured_ns,received_ns`). Both must be recorded on one device in one
  monotonic epoch. Keep receipt order, including ties. A receipt before its
  measurement or a decreasing receipt fails conversion. Integer division
  truncates sub-millisecond parts. Preserve originals for precision checks.
- Use the [replay event fields](replay.md) for all other columns, leaving
  unused cells empty. Angles are degrees, distances and MSL heights are metres,
  pressure and its error are Pa. Alternatively use `pressure_hpa` for the
  reading, multiplied by 100. Extra columns, unknown units and duplicate
  headers fail. Engine quality checks still apply.
- Explicitly classify observations as `verified`, `satellite`, `radio`,
  `inertial`, `barometer`, `device_gnss` or `system`. Only fieldless events
  such as `tick` or `revoke` can leave source blank. Reserve `verified` for
  independently verified data and `satellite` for an independent solution.
  Run device or OS estimates in their corresponding comparison mode.

### Android GnssLogger

```sh
python tools/evaluation/hp_eval.py gnsslogger local/logger.txt > local/fixes.csv
```

The [Google log format](https://github.com/google/gps-measurement-tools/blob/master/LOGGING_FORMAT.md)
has a `# Fix,` header. This extractor matches names, skips other record types,
and rejects missing required fields, flagged mock fixes and files without
fixes. GPS becomes `device_gnss`, every other nonempty provider becomes
`system`. It preserves the integer `elapsedRealtimeNanos` measurement and
horizontal accuracy in metres. [Android Location](https://developer.android.com/reference/android/location/Location)
defines the fix clock, the 68% horizontal accuracy radius and separate
ellipsoid and MSL heights. The extractor omits ellipsoid altitude and UTC.

**The exported CSV deliberately leaves `received_ns` blank.** Join actual
callback receipts by fix identity on the same elapsed clock, then run `csv`
and replay with `--mode device_gnss` or `--mode system`. Keep the source labels.
If delivery times are missing, stop at CSV. The tool never infers receipts.
Keep any externally inferred timelines separately labelled as inferred and
exclude them from live timing claims. No raw satellite solution is computed.

## Separate delivery time from hindsight

Use [timing.py](../tools/evaluation/timing.py) with a trusted local replay
binary to examine the effect of delivery latency. Both runs use fresh engines
with the same default settings. Select `--mode device_gnss` or `--mode system`
for a separate comparison. The default is independent.

```sh
python tools/evaluation/timing.py examples/replay/parking.jsonl --replay target/release/hp-replay
```

The second fix was measured at 2 s, before the 9 s fix, but arrived at 12 s.
With recorded delivery, that fix is ten seconds old and rejected. A second
pass places it at 2 s, when it would have been fresh. The two fixes exchange
order. One outcome changes, at original line 2. Only `recorded_delivery`
reproduces what was available to the real-time engine.

| Output | Interpretation |
| --- | --- |
| `recorded_delivery` | Event reasons and counts of visible horizontal positions, absolute heights and complete local XYZ tuples in receipt order |
| `retrospective_zero_delay` | The same counts with eligible observations delivered at measurement time. A hypothetical result for diagnosis only |
| `delivery_ms` | Nearest-rank p50, p95 and maximum delivery delay among eligible observations. Empty groups give nulls |
| `reordered_rows` | Number of rows whose ordinal position differs between passes |
| `changed_outcomes` | Number of original events whose horizontal or vertical state, event reason, vertical reason, XYZ availability or MSL availability changes. This comparison omits numeric estimates |
| `first_changed_line` | Earliest affected line in the original file, or null |

Use one device and one monotonic epoch per file. Receipts must be ordered,
and each measurement must precede or equal its receipt. The timing study
requires reset, revoke, grant and both conflict controls to use current
time. These controls are barriers. No event moves across them. Ticks keep
their actual delivery time. Measurements while disabled or acquired at
or before the latest barrier keep their delivery times in both passes.
They count as `protected_observations` and are excluded from delay
percentiles. Equal times preserve file order. An invalid timeline fails
this study. Use the ordinary replay command to inspect rejected clocks.

### Optional private clock log

To check original nanoseconds and sub-millisecond ordering, save this
synthetic companion for the three parking events as `local/clocks.jsonl`.

```jsonl
{"version":1,"device_slot":1,"boot":1,"clock":"elapsed_realtime","uncertainty_ns":"1000","utc_offset_ns":null,"calibration":1,"map":null}
{"line":1,"measured_ns":"9000000000","received_ns":"9000000000"}
{"line":2,"measured_ns":"2000000000","received_ns":"12000000000"}
{"line":3,"measured_ns":"13000000000","received_ns":"13000000000"}
```

```sh
python tools/evaluation/timing.py examples/replay/parking.jsonl --clock-log local/clocks.jsonl --replay target/release/hp-replay
```

The first row has format version 1. Use temporary positive 32-bit device
and boot numbers and one clock label (`elapsed_realtime`, `continuous` or
`monotonic`). Calibration and map revisions are unsigned 32-bit numbers or
null. Conversion uncertainty and UTC minus monotonic time are decimal
integer strings in nanoseconds or null. Only the UTC offset may be signed.
Record these values for provenance. The tool never derives missing times
or modifies the engine policy using this metadata.

Every event needs a one-based line number and two unsigned 64-bit decimal
strings for the original times. Whole milliseconds must match the replay
file after integer truncation. The engine still receives milliseconds.
The log can refine sorting and delay summaries. It cannot prove sensor
identity, accuracy or clock synchronization. The summary omits raw
measurements, clock offsets and identifiers. Keep both files private.

## Compare releases

```sh
python tools/evaluation/hp_eval.py diff local/old.jsonl local/result.jsonl
```

Use full decision streams from the same events in the same order. For a
schema 1 binary use an input both releases accept. Save binary versions,
settings and input provenance separately. Compact `--compare-gap-ms`
output lacks the necessary fields. All paired operations require equal
lengths, consecutive one-based `line` values and identical event
`measured_ms` and `received_ms`. These checks cannot distinguish swapped
events with identical timestamps.

`changed_rows` counts a line once, `first_changed_line` locates the first
change and `changed_by_field` counts each affected field group. Numeric
comparison is exact after JSON decoding. Schema and version labels are
ignored. Compare `state`, `reason`, `position`, `relative` and `relative_height`
on every row. Only pairs of schema 2 decisions also compare `source`, `mode`,
`vertical`, `local`, `area_id`, `synchronized` and the joined `xyz` when present. See
`v2_fields_compared_rows` for their denominator. Differences are reported
with exit status zero. A change alone says nothing about accuracy.

## Evaluate against independent references

For the synthetic example use this `local/reference.jsonl`. Its first two
lines describe a stationary test point. The other lines have no reference.

```jsonl
{"line":1,"measured_ms":1000,"received_ms":1010,"source":"independent","latitude_deg":0,"longitude_deg":0,"msl_m":50}
{"line":2,"measured_ms":1500,"received_ms":1510,"source":"independent","latitude_deg":0,"longitude_deg":0}
{"line":3,"measured_ms":2000,"received_ms":2010,"source":"independent"}
{"line":4,"measured_ms":8000,"received_ms":8000,"source":"independent"}
{"line":5,"measured_ms":12000,"received_ms":12100,"source":"independent"}
```

```sh
python tools/evaluation/hp_eval.py metrics local/result.jsonl local/reference.jsonl --horizontal-m 10 --vertical-m 3
```

Choose both nonnegative thresholds before evaluation. Provide a reference
for the decision at **receipt time** on each scored line. Copy the event
clock fields for alignment. Omit unavailable axes or set them to null. Supply
both latitude and longitude together. The `independent` declaration is an
assertion by the evaluator. Verify reference provenance, synchronization,
datum and uncertainty separately. Never recycle an engine input, phone
estimate or the decision itself as truth.

Horizontal scoring uses `position` and spherical great-circle distance
(radius 6,371,008.8 m), an approximation to ellipsoidal distance. Vertical
scoring uses absolute MSL differences from `vertical.msl_m` in schema 2,
even without synchronized XY, or `position.msl_m` in schema 1. Relative
heights and area candidates supply no absolute coordinates. A still-visible
estimate counts even if the latest observation was rejected.

| Per-axis result | Definition |
| --- | --- |
| `coverage` | Outputs divided by lines with a reference on that axis |
| `false_output_fraction` | Errors strictly above the chosen threshold divided by scored outputs |
| `p50_m`, `p95_m` | Sorted output errors with linear interpolation at zero-based index (n − 1) × p |
| `empirical_coverage` | Errors at or below the supplied bound divided by scored outputs with a bound |

Counts accompany the fractions. Empty denominators and unavailable
percentiles produce `null`. Bounds come from `position.horizontal_error_m`
and schema 2 `vertical.error_m`. The tool assigns no confidence level.
Report independently sampled runs separately from device and system modes.

## Simulate loss of satellite input

```sh
python tools/evaluation/hp_eval.py mask local/events.jsonl --start-ms 2000 --seconds 10 > local/masked.jsonl
python tools/evaluation/hp_eval.py outages local/events.jsonl --start-ms 2000 --replay target/debug/hp-replay
```

Both commands use a half-open **receipt** interval starting at `--start-ms`.
Only `fix` and `altitude` explicitly tagged `satellite` become ticks. For a
separate receiver comparison pass `--source device_gnss` to target only
that label. Untagged fixes, other sources, controls and ordering survive.
Each tick keeps both timestamps and discards the original payload. No
events are inserted between observations. This simulates lost deliveries,
including delayed samples arriving in the window.

`outages` replays the entire session from scratch with default settings for
10, 30, 60, 300, 600 and 1800 seconds. The mode follows the selected source.
Each trial reports replaced rows, absolute XY availability per in-window
event, and the delay from window start to the first missing XY output.
`return_ms` measures from window end to the first confirmed, accepted fix
of the selected source measured and received at or after the end. A cached
position or a radio fix cannot establish satellite recovery. Delays are
`null` if unobserved, and return requires at least one masked observation.

The example's 10 s trial masks one fix. The next satellite fix arrives
100 ms after the window ends. Longer trials are truncated. Check
`spans_window`, `dropped` and `window_rows` before interpreting a trial.
Coverage is event-weighted. Sparse sampling can hide outages. Use a
recording with regular ticks and sufficient recovery time for each duration.

## Full-window regression with a known reference

```sh
python tools/evaluation/continuity.py --replay target/release/hp-replay
```

This deterministic simulation includes over 30 minutes of events. A reference path follows the equator at 1 m/s. Each second contains a 1.02 m eastward increment with a 0.05 m bound and an absolute observation acquired 1 ms later and delivered with 50 ms delay. The first fix is at time zero. Masking starts at 1,001 ms. A second estimator retains the last fix for at most 5 s. Both are scored on the same in-window rows with a 2.5 m error threshold. The reference uses arc length, independently of the engine's tangent-plane projection.

| Mask duration | Rows with an absolute engine position | First missing position after mask start |
| --- | --- | --- |
| 10 s | 20 / 20 | None |
| 30 s | 58 / 60 | 29.050 s |
| 60 s | 58 / 120 | 29.050 s |
| 5 min | 58 / 600 | 29.050 s |
| 10 min | 58 / 1,200 | 29.050 s |
| 30 min | 58 / 3,600 | 29.050 s |

The projection budget begins at the last accepted fix. The first tick beyond that 30 s budget arrives at 30,051 ms. All six inputs include a fresh fix 50 ms after the mask ends. That delay is built into the simulation. The script checks the timing and reports coverage, false outputs and error percentiles for both estimators. These results depend on the chosen timing, bounds and motion bias. They cannot predict physical reacquisition time or indoor accuracy.
