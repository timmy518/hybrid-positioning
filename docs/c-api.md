# C API for positioning and XYZ

The [header](../include/hybrid_positioning.h) and [self-checking C99 example](../examples/c/smoke.c)
use a shared library with the platform C calling convention. Match the library
and application architecture. Use the default structure packing, 64-bit
`double`, and the fixed-width integers from `<stdint.h>`. The header also
supports C++ callers.

Use the `hp_v2_*` functions for XYZ, independent vertical decisions and
source selection. Existing v1 callers retain the original functions, codes
and layouts. Both `hp_abi_version()` and `HP_ABI_VERSION` still equal **1**.
That number identifies the base ABI. When loading a library dynamically,
check that the required v2 symbols are present before calling them.

| Role | Base ABI (bytes) | XYZ extension (bytes) |
| --- | --- | --- |
| Policy | `hp_config` (24) | `hp_v2_config` (64) |
| Input | `hp_event` (88) | `hp_v2_event` (128) |
| Output | `hp_decision` (128) | `hp_v2_decision` (272) |
| Optional local XYZ | — | `hp_v2_xyz` (56) |

Check the header's size constants when binding a new target. The example
checks all seven at compile time. The layouts use native byte order. Do
not cast between versions or save the structs as a portable file format.

## Build and run

Start in the repository root with Rust 1.85 or newer and a C compiler. These
commands use Cargo's default target directory and native host target.

On Linux with GCC, run

```sh
cargo build --locked --release -p hp-ffi
gcc -std=c99 -Wall -Wextra -Werror -Iinclude examples/c/smoke.c \
    -Ltarget/release -lhp_ffi -Wl,-rpath,'$ORIGIN' -o target/release/smoke
./target/release/smoke
```

On Windows with the MSVC Rust toolchain, run in an x64 Native Tools prompt
or Developer PowerShell configured for x64. The executable sits beside
`hp_ffi.dll` and links through its import library.

```powershell
cargo build --locked --release -p hp-ffi
cl /nologo /std:c11 /W4 /WX /Iinclude examples\c\smoke.c /Fotarget\release\smoke.obj target\release\hp_ffi.dll.lib /Fetarget\release\smoke.exe
.\target\release\smoke.exe
```

Success prints `C ABI smoke test passed` and returns zero. A failed check
prints its source line and returns a nonzero exit code. Run the Rust ABI tests
with `cargo test --locked -p hp-ffi`.

To compare shared library decisions with the Rust CLI,
build both and run the [native comparison](../tests/check_native.py) with
Python 3.9 or newer. It uses the standard library and bundled synthetic
recordings. Pass the release directory if you set a custom target directory.

```sh
cargo build --release --locked --workspace
python tests/check_native.py target/release
```

The comparison keeps the original v1 scenarios and checks v2 against schema 2
output, including all three modes and the synthesized local XYZ tuple. Flags,
tags, timestamps and missing values must agree exactly. Floating-point
comparisons allow relative or absolute differences of 1e-12.

## Lifetime and ownership

1. Choose one API version per handle. The steps below use v2. Base clients
   use `hp_v1_create`, `hp_v1_push` and `hp_v1_destroy` with the base layouts.
2. Start with `hp_engine *engine = NULL;` and call `hp_v2_create(NULL, &engine)`.
   The engine starts enabled with no fix. Use one handle per device and
   monotonic clock epoch. The caller manages permission and sensor access.
3. Call `hp_v2_push(engine, &event, &decision)` for each observation or control
   action. Check the return status before reading the decision.
4. Call `hp_v2_destroy(engine)` exactly once for each successful create, then
   set your variable to `NULL`. Destroy consumes the handle even on error.
   Destroying `NULL` succeeds.

The caller owns the input and output buffers. The library retains no pointers
to them. Use separate, aligned, correctly sized objects that stay valid for
the entire call. Fully initialize input objects. Output storage may be
uninitialized. The create output slot must be free to overwrite. Serialize
all calls on a handle, including destruction. Never dereference, copy the
contents of, or free a handle yourself. Invalid non-null pointers, foreign
handles, concurrent access and use after destruction cause undefined behavior.

## Policy and sources

The create functions accept a null configuration for defaults. For custom v2
settings, call `hp_v2_default_config(&config)` on an `hp_v2_config`, check
for `HP_OK`, then override selected fields and pass `&config` to create.
Keep `reserved` zero. An all-zero configuration is invalid because error
limits must be finite and positive. The engine copies the policy on creation.

| Field | Default | Meaning |
| --- | --- | --- |
| `max_age_ms` | 5000 | Horizontal delivery and display age. Also controls pressure age in v1. |
| `max_gap_ms` | 30000 | Horizontal projection window from the fix. |
| `max_error_m` | 50.0 | Horizontal error budget in meters. |
| `max_vertical_age_ms` | 5000 | Vertical delivery and display age in v2. |
| `max_vertical_gap_ms` | 30000 | Vertical projection window from an absolute height in v2. |
| `max_vertical_error_m` | 25.0 | Vertical error budget in meters in v2. |
| `sync_ms` | 250 | Maximum skew for pressure pairing and combining axes in v2. |
| `mode` | `HP_MODE_INDEPENDENT` | Source selection for v2 fixes, altitudes and candidates. |

Use the first three fields only for a custom v1 `hp_config`. A zero age
requires immediate delivery. Zero gap disables projection to later times.

The host labels each v2 event with its actual `source`. The engine trusts
this attribution. Use separate handles for independent and comparison runs.

| Session mode | Accepted sources for fixes, altitudes and candidates |
| --- | --- |
| `HP_MODE_INDEPENDENT` | `HP_SOURCE_VERIFIED` (zero, independently verified by the host), `HP_SOURCE_SATELLITE` (independent solution), `HP_SOURCE_RADIO` (verified site evidence) |
| `HP_MODE_DEVICE_GNSS` | `HP_SOURCE_DEVICE_GNSS` only |
| `HP_MODE_SYSTEM` | `HP_SOURCE_SYSTEM` only |

Motion and climb use `HP_SOURCE_INERTIAL`. Pressure uses
`HP_SOURCE_BAROMETER`. Leaving the source at zero selects those defaults
for these increments and readings in every mode. An excluded source yields
`HP_OK` with `HP_REASON_SOURCE_EXCLUDED`. A previously accepted observation
can still be visible. The host must label OS-provided positions explicitly.

### Optional continuity and movement helpers

Use `hp_v2_create_guarded(&config, speed_mps, interval_ms, &engine)` to require two consistent fixes from one source. A null configuration selects the ordinary v2 defaults. The speed must be finite and positive and the interval nonzero. A pending first observation returns `HP_STATE_HELD` and `HP_REASON_AWAITING_FIX`. See the [reacquisition rules](engine.md#reacquisition) for recovery after a jump. Call `hp_v2_destroy` exactly once as for any v2 engine.

`hp_v2_travel_event` builds an initialized `HP_MOTION` event from a straight horizontal distance in meters, a true bearing in degrees, a distance error in meters and a heading error in degrees. It assigns the inertial source and both supplied times. Check for `HP_OK` before calling `hp_v2_push`. Invalid calibration gives `HP_INVALID_EVENT` and a zeroed output. A counted walk can use the count times the calibrated length and count times the per-step distance error for a single direction.

## Events

Start each event with `hp_v2_event event = {0};` (v1 uses `hp_event`).
Set `kind`, `measured_ms` and
`received_ms` using one monotonic millisecond clock. Deliver events in receipt
order. Use the current time for both timestamps on control events.

| Kind | Payload or effect |
| --- | --- |
| `HP_FIX` | Verified WGS84 `latitude_deg`, `longitude_deg` and nonnegative `horizontal_error_m`. Set `has_msl = 1` only when supplying `msl_m` in meters above mean sea level. |
| `HP_MOTION` | Complete signed increment `east_m`, `north_m` and nonnegative incremental `error_m` since the last accepted horizontal observation. |
| `HP_PRESSURE` | Set `pressure_pa` in pascals (30,000 to 110,000). The first valid reading establishes zero relative height. |
| `HP_TICK` | Advance the clock to check expiration. |
| `HP_CONFLICT` | Hold horizontal output until a new verified fix or a cleared segment. |
| `HP_RESET` | Clear the segment. A disabled engine stays disabled. |
| `HP_REVOKE` | Clear all observations and disable processing. Even reversed or future timestamps and any value of the unused `has_msl` flag cannot block withdrawal. Valid handle, event and output pointers are still required. |
| `HP_GRANT` | Restore permission without restoring the discarded observations. |
| `HP_ALTITUDE` (v2) | Set `has_msl = 1` and provide `msl_m` above mean sea level. Convert ellipsoidal heights before supplying them. |
| `HP_CLIMB` (v2) | Complete signed `up_m` increment since the last accepted height and nonnegative `error_m` in meters. Positive is up. |
| `HP_VERTICAL_CONFLICT` (v2) | Suppress vertical output until a trusted height or a cleared segment. |
| `HP_CANDIDATE` (v2) | Supply a session-local `area_id`. A candidate carries no global coordinates. |

Set each input flag to 0 or 1. On a v2 fix or altitude with `has_msl = 1`,
set `has_vertical_error = 1` to supply a known `vertical_error_m`. On a v2
pressure event, set `has_pressure_error = 1` for a known `pressure_error_pa`.
Bounds must be nonnegative. An unknown bound can remain absent after
propagation. A zero bound with its flag set is an explicit observation.
Leave irrelevant flags zero. With valid pointers and the matching handle,
`HP_REVOKE` takes precedence over all payload flags, source and timestamps.

After reset or renewed permission, send measurements strictly newer than the
boundary. The caller must also discard any cached readings when permission
is withdrawn.

## Results

| Call status | Meaning |
| --- | --- |
| `HP_OK` | The call completed. For push, inspect the decision. |
| `HP_NULL` | A required pointer was null. The event was not processed. |
| `HP_INVALID_CONFIG` | Invalid limits, unknown mode or nonzero reserved field. |
| `HP_INVALID_EVENT` | Unknown kind or source, inconsistent flags or mismatched push version. The engine and clock are unchanged. |
| `HP_INTERNAL` | A Rust panic was caught or the handle was unusable after one. After a push failure with this status, destroy the handle. |

Required pointer checks come first. Given valid storage and a live handle,
the wrapper checks the version and event representation before the core
processes timestamps, permissions and numeric evidence. On failure, create
writes a null handle and push zeros every decision field when the output
pointer is supplied. Rust unwinding stops at the boundary.
Process aborts, including allocation failures and panic-abort builds, cannot
be recovered through a status code.

For a successful push, `reason` describes the input or expiration and `state`
describes the current horizontal estimate. For example, an invalid latitude
can produce `HP_OK` with `HP_REASON_INVALID` and a still-fresh previous fix.
Check `measured_ms` to identify the time of that position.

| Flag equal to 1 | Available fields |
| --- | --- |
| `has_position` | `latitude_deg`, `longitude_deg`, `horizontal_error_m`, most recent `measured_ms` and verified anchor time `fix_ms` |
| `has_msl` | v1 exposes only the original fix altitude, cleared on motion. v2 exposes `msl_m` on an absolute position only when the absolute height is synchronized. |
| `has_relative` | Local displacement `east_m`, `north_m`, accumulated `error_m` and latest increment time `relative_ms` |
| `has_relative_height` | Pressure-derived `relative_height_m`, its `relative_height_ms` and `pressure_reference_ms`, independent of horizontal state |

Absent fields are zeroed on every call. Zero itself is a valid reading.
Held positions suppress coordinates while fresh pressure information may
remain available. Disabled decisions contain no readings.

### Independent v2 outputs

`mode`, `vertical_state`, `vertical_reason` and `synchronized` are always
defined on success. Check vertical state separately, even if there is no
horizontal position. A valid horizontal fix may have a rejected height.

| Flag equal to 1 | Available fields |
| --- | --- |
| `has_source` | `source` of the visible horizontal result |
| `has_area_id` | `area_id` in `HP_STATE_CANDIDATE` |
| `has_local` | `local_east_m`, `local_north_m`, accumulated incremental `local_error_m`, `local_measured_ms` and `local_reference_ms` from the last fix or local segment |
| `has_vertical_msl` | `vertical_msl_m`, independently anchored or propagated absolute height |
| `has_vertical_up` | `vertical_up_m`, signed change from the vertical origin |
| `has_vertical_error` | `vertical_error_m`, the known vertical bound |
| `has_vertical_measured_ms` | `vertical_measured_ms`, time of the current height |
| `has_vertical_reference_ms` | `vertical_reference_ms`, time of the vertical origin |
| `has_vertical_source` | `vertical_source` of the visible height |

`synchronized = 1` means that the local and vertical observation times are
within `sync_ms`. Their origins can still differ. Call
`hp_v2_get_xyz(&decision, &xyz)` with an `hp_v2_xyz` output to require
matching reference times as well. This helper reads only the decision.
It returns `HP_NULL` for either missing pointer and clears a supplied output.
On `HP_OK`, check `xyz.has_xyz` before reading `x_m` (east), `y_m` (north),
`z_m` (up), `reference_ms`, `horizontal_ms` and `vertical_ms`. Missing XYZ
zeros the entire tuple. The caller must ensure a common physical frame.

The [synthetic XYZ replay](../examples/replay/xyz.jsonl) starts at 50 m MSL,
pairs pressure at 100000 Pa, then moves 3 m east and 4 m north. The old
height remains visible separately while the observation times differ by
1000 ms. A synchronized reading of 99964 Pa yields approximately 3.037 m
up and 53.037 m MSL. This example tests the pressure model and ABI. It
does not establish sensor accuracy or account for weather or HVAC changes.
