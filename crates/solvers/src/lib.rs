//! Offline single-epoch positioning with externally prepared observations.
//! Provide one time-aligned observation per satellite or surveyed anchor.
//! All positions and range errors are in metres. No ephemeris or RF decoding.
#![forbid(unsafe_code)]

mod geo;
mod qr;

use geo::dot;
pub use geo::{Ecef, Enu, Geodetic};
use qr::Qr;

/// Upper bound on the number of observations in a single solve.
pub const MAX_OBSERVATIONS: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    ObservationCount,
    InvalidCoordinate,
    InvalidGeoid,
    InvalidDistance,
    InvalidSigma,
    Duplicate,
    PoorGeometry,
    NoConvergence,
    Inconsistent,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::ObservationCount => "expected 4 to 128 observations",
            Self::InvalidCoordinate => "coordinate outside the supported domain",
            Self::InvalidGeoid => "geoid height outside -200 to 200 m",
            Self::InvalidDistance => "distance outside the supported domain",
            Self::InvalidSigma => "range sigma outside 0.0001 to 1000 m",
            Self::Duplicate => "duplicate identifier or reference position",
            Self::PoorGeometry => "insufficient 3D geometry",
            Self::NoConvergence => "solution did not converge",
            Self::Inconsistent => "residuals exceed the range error model",
        })
    }
}
impl std::error::Error for Error {}

/// A corrected pseudorange with the common receiver clock term still present.
/// Express the transmit position in the reception epoch's ECEF frame.
#[derive(Clone, Copy, Debug)]
pub struct Satellite {
    pub id: u32,
    pub position: Ecef,
    pub pseudorange_m: f64,
    /// Standard deviation of the corrected range.
    pub sigma_m: f64,
}

/// A calibrated slant range to a surveyed anchor in one common ENU frame.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub id: u32,
    pub anchor: Enu,
    pub distance_m: f64,
    /// Standard deviation of the calibrated range.
    pub sigma_m: f64,
}

/// Linearized error estimates assume independent, unbiased range errors
/// and exact reference coordinates. They do not guarantee containment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Number of redundant measurements. Zero precludes a residual test.
    pub degrees_of_freedom: usize,
    /// Position dilution of precision for unit weights.
    pub pdop: f64,
    pub rms_residual_m: f64,
    /// Maximum absolute residual divided by the corresponding input sigma.
    pub max_residual_sigma: f64,
    /// Root sum of east and north variances, after residual scaling.
    pub horizontal_error_m: f64,
    /// Square root of up variance, after residual scaling.
    pub vertical_error_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SatelliteFix {
    pub position: Ecef,
    /// Positive when the pseudoranges exceed geometric distances.
    pub clock_bias_m: f64,
    pub quality: Quality,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeFix {
    pub position: Enu,
    /// East, north and up refer to the survey frame.
    pub quality: Quality,
}

#[derive(Clone, Copy, Default)]
struct Observation {
    id: u32,
    point: [f64; 3],
    distance: f64,
    sigma: f64,
}

/// Solve for ECEF position and one common clock bias, starting at Earth centre.
/// Exactly four satellites give no redundant check on the measurements.
pub fn solve_satellites(satellites: &[Satellite]) -> Result<SatelliteFix, Error> {
    let rows = satellites.iter().map(|sat| Observation {
        id: sat.id,
        point: sat.position.xyz(),
        distance: sat.pseudorange_m,
        sigma: sat.sigma_m,
    });
    let (xyz, clock_bias_m, quality) = solve::<4>(rows)?;
    let [x_m, y_m, z_m] = xyz;
    Ok(SatelliteFix {
        position: Ecef { x_m, y_m, z_m },
        clock_bias_m,
        quality,
    })
}

/// Solve for an unrestricted local 3D position. A flat anchor layout is
/// ambiguous across its plane, even if a local linearization has full rank.
pub fn solve_ranges(ranges: &[Range]) -> Result<RangeFix, Error> {
    let rows = ranges.iter().map(|range| Observation {
        id: range.id,
        point: range.anchor.xyz(),
        distance: range.distance_m,
        sigma: range.sigma_m,
    });
    let (xyz, _, quality) = solve::<3>(rows)?;
    let position = Enu::from_solution(xyz)?;
    Ok(RangeFix { position, quality })
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn norm(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

impl Observation {
    fn validate(&self, satellite: bool) -> Result<(), Error> {
        let (valid, max_distance) = if satellite {
            (
                (10_000_000.0..=60_000_000.0).contains(&norm(self.point)),
                100_000_000.0,
            )
        } else {
            (self.point.iter().all(|x| x.abs() <= 100_000.0), 350_000.0)
        };
        if !valid {
            return Err(Error::InvalidCoordinate);
        }
        if !(self.distance > 0.0 && self.distance <= max_distance) {
            return Err(Error::InvalidDistance);
        }
        if !(0.0001..=1000.0).contains(&self.sigma) {
            return Err(Error::InvalidSigma);
        }
        Ok(())
    }
}

// Centring cancels the unknown squared receiver norm from the local
// squared-distance equations. This is only a seed for the range-domain fit.
// Also check the spatial span independently of the final line-of-sight fit.
fn initial_position(obs: &[Observation], satellite: bool) -> Result<[f64; 3], Error> {
    let count = obs.len() as f64;
    let centre = std::array::from_fn(|i| obs.iter().map(|o| o.point[i]).sum::<f64>() / count);
    let mut span = Qr::<3>::new();
    let mut spread = 0.0;
    for o in obs {
        let delta = sub(o.point, centre);
        let square = dot(delta, delta);
        spread += square;
        // The RHS has an unknown common term. The centred design columns
        // are orthogonal to the constant vector, so it drops out of the fit.
        let rhs = if satellite {
            0.0
        } else {
            (square - o.distance * o.distance) * 0.5
        };
        span.add(delta, rhs);
    }
    let inverse_spread = trace(span.spatial_columns()?);
    if spread * inverse_spread > 1e6 {
        return Err(Error::PoorGeometry);
    }
    if satellite {
        return Ok([0.0; 3]);
    }
    let offset = span.solve()?;
    Ok(std::array::from_fn(|i| centre[i] + offset[i]))
}

fn trace<const N: usize>(cols: [[f64; 3]; N]) -> f64 {
    cols.iter().map(|c| dot(*c, *c)).sum()
}

// N = 3 for local ranges, 4 for pseudoranges with an extra clock column.
fn solve<const N: usize>(
    rows: impl ExactSizeIterator<Item = Observation>,
) -> Result<([f64; 3], f64, Quality), Error> {
    let count = rows.len();
    if !(4..=MAX_OBSERVATIONS).contains(&count) {
        return Err(Error::ObservationCount);
    }
    let satellite = N == 4;
    let mut data = [Observation::default(); MAX_OBSERVATIONS];
    for (i, row) in rows.enumerate() {
        row.validate(satellite)?;
        if data[..i]
            .iter()
            .any(|o| o.id == row.id || norm(sub(o.point, row.point)) < 1e-4)
        {
            return Err(Error::Duplicate);
        }
        data[i] = row;
    }
    let obs = &data[..count];
    let mut xyz = initial_position(obs, satellite)?;
    let mut clock = 0.0;
    for _ in 0..32 {
        let mut weighted = Qr::<N>::new();
        let mut geometry = Qr::<N>::new();
        let mut rss = 0.0;
        let mut normalized_rss = 0.0;
        let mut peak = 0.0_f64;
        for o in obs {
            let offset = sub(xyz, o.point);
            let distance = norm(offset);
            if distance < 1e-8 || !distance.is_finite() {
                return Err(Error::PoorGeometry);
            }
            let mut row = [1.0; N];
            row[..3].copy_from_slice(&offset.map(|x| x / distance));
            let residual = o.distance - (distance + clock);
            let normalized = residual / o.sigma;
            weighted.add(row.map(|x| x / o.sigma), normalized);
            geometry.add(row, 0.0);
            rss += residual * residual;
            normalized_rss += normalized * normalized;
            peak = peak.max(normalized.abs());
        }
        let step = weighted.solve()?;
        // Evaluate diagnostics at the same point as the returned solution.
        if step.iter().all(|v| v.abs() <= 1e-6) {
            let pdop = trace(geometry.spatial_columns()?).sqrt();
            if !pdop.is_finite() || pdop > 12.0 {
                return Err(Error::PoorGeometry);
            }
            let dof = count - N;
            let scale = (normalized_rss / dof.max(1) as f64).sqrt();
            if peak > 5.0 || scale > 3.0 {
                return Err(Error::Inconsistent);
            }
            let mut columns = weighted.spatial_columns()?;
            if satellite {
                let [x_m, y_m, z_m] = xyz;
                let receiver = Ecef { x_m, y_m, z_m }.to_geodetic()?;
                let height = geo::snap_boundary(receiver.ellipsoid_m, -12_000.0, 100_000.0);
                if !(-12_000.0..=100_000.0).contains(&height) {
                    return Err(Error::InvalidCoordinate);
                }
                let axes = receiver.axes();
                columns = columns.map(|column| axes.map(|axis| dot(column, axis)));
            }
            let mut horizontal = 0.0;
            let mut vertical = 0.0;
            for [e, n, u] in columns {
                horizontal += e * e + n * n;
                vertical += u * u;
            }
            let quality = Quality {
                degrees_of_freedom: dof,
                pdop,
                rms_residual_m: (rss / count as f64).sqrt(),
                max_residual_sigma: peak,
                horizontal_error_m: horizontal.sqrt() * scale.max(1.0),
                vertical_error_m: vertical.sqrt() * scale.max(1.0),
            };
            return Ok((xyz, clock, quality));
        }
        for (x, d) in xyz.iter_mut().zip(step) {
            *x += d;
        }
        if satellite {
            clock += step[3];
        }
    }
    Err(Error::NoConvergence)
}
