# Decision rules in 0.2.0

One [Engine](../src/engine.rs) consumes a stream for one device on one monotonic clock. Each call to `push` or `push_with` returns a snapshot. The engine keeps fixed-size state, performs no I/O and never advances time on its own. Send a `tick` when a display needs to expire readings during silence.

## Coordinate frames

| Result | Meaning | Requirement |
| --- | --- | --- |
| `position` | WGS 84 latitude and longitude in degrees, plus a horizontal error estimate in meters | A verified fix or a bounded projection from one |
| `position.msl_m` | Mean sea level height at a compatible time | Both a position and a synchronized absolute vertical result |
| `local` | East and north in meters since the last accepted fix or the beginning of a relative segment | A current horizontal fix or displacement |
| `vertical` | Independent height, vertical displacement, time, source, error, state and reason | A height, climb or pressure reading |
| `xyz()` | Local X east, Y north, Z up in meters | Both components present, synchronized, sharing a reference time and the host's physical frame |
| `relative_height` | Change from the pressure stream's own zero | A fresh pressure reading |
| `area_id` | An opaque candidate area | Coarse evidence only |

Latitude and longitude are angles. Local XYZ measures distances along east, north and up. The optional [solvers](solvers.md) also handle Earth-centered Cartesian coordinates (ECEF). MSL height, local up, terrain clearance and floor labels have different reference systems. A WGS 84 ellipsoid height `h` requires a compatible geoid undulation `N` at the same location to obtain `H = h - N`. Keep MSL absent if the conversion is unknown.

The [four-observation example](../examples/xyz.rs) produces a 5 m horizontal displacement (3 m east and 4 m north), a 3.037 m rise and an estimated MSL of 53.037 m. A fresh fix starts a new local XY origin. An altitude alone can start a different vertical origin. The timestamps can agree even when the relative origins differ. Check `Decision::xyz()` for the joined tuple. The host must ensure a shared physical frame, including a common start for a pair of initial unanchored increments. Equal timestamps cannot establish sensor alignment on their own.

## Source policy

Use `Engine::default()` for independent observations. Choose `Engine::with_policy(config, policy)` to change vertical limits or the source mode. The host must verify the source and permission before submitting an event. Never recycle a projected result as a verified anchor.

| Mode | Allowed sources for fixes, absolute heights and candidates |
| --- | --- |
| `independent` | `verified` for a host-verified reference, `satellite` for a direct solution or `radio` for a surveyed local match |
| `device_gnss` | `device_gnss` only, for a separate receiver comparison |
| `system` | `system` only, for system or fused estimates |

Motion and climb take `inertial` and pressure takes `barometer`. The default `verified` tag selects those natural sources for these three observation types. Control events have no positioning source. Submit explicit tags for imported provider data. A disallowed source yields `source_excluded` and cannot refresh a reading. Run comparisons in separate engines to avoid double-counting a shared receiver.

## Clock and limits

Use unsigned milliseconds. `measured_ms` is acquisition time and `received_ms` is delivery time. Keep delivery order and use input order to break ties. A reboot or a change of clock epoch requires a fresh engine. Retain the original clock, conversion uncertainty, units, frame alignment and calibration versions privately if records need to be audited.

| Setting | Default | Boundary |
| --- | --- | --- |
| `max_age_ms` | 5,000 | Horizontal delivery delay and visible age |
| `max_gap_ms` | 30,000 | Time since a fix for projection, or separation of consecutive relative increments |
| `max_error_m` | 50 | Accumulated horizontal error for an absolute result |
| `max_vertical_age_ms` | 5,000 | Vertical delivery delay and visible age |
| `max_vertical_gap_ms` | 30,000 | Maximum age of a propagated MSL origin and maximum interval between climb increments |
| `max_vertical_error_m` | 25 | Maximum known error for an absolute height or its propagation |
| `sync_ms` | 250 | Maximum skew for joining axes or pairing a pressure and an absolute height |

Limits are inclusive. Error limits must be finite and positive. Zero age requires immediate delivery. Zero gap disables bridging. `Engine::new(config)` inherits the horizontal age for the vertical channel for backward compatibility. The CLI and native v2 configuration set the two ages independently.

A fix and a pressure reading may share a timestamp. Within each channel the engine rejects duplicate or decreasing measurement times. A direct altitude can supersede a simultaneous vertical increment. A future measurement or a backward receipt is rejected. A rejected event may advance the observation clock. It cannot make an old reading new.

**Visibility and continuity are separate.** A display may become `unknown` after five seconds. A complete displacement for the entire interval may still project a position within the gap budget. Inserting an intermediate tick cannot change the next calculation. If the host lost part of an increment, reset the segment.

## Horizontal state

| State | Output and next step |
| --- | --- |
| `confirmed` | An accepted absolute observation. Its accuracy is supplied by the source. |
| `estimated` | The previous absolute anchor plus measured movement. Check the accumulated bound and `fix_ms`. |
| `candidate` | A possible area. The coordinate and displacement are cleared. |
| `relative` | Local motion only. A new acceptable fix restores geographic position. |
| `unknown` | Evidence is absent or expired. |
| `held` | The caller reported a conflict or the optional continuity check needs more evidence. |
| `disabled` | Permission was withdrawn. Reauthorize and provide fresh evidence. |

The top-level `reason` describes the last **event**, including pressure and ticks. For example, `confirmed` plus `out_of_order` can mean a recent fix was retained while a delayed older one was discarded. Read the component's own timestamp and source.

Projection uses a WGS 84 local tangent step, wraps longitude and rejects steps over 10 km or across the polar axis. The horizontal error adds the step error to the previous error. `local.error_m` excludes the global anchor error. Once a projection budget is exceeded, the unprojectable valid step starts a new relative segment. No motion is inferred from elapsed time.

### Walking and odometry

[steps](../src/motion.rs) accepts a positive count, calibrated horizontal length per step, true direction of travel, per-step distance error and heading error. [travel](../src/motion.rs) accepts the measured horizontal distance of a straight segment instead. Bearings increase clockwise from true north. Split turns into separate segments. For distance `d`, distance bound `e` and angular bound `a`, the displacement bound is `e + 2 d sin(a/2)`, with the angle converted to radians. The second term is the chord for the maximum permitted rotation. The error bounds add without assuming independent noise.

The host must establish heading and count continuity. A phone turning in a pocket can invalidate its relationship to travel direction. Missed steps, wheel slip and slope require calibration, a larger bound or a new segment. The library does not integrate raw acceleration or assume a default stride.

### Reacquisition

`Engine::with_confirmation` optionally requires two compatible horizontal fixes after startup, a long measurement interval, a change of source, a candidate, a conflict or a new segment. The first yields `held / awaiting_fix`. The engine compares the 3D chord between two zero-height WGS 84 surface points to both horizontal error radii plus the configured maximum speed times elapsed seconds. This comparison works across the antimeridian. A jump outside the bound yields `held / conflict` and starts a new pair. Only a later consistent observation supplies a position. Neither averaging nor confirmation certifies a source. Two consistent wrong observations can pass this check.

## Vertical state

- A verified height in a fix or `altitude` establishes MSL and local up zero. A `climb` supplies a signed vertical increment with a nonnegative error bound. A climb without a reference can yield relative up.
- A pressure in 30,000–110,000 Pa establishes a relative zero. Multiply hPa by 100 or kPa by 1,000. A pause longer than 30 s starts a fresh zero. Weather, HVAC, temperature changes and aircraft pressurization can invalidate the model.
- A pressure within `sync_ms` of an absolute height can become a paired reference. Later observations use the [standard-atmosphere approximation](../src/geo.rs) against that reference. Each update is computed from the original anchor. A climb breaks the pressure-to-MSL chain so the same rise cannot be counted twice. Supply a new altitude to re-anchor.
- Pressure bounds use the extreme ratios allowed by both supplied measurement errors. The anchor error is added to the height change error. A missing error stays unknown. Known error contributions can still exhaust the absolute height budget. Without a valid pair or after budget exhaustion, a fresh relative pressure change may remain available.
- An explicit `vertical_conflict` clears pressure history and holds Z until a fresh absolute altitude. Delayed pressure sampled before the conflict cannot enter the recovered pair. A horizontal `conflict` independently clears XY. Signal both conflicts or reset if the whole segment is unreliable.

## Consent and segment boundaries

Create a session only with consent. `reset` discards all observations while preserving the permission state. `revoke` clears the session and disables processing. Both actions take effect even with malformed timestamp ordering. `grant` after withdrawal starts empty. New observations must be measured **strictly after** the receipt time of the last reset or restored permission.

A long journey, unknown clock change or unobserved movement warrants an explicit boundary. A network reconnection provides no absolute position. The caller stops collection and clears its own queues, display, persisted data and training state as applicable. Dropping engine state cannot erase files, securely overwrite process memory or withdraw previous output.

See the [time and consent tests](../tests/behavior.rs), [axis tests](../tests/three_axes.rs), [reacquisition tests](../tests/confirmation.rs) and [replay guide](replay.md).
