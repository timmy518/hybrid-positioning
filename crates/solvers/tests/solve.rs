use hp_solvers::{
    solve_ranges, solve_satellites, Ecef, Enu, Error, Geodetic, Range, Satellite, MAX_OBSERVATIONS,
};

fn close(a: f64, b: f64, tolerance: f64) {
    assert!(
        (a - b).abs() < tolerance,
        "{a} vs {b}, tolerance {tolerance}"
    );
}

fn local(east_m: f64, north_m: f64, up_m: f64) -> Enu {
    Enu {
        east_m,
        north_m,
        up_m,
    }
}

fn geo(latitude_deg: f64, longitude_deg: f64, ellipsoid_m: f64) -> Geodetic {
    Geodetic {
        latitude_deg,
        longitude_deg,
        ellipsoid_m,
    }
}

fn orbit(receiver: Ecef, bias_m: f64) -> Vec<Satellite> {
    [
        [15.6, 7.54, 20.14],
        [18.76, 2.75, 18.61],
        [17.61, 14.63, 13.48],
        [19.17, 0.61, 18.39],
        [-17.61, 14.63, 13.48],
        [-19.17, -0.61, 18.39],
        [2.0, 1.4, -26.0],
        [0.0, -26.0, 3.0],
    ]
    .into_iter()
    .enumerate()
    .map(|(id, xyz)| {
        let [x_m, y_m, z_m] = xyz.map(|v| v * 1e6);
        let range = (receiver.x_m - x_m)
            .hypot(receiver.y_m - y_m)
            .hypot(receiver.z_m - z_m);
        Satellite {
            id: id as u32,
            position: Ecef { x_m, y_m, z_m },
            pseudorange_m: range + bias_m,
            sigma_m: 2.0,
        }
    })
    .collect()
}

fn ranges(target: Enu) -> Vec<Range> {
    [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
        [5.0, 5.0, 10.0],
        [10.0, 10.0, 0.0],
    ]
    .into_iter()
    .enumerate()
    .map(|(id, [e, n, u])| Range {
        id: id as u32,
        anchor: local(e, n, u),
        distance_m: (target.east_m - e)
            .hypot(target.north_m - n)
            .hypot(target.up_m - u),
        sigma_m: 0.1,
    })
    .collect()
}

#[test]
fn earth_axes_and_geoid_sign_are_explicit() {
    let origin = geo(0.0, 0.0, 70.0);
    let ecef = local(-3.0, 4.0, 5.0).to_ecef(origin).unwrap();
    assert_eq!(
        ecef,
        Ecef {
            x_m: 6_378_212.0,
            y_m: -3.0,
            z_m: 4.0
        }
    );
    assert_eq!(origin.msl_m(20.0), Ok(50.0));
    assert_eq!(origin.msl_m(-20.0), Ok(90.0));
    assert_eq!(origin.msl_m(500.0), Err(Error::InvalidGeoid));
    for sign in [-1.0, 1.0] {
        let pole = Ecef {
            x_m: 0.0,
            y_m: 0.0,
            z_m: sign * 6_356_752.314_245,
        };
        let llh = pole.to_geodetic().unwrap();
        close(llh.latitude_deg, sign * 90.0, 1e-10);
        close(llh.ellipsoid_m, 0.0, 1e-6);
        assert_eq!(llh.longitude_deg, 0.0);
    }
}

#[test]
fn round_trip_at_date_line_high_latitude_and_negative_height() {
    for origin in [
        geo(-89.999_999, -179.999, -450.0),
        geo(54.0, 179.999, 350.0),
        geo(1.0, -28.0, 1e7),
    ] {
        let p = origin.to_ecef().unwrap().to_geodetic().unwrap();
        close(p.latitude_deg, origin.latitude_deg, 1e-10);
        close(p.longitude_deg, origin.longitude_deg, 1e-10);
        close(p.ellipsoid_m, origin.ellipsoid_m, 1e-7);
        let end = local(300.0, -865.0, -42.0)
            .to_ecef(origin)
            .unwrap()
            .to_geodetic()
            .unwrap();
        if origin.longitude_deg > 179.0 {
            assert!(end.longitude_deg < -179.0);
        }
        let result = end.to_ecef().unwrap().to_enu(origin).unwrap();
        close(result.east_m, 300.0, 1e-7);
        close(result.north_m, -865.0, 1e-7);
        close(result.up_m, -42.0, 1e-7);
    }
}

#[test]
fn ecef_solution_includes_signed_receiver_bias_and_redundancy() {
    for (point, bias) in [
        (geo(37.0, 127.0, 70.0), -500_000.0),
        (geo(-89.999, 170.0, -40.0), 2_000_000.0),
        (geo(0.0, -180.0, 15_000.0), 0.0),
    ] {
        let receiver = point.to_ecef().unwrap();
        let mut sats = orbit(receiver, bias);
        for _ in 0..2 {
            let result = solve_satellites(&sats).unwrap();
            close(result.position.x_m, receiver.x_m, 1e-5);
            close(result.position.y_m, receiver.y_m, 1e-5);
            close(result.position.z_m, receiver.z_m, 1e-5);
            close(result.clock_bias_m, bias, 1e-5);
            let q = result.quality;
            assert_eq!(q.degrees_of_freedom, 4);
            assert!(q.rms_residual_m < 1e-5);
            close(
                q.horizontal_error_m.hypot(q.vertical_error_m),
                2.0 * q.pdop,
                1e-9,
            );
            sats.reverse();
        }
    }
}

#[test]
fn four_satellites_solve_position_but_lack_redundancy() {
    let receiver = geo(37.0, 127.0, 70.0).to_ecef().unwrap();
    let sats = orbit(receiver, 21_000.0);
    let fix = solve_satellites(&sats[4..]).unwrap();
    assert_eq!(fix.quality.degrees_of_freedom, 0);
    close(fix.clock_bias_m, 21_000.0, 1e-5);
}

#[test]
fn weighted_satellite_fit_and_inconsistent_observation() {
    let receiver = geo(-48.0, 11.0, 50.0).to_ecef().unwrap();
    let mut sats = orbit(receiver, 1500.0);
    sats[2].pseudorange_m += 60.0;
    assert_eq!(solve_satellites(&sats), Err(Error::Inconsistent));
    sats[2].sigma_m = 100.0;
    let fix = solve_satellites(&sats).unwrap();
    close(fix.clock_bias_m, 1500.0, 0.05);
    close(fix.position.y_m, receiver.y_m, 0.05);
    assert!(fix.quality.rms_residual_m > 10.0);
    assert!(fix.quality.max_residual_sigma < 1.0);
}

#[test]
fn multilateration_with_minimal_and_noisy_sets() {
    let mut obs = ranges(local(1.2, -3.8, 4.0));
    let exact = solve_ranges(&obs[..4]).unwrap();
    close(exact.position.east_m, 1.2, 1e-7);
    close(exact.position.north_m, -3.8, 1e-7);
    close(exact.position.up_m, 4.0, 1e-7);
    assert_eq!(exact.quality.degrees_of_freedom, 1);
    obs[0].distance_m += 0.07;
    obs[3].distance_m -= 0.05;
    obs[4].distance_m += 0.08;
    let noisy = solve_ranges(&obs).unwrap();
    close(noisy.position.east_m, 1.2, 0.15);
    close(noisy.position.north_m, -3.8, 0.15);
    close(noisy.position.up_m, 4.0, 0.15);
    assert!(noisy.quality.rms_residual_m > 0.0);
    obs[1].distance_m += 2.0;
    assert_eq!(solve_ranges(&obs), Err(Error::Inconsistent));
}

#[test]
fn geometry_rejects_mirror_ambiguity_and_distant_target() {
    let obs = ranges(local(5.0, 5.0, 3.0));
    let mut anchors = [obs[0], obs[1], obs[2], obs[5]];
    assert_eq!(solve_ranges(&anchors), Err(Error::PoorGeometry));
    anchors[3].anchor.up_m = 0.0001;
    assert_eq!(solve_ranges(&anchors), Err(Error::PoorGeometry));
    assert_eq!(
        solve_ranges(&ranges(local(5000.0, 2.0, 3.0))),
        Err(Error::PoorGeometry)
    );
    let mut sats = orbit(geo(0.0, 0.0, 0.0).to_ecef().unwrap(), 0.0);
    for sat in &mut sats {
        sat.position.z_m = 16_000_000.0;
    }
    assert_eq!(solve_satellites(&sats), Err(Error::PoorGeometry));
}

#[test]
fn round_trips_at_inclusive_limits_without_relaxing_input_validation() {
    for h in [-100_000.0, 0.0, 100_000_000.0] {
        let origin = geo(63.2, 15.5, h);
        let recovered = origin.to_ecef().unwrap().to_geodetic().unwrap();
        close(recovered.ellipsoid_m, h, 1e-6);
        let offset = local(100_000.0, -100_000.0, 100_000.0);
        let recovered = offset.to_ecef(origin).unwrap().to_enu(origin).unwrap();
        close(recovered.east_m, offset.east_m, 1e-6);
        close(recovered.north_m, offset.north_m, 1e-6);
        close(recovered.up_m, offset.up_m, 1e-6);
        assert!(local(100_000.0 + 1e-7, 0.0, 0.0).to_ecef(origin).is_err());
    }
    assert!(geo(0.0, 0.0, -100_000.0 - 1e-7).to_ecef().is_err());
}

#[test]
fn symmetric_residuals_expand_errors_without_moving_the_solution() {
    let mut obs = Vec::new();
    for axis in 0..3 {
        for sign in [-1.0, 1.0] {
            let mut xyz = [0.0; 3];
            xyz[axis] = 5.0 * sign;
            obs.push(Range {
                id: obs.len() as u32,
                anchor: local(xyz[0], xyz[1], xyz[2]),
                distance_m: 5.15,
                sigma_m: 0.1,
            });
        }
    }
    let fix = solve_ranges(&obs).unwrap();
    close(fix.position.up_m, 0.0, 1e-8);
    close(fix.quality.rms_residual_m, 0.15, 1e-8);
    close(fix.quality.vertical_error_m, 0.15, 1e-8);
    close(fix.quality.horizontal_error_m, 0.15 * 2.0_f64.sqrt(), 1e-8);
    for row in &mut obs {
        row.distance_m = 5.25;
    }
    assert_eq!(solve_ranges(&obs), Err(Error::Inconsistent));
}

#[test]
fn rejects_missing_excess_and_duplicates() {
    let mut obs = ranges(local(3.0, 2.0, 1.0));
    assert_eq!(solve_ranges(&[]), Err(Error::ObservationCount));
    assert_eq!(solve_ranges(&obs[..3]), Err(Error::ObservationCount));
    assert_eq!(
        solve_ranges(&[obs[0]; MAX_OBSERVATIONS + 1]),
        Err(Error::ObservationCount)
    );
    obs[1].anchor = obs[0].anchor;
    assert_eq!(solve_ranges(&obs), Err(Error::Duplicate));
    let mut sats = orbit(geo(0.0, 0.0, 0.0).to_ecef().unwrap(), 0.0);
    assert_eq!(solve_satellites(&sats[..3]), Err(Error::ObservationCount));
    sats[0].id = sats[1].id;
    assert_eq!(solve_satellites(&sats), Err(Error::Duplicate));
}

#[test]
fn rejects_nonfinite_out_of_domain_and_extreme_inputs() {
    let origin = geo(0.0, 0.0, 0.0);
    assert!(geo(91.0, 0.0, 0.0).to_ecef().is_err());
    assert!(geo(0.0, -181.0, 0.0).to_ecef().is_err());
    assert!(Ecef {
        x_m: 0.0,
        y_m: 0.0,
        z_m: 0.0
    }
    .to_geodetic()
    .is_err());
    for v in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MAX,
        -f64::MAX,
    ] {
        assert!(geo(0.0, 0.0, v).to_ecef().is_err());
        assert!(local(0.0, v, 0.0).to_ecef(origin).is_err());
        assert!(origin.msl_m(v).is_err());
        let mut obs = ranges(local(1.0, 2.0, 3.0));
        obs[2].anchor.up_m = v;
        assert_eq!(solve_ranges(&obs), Err(Error::InvalidCoordinate));
        let mut sats = orbit(origin.to_ecef().unwrap(), 0.0);
        sats[1].position.x_m = v;
        assert_eq!(solve_satellites(&sats), Err(Error::InvalidCoordinate));
    }
    for v in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MAX] {
        let mut obs = ranges(local(1.0, 2.0, 3.0));
        obs[0].sigma_m = v;
        assert_eq!(solve_ranges(&obs), Err(Error::InvalidSigma));
        let mut sats = orbit(origin.to_ecef().unwrap(), 0.0);
        sats[0].pseudorange_m = v;
        assert_eq!(solve_satellites(&sats), Err(Error::InvalidDistance));
    }
}
