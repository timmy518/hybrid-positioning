use hybrid_positioning::{steps, travel, Sample};

#[test]
fn step_length_and_heading_have_separate_units() {
    for (degrees, east, north) in [
        (0.0, 0.0, 3.0),
        (90.0, 3.0, 0.0),
        (180.0, 0.0, -3.0),
        (270.0, -3.0, 0.0),
    ] {
        let Sample::Motion {
            east_m,
            north_m,
            error_m,
        } = steps(4, 0.75, degrees, 0.05, 0.0).unwrap()
        else {
            panic!()
        };
        assert!((east_m - east).abs() < 1e-12 && (north_m - north).abs() < 1e-12);
        assert!((error_m - 0.2).abs() < 1e-12);
    }
    assert_eq!(
        steps(4, 0.75, 30.0, 0.05, 20.0),
        travel(3.0, 30.0, 0.2, 20.0)
    );
}

#[test]
fn heading_uncertainty_bounds_a_rotated_displacement_without_cancellation() {
    for angle in [0.0, 1.0, 15.0, 90.0, 150.0, 180.0] {
        let Sample::Motion {
            east_m,
            north_m,
            error_m,
        } = travel(100.0, 45.0, 2.0, angle).unwrap()
        else {
            panic!()
        };
        for turn in [-angle, angle] {
            for d in [98.0, 102.0] {
                let (s, c) = (45.0 + turn).to_radians().sin_cos();
                assert!((d * s - east_m).hypot(d * c - north_m) <= error_m + 1e-12);
            }
        }
    }
}

#[test]
fn invalid_measurements_and_unknown_bearings_are_rejected() {
    for n in [-1.0, f64::INFINITY, f64::NAN] {
        assert!(travel(n, 0.0, 0.0, 0.0).is_none());
        assert!(travel(0.0, n, 0.0, 0.0).is_none());
        assert!(travel(0.0, 0.0, n, 0.0).is_none());
        assert!(travel(0.0, 0.0, 0.0, n).is_none());
    }
    assert!(travel(1.0, 360.0, 0.0, 0.0).is_none());
    assert!(travel(1.0, 0.0, 0.0, 181.0).is_none());
    assert!(steps(0, 0.75, 0.0, 0.1, 1.0).is_none());
    assert!(steps(1, 0.0, 0.0, 0.1, 1.0).is_none());
    assert!(steps(u32::MAX, 0.75, 0.0, 0.1, 1.0).is_none());
}
