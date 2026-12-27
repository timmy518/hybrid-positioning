use crate::{Position, Reason, Source};

/// Optional continuity check for absolute horizontal fixes.
/// The first fix and any fix after an interruption need another observation
/// from the same source before a coordinate is published.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Confirmation {
    /// Largest plausible horizontal speed, in meters per second.
    pub max_speed_mps: f64,
    /// Maximum interval between two consecutive fixes in milliseconds.
    pub max_interval_ms: u64,
}

#[derive(Default)]
pub(super) struct History {
    // A pending observation is evidence for a comparison only. Its coordinates
    // cannot reach the public snapshot or update the vertical reference.
    previous: Option<([f64; 3], f64, u64, Source)>,
}

impl History {
    pub(super) fn waiting(&self) -> bool {
        self.previous.is_some()
    }

    pub(super) fn check(
        &mut self,
        policy: Confirmation,
        point: Position,
        source: Source,
    ) -> Option<Reason> {
        let xyz = surface(point.latitude_deg, point.longitude_deg);
        let current = (xyz, point.horizontal_error_m, point.measured_ms, source);
        let Some((last, error, time, origin)) = self.previous.replace(current) else {
            return Some(Reason::AwaitingFix);
        };
        // The horizontal time watermark already rejected duplicate and older fixes.
        let dt = point.measured_ms - time;
        if source != origin || dt > policy.max_interval_ms {
            return Some(Reason::AwaitingFix);
        }
        // The 3D chord between points on the ellipsoid is a lower bound on
        // travel along the surface. It is continuous at the antimeridian.
        let distance = (xyz[0] - last[0])
            .hypot(xyz[1] - last[1])
            .hypot(xyz[2] - last[2]);
        let allowed =
            error + point.horizontal_error_m + policy.max_speed_mps * (dt as f64 / 1000.0);
        (distance > allowed + 1e-8).then_some(Reason::Conflict)
    }
}

fn surface(lat: f64, lon: f64) -> [f64; 3] {
    const F: f64 = 1.0 / 298.257_223_563;
    const E2: f64 = F * (2.0 - F);
    let (s, c) = lat.to_radians().sin_cos();
    let (sl, cl) = lon.to_radians().sin_cos();
    let n = 6_378_137.0 / (1.0 - E2 * s * s).sqrt();
    [n * c * cl, n * c * sl, n * (1.0 - E2) * s]
}
