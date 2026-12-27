//! Conversion for a short straight segment with a known direction of travel.
//! The host must establish the actual heading, its uncertainty and continuity.
use crate::Sample;

/// Create a horizontal motion increment from odometry or a calibrated walk.
///
/// Heading is clockwise from true north in [0, 360) degrees. Supply horizontal
/// distance (not slope distance), a nonnegative distance bound in meters and
/// a heading bound in [0, 180] degrees including uncertainty in device alignment.
/// Change in direction requires a new segment. A step count alone gives no heading.
///
/// Returns `None` for invalid bounds, missing values or a distance over 10 km.
/// The returned error adds the distance bound to the maximum rotation chord.
/// No statistical independence between these errors is assumed.
pub fn travel(
    distance_m: f64,
    heading_deg: f64,
    distance_error_m: f64,
    heading_error_deg: f64,
) -> Option<Sample> {
    if !(0.0..=10_000.0).contains(&distance_m)
        || !(0.0..360.0).contains(&heading_deg)
        || !distance_error_m.is_finite()
        || distance_error_m < 0.0
        || !(0.0..=180.0).contains(&heading_error_deg)
    {
        return None;
    }
    let (sin, cos) = heading_deg.to_radians().sin_cos();
    let error_m =
        distance_error_m + 2.0 * distance_m * (heading_error_deg.to_radians() / 2.0).sin();
    if !error_m.is_finite() {
        return None;
    }
    Some(Sample::Motion {
        east_m: distance_m * sin,
        north_m: distance_m * cos,
        error_m,
    })
}

/// Convert counted steps on a straight path into one motion increment.
///
/// `step_m` is the calibrated horizontal distance per step. Its bound must
/// include calibration and step-length variation. Missed/duplicate steps or
/// uncertain heading require a new segment or a separate uncertainty model.
/// `count` and `step_m` must both be positive. See [travel] for angle units.
pub fn steps(
    count: u32,
    step_m: f64,
    heading_deg: f64,
    step_error_m: f64,
    heading_error_deg: f64,
) -> Option<Sample> {
    if count == 0 || step_m <= 0.0 {
        return None;
    }
    let n = f64::from(count);
    travel(n * step_m, heading_deg, n * step_error_m, heading_error_deg)
}
