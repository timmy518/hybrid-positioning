# Independent single-epoch 3D solvers

`hp-solvers` is an optional Rust library with a small `hp-solve` command. It has no external dependencies. The engine can run without it. Each call uses one time-aligned set of corrected satellite pseudoranges or surveyed UWB / Wi-Fi RTT ranges. It reads no device state, clock, network or location database.

## Run the synthetic examples

Run from the repository root in a POSIX shell. Both commands write one schema 2 [replay input](replay.md) line to standard output. Diagnostics go to standard error. Failed solves return a nonzero status and emit no fix.

```sh
cargo run --locked -q -p hp-solvers -- satellite 1000 1042 20 < crates/solvers/fixtures/satellite.txt
cargo run --locked -q -p hp-solvers -- range 2300 2389 20 37 127 70 < crates/solvers/fixtures/range.txt
```

In PowerShell, pipe the rows into the command.

```powershell
Get-Content crates/solvers/fixtures/satellite.txt | cargo run --locked -q -p hp-solvers -- satellite 1000 1042 20
Get-Content crates/solvers/fixtures/range.txt | cargo run --locked -q -p hp-solvers -- range 2300 2389 20 37 127 70
```

- The [synthetic satellite set](../crates/solvers/fixtures/satellite.txt) has a receiver at 0° latitude, 0° longitude and 70 m ellipsoidal height. Expect a clock bias near +75,000 m, `source` of `satellite`, `msl_m` near 50 and a modelled horizontal error near 2.08 m.
- The [synthetic ranges](../crates/solvers/fixtures/range.txt) intersect at 3 m east, 4 m north and 2 m up from the survey origin. Expect `source` of `radio`, coordinates near 37.00003604°, 127.00003370°, `msl_m` near 52 and a modelled horizontal error of 0.1 m.

These are independent synthetic sessions. To replay one, pipe its standard output into `cargo run --locked -q -p hp-replay -- -`. The replay engine applies its own age and error limits. Check the solver exit status even when piping.

## Supply an epoch

```text
hp-solve satellite MEASURED_MS RECEIVED_MS GEOID_M|-
hp-solve range MEASURED_MS RECEIVED_MS GEOID_M|- LAT_DEG LON_DEG ELLIPSOID_M
```

Supply unsigned 64-bit millisecond times on one monotonic clock. Delivery must be at or after measurement. The command preserves both values without adjusting for the estimated receiver clock bias.

Use one whitespace-separated row per observation on standard input. End the epoch with EOF. Each UTF-8 line is limited to 1,024 bytes including its line ending. A leading UTF-8 BOM is accepted. Omit headers and blank lines.

| Command | Fields in order | Required preparation |
| --- | --- | --- |
| `satellite` | `id x_m y_m z_m corrected_pseudorange_m sigma_m` | Supply the satellite position at transmission in the reception epoch's Earth-centred, Earth-fixed (ECEF) frame. Account for Earth rotation, satellite clocks, atmospheric delays and other applicable corrections upstream. Leave one common receiver clock bias in the ranges. |
| `range` | `id east_m north_m up_m distance_m sigma_m` | Use surveyed Cartesian east, north and up (ENU) coordinates in one frame and calibrated one-way slant distances. Convert round-trip times and remove equipment delays upstream. Supply the WGS84 origin's latitude, longitude and ellipsoidal height as the last three arguments. |

The caller must verify time alignment, reference positions and signal validity. The library does not decode RF, compute ephemerides, check satellite visibility or estimate inter-system biases. Normalize different constellation clocks before combining them. Do not mix range types or epochs. Each `id` is a unique unsigned 32-bit number within that set. Use one row per physical reference. The `sigma_m` field is the assumed standard deviation of the corrected distance.

The library exposes `solve_satellites(&[Satellite])` for ECEF position and clock bias in metres, and `solve_ranges(&[Range])` for local ENU position without requiring a geographic origin. Both return `Quality` or a typed error. Use `Enu::to_ecef(origin)` and `Ecef::to_geodetic()` to map a local result to WGS84. The reverse path uses `Geodetic::to_ecef()` and `Ecef::to_enu(origin)`.

### Heights

Supply geoid undulation **at the solution** in metres on the same datum. `Geodetic::msl_m` and the CLI compute orthometric height as `H = h - N`. Use `-` for an unknown geoid. In that case the replay input omits both `msl_m` and `vertical_error_m`. Use zero only when the undulation is known to be zero. A local up component alone gives no absolute elevation.

## Assumptions and rejection rules

The satellite model is `pseudorange = distance + clock_bias_m`. Its iteration starts at Earth centre. Local multilateration starts from centred squared-distance equations. Both then minimize squared range residuals weighted by `1 / sigma_m²` using Gauss–Newton steps and Givens QR. Solver scratch space is bounded. The following limits define this implementation's domain and screening choices.

| Check | Accepted input or result |
| --- | --- |
| Set and errors | 4 to 128 finite observations, unique IDs, reference separation at least 0.0001 m, sigma from 0.0001 to 1,000 m |
| Satellite | ECEF reference radius 10,000 to 60,000 km, positive pseudorange up to 100,000 km, solved ellipsoidal height from −12 to 100 km |
| Local | Each ENU component within ±100 km, positive distances up to 350 km |
| Conversions | Latitude within ±90°, longitude within ±180°, ellipsoidal height from −100 to 100,000 km, geoid within ±200 m |
| Geometry | Full rank, centred reference coordinates with Frobenius condition number at most 1,000 and final unweighted position dilution of precision (PDOP) at most 12 |
| Iteration | Every position and clock step at most 0.000001 m in magnitude within 32 iterations |
| Residuals | Each absolute residual divided by its sigma at most 5, and root sum of squared normalized residuals divided by the square root of the residual degrees of freedom at most 3 |

Four satellites determine four unknowns and leave **zero residual degrees of freedom**. The CLI warns about this. The numerical residual check uses a denominator of one in that case and cannot validate the solution independently. Prefer redundant observations. Coplanar anchors cannot resolve the mirrored 3D solutions. Even a passing set can have shared biases, multipath or a wrong solution.

`Quality` reports PDOP, unweighted RMS residual in metres, maximum absolute residual in sigma units and residual degrees of freedom. Error estimates use the linearized covariance from the weighted QR factorization. The horizontal value is the square root of the sum of east and north variances. The vertical value is the square root of up variance. Both are multiplied by the residual scale above when it exceeds one. Satellite errors use the receiver tangent axes. Local errors use the survey axes, so keep the site small enough for those axes to approximate the receiver axes.

These estimates assume independent unbiased ranges, correct sigmas and exact reference positions, origin and geoid. They exclude survey and datum uncertainty and carry no guaranteed coverage probability. The examples test arithmetic only. Run `cargo test --locked -p hp-solvers` for synthetic regression tests.
