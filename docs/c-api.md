# C API v1

The [header](../include/hybrid_positioning.h) and [self-checking C99 example](../examples/c/smoke.c)
use a shared library with the platform C calling convention. Match the library
and application architecture. Use the default structure packing, 64-bit
`double`, and the fixed-width integers from `<stdint.h>`. The header also
supports C++ callers.

The v1 layouts are 24 bytes for `hp_config`, 88 for `hp_event` and 128 for
`hp_decision`. Check the size constants in the header when binding a new
target. The C example verifies them at compile time.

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

To verify that the shared library and the Rust CLI agree on every field,
build both and run the [native comparison](../tests/check_native.py) with
Python 3.9 or newer. It uses the standard library and bundled synthetic
recordings. Pass the release directory if you set a custom target directory.

```sh
cargo build --release --locked --workspace
python tests/check_native.py target/release
```

The comparison checks flags, tags, timestamps and missing values exactly.
It allows relative or absolute differences of 1e-12 in floating-point values.

## Lifetime and ownership

1. Compare `hp_abi_version()` with `HP_ABI_VERSION` before using the v1 layouts.
2. Start with `hp_engine *engine = NULL;` and call `hp_v1_create(NULL, &engine)`.
   The engine starts enabled with no fix. Use one handle per device and
   monotonic clock epoch. The caller manages permission and sensor access.
3. Call `hp_v1_push(engine, &event, &decision)` for each observation or control
   action. Check the return status before reading the decision.
4. Call `hp_v1_destroy(engine)` exactly once for each successful create, then
   set your variable to `NULL`. Destroy consumes the handle even on error.
   Destroying `NULL` succeeds.

The caller owns the input and output buffers. The library retains no pointers
to them. Use separate, aligned, correctly sized objects that stay valid for
the entire call. Fully initialize input objects. Output storage may be
uninitialized. The create output slot must be free to overwrite. Serialize
all calls on a handle, including destruction. Never dereference, copy the
contents of, or free a handle yourself. Invalid non-null pointers, foreign
handles, concurrent access and use after destruction cause undefined behavior.

Pass a pointer to an `hp_config` instead of `NULL` to customize the policy.
The defaults are `max_age_ms = 5000`, `max_gap_ms = 30000` and
`max_error_m = 50.0`. The maximum error must be finite and positive.
Zero age requires immediate delivery. Zero gap disables motion projection.

## Events

Start each event with `hp_event event = {0};`. Set `kind`, `measured_ms` and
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

After reset or renewed permission, send measurements strictly newer than the
boundary. The caller must also discard any cached readings when permission
is withdrawn.

## Results

| Call status | Meaning |
| --- | --- |
| `HP_OK` | The call completed. For push, inspect the decision. |
| `HP_NULL` | A required pointer was null. The event was not processed. |
| `HP_INVALID_CONFIG` | The engine rejected the policy limits. |
| `HP_INVALID_EVENT` | Unknown kind or invalid `has_msl`. Only fixes accept 0 or 1, other events require 0 except revoke. The engine was unchanged. |
| `HP_INTERNAL` | A Rust panic was caught or the handle was unusable after one. After a push failure with this status, destroy the handle. |

On failure, create writes a null handle and push zeros every decision field
when the output pointer is supplied. Rust unwinding stops at the boundary.
Process aborts, including allocation failures and panic-abort builds, cannot
be recovered through a status code.

For a successful push, `reason` describes the input or expiration and `state`
describes the current horizontal estimate. For example, an invalid latitude
can produce `HP_OK` with `HP_REASON_INVALID` and a still-fresh previous fix.
Check `measured_ms` to identify the time of that position.

| Flag equal to 1 | Available fields |
| --- | --- |
| `has_position` | `latitude_deg`, `longitude_deg`, `horizontal_error_m`, most recent `measured_ms` and verified anchor time `fix_ms` |
| `has_msl` | `msl_m` from a fix with explicit altitude |
| `has_relative` | Local displacement `east_m`, `north_m`, accumulated `error_m` and latest increment time `relative_ms` |
| `has_relative_height` | Pressure-derived `relative_height_m`, its `relative_height_ms` and `pressure_reference_ms`, independent of horizontal state |

Absent fields are zeroed on every call. Zero itself is a valid reading.
Held positions suppress coordinates while fresh pressure information may
remain available. Disabled decisions contain no readings.
