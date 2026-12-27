# Decision rules in 0.1.0

Use one [Engine](../src/engine.rs) per device and monotonic clock epoch. Each call to `push` consumes one [Event](../src/types.rs) and returns a snapshot. It performs no I/O, keeps no trajectory and never advances time on its own. Send a `tick` when a display needs to expire a result during silence.

## Trust and units

The host owns sensor access, consent, provenance and calibration. Only create an enabled engine when permission exists. Submit a fix only after independently checking the source. Never feed an estimate back as a verified fix. Compare operating system or network estimates in a separate session if independent positioning is required.

| Observation | Contract |
| --- | --- |
| Fix | WGS84 latitude and longitude in degrees, finite nonnegative horizontal error in meters and optional mean sea level height in meters. Convert ellipsoid height using a suitable geoid model before labeling it MSL. |
| Motion | A complete east/north displacement in meters since the previous accepted horizontal observation, plus its nonnegative error bound. Start a new segment if you lost part of the interval. |
| Pressure | 30,000 to 110,000 Pa inclusive. Multiply a reading in hPa by 100. |
| Control | The host signals permission changes, travel boundaries and conflicting evidence. Send the current monotonic time for both timestamps. |

Only the host knows whether its samples are trustworthy. The core checks ordering, ranges and budgets. It cannot infer an unreported sensor outage, identify spoofing or verify a claimed accuracy.

## Time and policy

Use unsigned milliseconds on one monotonic clock. `measured_ms` is acquisition time and `received_ms` is delivery time. Process in delivery order, preserving file order for ties. Do not sort by acquisition time. Rebooting or changing clocks requires a new engine.

| Setting | Default | Boundary |
| --- | --- | --- |
| `max_age_ms` | 5,000 | Maximum delivery delay and maximum age for each visible reading. Zero allows immediate delivery only. |
| `max_gap_ms` | 30,000 | Maximum time from a verified fix to the current receipt time for projection. Also limits the interval between successive local increments. Zero disables projection. |
| `max_error_m` | 50 | Maximum horizontal error for a global position. Configure a finite positive number. |

Limits are inclusive. A fix and a pressure sample can share a timestamp. Accepted horizontal and pressure observations each have their own strictly increasing measurement times. The engine rejects future measurements, delayed samples beyond the age limit and backward receipt times. Rejections can advance the clock but cannot refresh a retained reading.

**Visibility and continuity are separate.** A silent display can become `unknown` after five seconds. If a complete movement estimate for the entire interval then arrives within the projection budget, it can still produce a new position. Intermediate ticks cannot change later computations. If the host cannot account for the gap, send `reset` before using new increments.

## Reading the result

`state` describes what can be shown. `reason` describes the latest event or expiration. A late fix can yield `confirmed` with `out_of_order` because a newer observation is still fresh. Use the timestamp on the result, never the most recent arrival time, to label that position.

| State | Output | Next step |
| --- | --- | --- |
| `confirmed` | Verified position, optional MSL height | Check freshness as time advances. |
| `estimated` | Projected position, original `fix_ms`, latest `measured_ms` | Track accumulated error and time since the fix. |
| `relative` | Local movement and error with no global origin | Wait for a verified fix to resume global positioning. |
| `unknown` | No horizontal output | Wait for usable evidence. |
| `held` | Horizontal output withheld due to conflict | Require a verified fix newer than the conflict receipt or start a new segment. |
| `disabled` | All readings absent | Require a new permission grant and new evidence. |

A movement step adds its error bound to the previous horizontal bound. Use compatible bounds throughout a session. The sum carries no statistical confidence guarantee. Projection uses a local WGS84 tangent plane with a 10 km step limit, longitude wrapping and a guard against crossing the polar axis. After the gap or error budget is exhausted, the first unprojectable valid step begins a fresh relative segment. A new acceptable fix replaces the segment.

Pressure uses a standard-atmosphere approximation. The first reading sets zero and a pause of more than 30 s between accepted pressure measurements sets a new zero. A horizontal conflict leaves fresh pressure information available. Weather, ventilation and temperature can shift it. Movement clears the last MSL height.

## Boundaries and privacy

- `reset` discards both axes. It preserves the current permission state.
- `revoke` discards both axes and disables the engine. Both actions take effect even with malformed time ordering.
- A valid `grant` after withdrawal starts empty. After any reset or restored permission, the next sample must be measured strictly after that boundary's receipt time.
- The caller must stop collection and clear its own queues, display and saved data as appropriate. Dropping engine state does not securely overwrite process memory or erase previous output.

See the [behavior tests](../tests/behavior.rs) for exact edge cases and the [replay guide](replay.md) for runnable examples.
