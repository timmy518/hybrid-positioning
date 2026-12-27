/// Returns (latitude, longitude) in degrees after an east/north step in metres.
///
/// Adds a straight step in the local tangent plane at zero ellipsoidal height
/// and projects back onto WGS84 along the surface normal. This approximates a
/// geodesic for short steps. Longitude wraps into [-180, 180).
///
/// Returns None for non-finite inputs, latitude outside (-90, 90), longitude
/// outside [-180, 180], steps over 10 km, or steps reaching or passing the
/// polar axis in the starting meridian plane.
pub fn offset_wgs84(
    latitude_deg: f64,
    longitude_deg: f64,
    east_m: f64,
    north_m: f64,
) -> Option<(f64, f64)> {
    const A: f64 = 6_378_137.0;
    const F: f64 = 1.0 / 298.257_223_563;
    const E2: f64 = F * (2.0 - F);
    if !latitude_deg.is_finite()
        || latitude_deg.abs() >= 90.0
        || !(-180.0..=180.0).contains(&longitude_deg)
        || !east_m.is_finite()
        || !north_m.is_finite()
        || east_m.hypot(north_m) > 10_000.0
    {
        return None;
    }

    if east_m == 0.0 && north_m == 0.0 {
        let lon = if longitude_deg == 180.0 {
            -180.0
        } else {
            longitude_deg
        };
        return Some((latitude_deg, lon));
    }

    let radius = |sin_lat: f64| A / (1.0 - E2 * sin_lat * sin_lat).sqrt();
    let (sin, cos) = latitude_deg.to_radians().sin_cos();
    // Earth-centred axes rotated so the starting longitude is zero.
    let n = radius(sin);
    let x = n * cos - north_m * sin;
    let z = n * (1.0 - E2) * sin + north_m * cos;
    if x <= 0.0 {
        return None;
    }
    let horizontal = x.hypot(east_m);
    let mut lat = latitude_deg.to_radians();
    // Solve for the geodetic latitude of the ellipsoid normal through the point.
    for _ in 0..6 {
        let s = lat.sin();
        lat = (z + E2 * radius(s) * s).atan2(horizontal);
    }
    let mut lon = longitude_deg + east_m.atan2(x).to_degrees();
    if lon >= 180.0 {
        lon -= 360.0;
    } else if lon < -180.0 {
        lon += 360.0;
    }
    let lat = lat.to_degrees();
    (lat.abs() < 90.0 && lon.is_finite()).then_some((lat, lon))
}

/// Estimates height change in metres, positive when current pressure is lower.
///
/// Assumes standard sea-level temperature (288.15 K) at the reference and
/// a 0.0065 K/m lapse rate. Intended for short changes in stable weather.
/// Both pressures must be in 30,000..=110,000 Pa, otherwise returns None.
pub fn relative_height_m(reference_pa: f64, current_pa: f64) -> Option<f64> {
    let valid = 30_000.0..=110_000.0;
    if !valid.contains(&reference_pa) || !valid.contains(&current_pa) {
        return None;
    }
    // Use log1p and expm1 to preserve small pressure differences.
    let delta = (current_pa - reference_pa) / reference_pa;
    Some(-(288.15 / 0.0065) * (0.190_263 * delta.ln_1p()).exp_m1())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stationary_step_preserves_coordinates_exactly() {
        assert_eq!(offset_wgs84(45.0, -1.0, 0.0, 0.0), Some((45.0, -1.0)));
    }

    #[test]
    fn equatorial_scales_and_signs() {
        let (lat, lon) = offset_wgs84(0.0, 0.0, 1000.0, -1000.0).unwrap();
        assert!((lat + 0.009_043_695).abs() < 1e-9);
        assert!((lon - 0.008_983_153).abs() < 1e-9);
        let (lat, lon) = offset_wgs84(60.0, 0.0, 1000.0, 0.0).unwrap();
        assert!((lon - 0.017_921_146).abs() < 1e-9);
        assert!(lat < 60.0);
    }

    #[test]
    fn wraps_both_ways() {
        for sign in [-1.0, 1.0] {
            let (_, lon) = offset_wgs84(0.0, sign * 179.999, sign * 1000.0, 0.0).unwrap();
            assert!((lon + sign * 179.992_016_847).abs() < 1e-9);
            assert_eq!(
                offset_wgs84(0.0, sign * 180.0, 0.0, 0.0),
                Some((0.0, -180.0))
            );
        }
    }

    #[test]
    fn rejects_invalid_coordinates_pole_crossings_and_long_steps() {
        for sign in [-1.0, 1.0] {
            assert!(offset_wgs84(sign * 90.0, 0.0, 0.0, 0.0).is_none());
            assert!(offset_wgs84(sign * 89.999, 0.0, 0.0, sign * 120.0).is_none());
            assert!(offset_wgs84(0.0, sign * 180.01, 0.0, 0.0).is_none());
        }
        assert!(offset_wgs84(0.0, 0.0, 6000.0, 8000.0).is_some());
        assert!(offset_wgs84(0.0, 0.0, 6000.0, 8001.0).is_none());
    }

    #[test]
    fn rejects_non_finite_inputs() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(offset_wgs84(v, 0.0, 0.0, 0.0).is_none());
            assert!(offset_wgs84(0.0, v, 0.0, 0.0).is_none());
            assert!(offset_wgs84(0.0, 0.0, v, 0.0).is_none());
            assert!(offset_wgs84(0.0, 0.0, 0.0, v).is_none());
            assert!(relative_height_m(v, 100_000.0).is_none());
            assert!(relative_height_m(100_000.0, v).is_none());
        }
    }

    #[test]
    fn height_sign_scale_and_bounds() {
        assert!((relative_height_m(101_325.0, 100_000.0).unwrap() - 110.88).abs() < 0.02);
        assert!(relative_height_m(100_000.0, 101_325.0).unwrap() < 0.0);
        for p in [30_000.0, 110_000.0] {
            assert_eq!(relative_height_m(p, p), Some(0.0));
        }
        for p in [29_999.0, 110_001.0] {
            assert!(relative_height_m(p, 100_000.0).is_none());
            assert!(relative_height_m(100_000.0, p).is_none());
        }
    }
}
