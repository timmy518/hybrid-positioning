use hybrid_positioning::{
    relative_height_m, Config, Engine, Event, Metadata, Mode, Policy, Reason, Sample, Source, State,
};

fn at(ms: u64, sample: Sample) -> Event {
    Event {
        measured_ms: ms,
        received_ms: ms,
        sample,
    }
}
fn fix(msl_m: Option<f64>) -> Sample {
    Sample::Fix {
        latitude_deg: 37.0,
        longitude_deg: 127.0,
        horizontal_error_m: 4.0,
        msl_m,
    }
}
fn motion() -> Sample {
    Sample::Motion {
        east_m: 3.0,
        north_m: 4.0,
        error_m: 0.5,
    }
}
fn baro(pressure_pa: f64) -> Sample {
    Sample::Pressure { pressure_pa }
}
fn climb(up_m: f64) -> Sample {
    Sample::Climb { up_m, error_m: 0.5 }
}
fn accuracy(m: f64) -> Metadata {
    Metadata {
        vertical_error_m: Some(m),
        ..Metadata::default()
    }
}
fn pressure_error(pa: f64) -> Metadata {
    Metadata {
        pressure_error_pa: Some(pa),
        source: Source::Barometer,
        ..Metadata::default()
    }
}
fn source(source: Source) -> Metadata {
    Metadata {
        source,
        ..Metadata::default()
    }
}
fn new(policy: Policy) -> Engine {
    Engine::with_policy(Config::default(), policy).unwrap()
}

#[test]
fn paired_pressure_and_motion_give_xyz_and_separate_msl() {
    let mut engine = Engine::default();
    let first = engine.push_with(at(1_000, fix(Some(50.0))), accuracy(1.5));
    let origin = first.xyz().unwrap();
    assert_eq!((origin.x_m, origin.y_m, origin.z_m), (0.0, 0.0, 0.0));
    engine.push_with(at(1_000, baro(100_000.0)), pressure_error(2.0));
    let partial = engine.push(at(2_000, motion()));
    assert_eq!(partial.position.unwrap().msl_m, None);
    assert_eq!(partial.vertical.msl_m, Some(50.0));
    assert!(!partial.synchronized);
    assert_eq!(partial.xyz(), None);
    let result = engine.push_with(at(2_000, baro(99_964.0)), pressure_error(2.0));
    let xyz = result.xyz().unwrap();
    assert_eq!((xyz.x_m, xyz.y_m, xyz.reference_ms), (3.0, 4.0, 1_000));
    assert!((xyz.z_m - 3.036_864_515_313).abs() < 1e-9);
    assert_eq!((xyz.horizontal_ms, xyz.vertical_ms), (2_000, 2_000));
    let pos = result.position.unwrap();
    assert_eq!(result.vertical.msl_m, Some(50.0 + xyz.z_m));
    assert_eq!(pos.msl_m, result.vertical.msl_m);
    assert!((pos.latitude_deg - 37.000_036_043_29).abs() < 1e-10);
    assert!((pos.longitude_deg - 127.000_033_703_46).abs() < 1e-10);
    assert_eq!(pos.horizontal_error_m, 4.5);
    assert_eq!(result.local.unwrap().error_m, 0.5);
    assert_eq!(result.source, Some(Source::Inertial));
    assert_eq!(result.vertical.source, Some(Source::Barometer));
    let bound = result.vertical.error_m.unwrap();
    assert!((bound - 1.837_419_122_9).abs() < 1e-8);
    for a in [99_998.0, 100_002.0] {
        for b in [99_962.0, 99_966.0] {
            assert!((relative_height_m(a, b).unwrap() - xyz.z_m).abs() + 1.5 <= bound + 1e-10);
        }
    }
}

#[test]
fn origins_and_times_are_distinct_requirements() {
    let mut e = Engine::default();
    e.push(at(100, fix(None)));
    let same_time = e.push(at(100, Sample::Altitude { msl_m: -5.0 }));
    assert_eq!(same_time.xyz().unwrap().z_m, 0.0);
    let synced = e.push(at(350, motion()));
    assert_eq!(synced.position.unwrap().msl_m, Some(-5.0));
    assert!(synced.xyz().is_some());
    assert!(e.push(at(351, motion())).xyz().is_none());
    let rebased = e.push(at(351, Sample::Altitude { msl_m: -4.0 }));
    assert!(rebased.synchronized);
    assert_eq!(rebased.position.unwrap().msl_m, Some(-4.0));
    assert_eq!(rebased.xyz(), None);
    let reset = e.push(at(352, fix(Some(-3.0))));
    assert_eq!(reset.xyz().unwrap().reference_ms, 352);
    assert_eq!(reset.local.unwrap().east_m, 0.0);
}

#[test]
fn missing_geographic_reference_allows_only_relative_displacements() {
    let mut e = Engine::default();
    let xy = e.push(at(100, motion()));
    assert_eq!(xy.vertical.up_m, None);
    let v = e.push(at(100, climb(-2.0)));
    assert!(v.position.is_none());
    assert!(v.vertical.msl_m.is_none());
    assert_eq!(
        (v.state, v.vertical.state),
        (State::Relative, State::Relative)
    );
    assert_eq!(v.xyz().unwrap().z_m, -2.0);
    e.push(at(110, motion()));
    let v = e.push(at(110, climb(1.0)));
    let xyz = v.xyz().unwrap();
    assert_eq!((xyz.x_m, xyz.y_m, xyz.z_m), (6.0, 8.0, -1.0));
    assert_eq!(v.vertical.error_m, Some(1.0));
}

#[test]
fn fresh_pressure_without_a_paired_anchor_cannot_supply_msl() {
    let mut e = Engine::default();
    e.push(at(5, fix(Some(60.0))));
    let v = e.push(at(256, baro(100_000.0)));
    assert_eq!(v.vertical.state, State::Relative);
    assert_eq!(v.vertical.msl_m, None);
    assert!(v.xyz().is_none());
    e.push(at(400, baro(99_985.0)));
    e.push(at(420, Sample::Altitude { msl_m: 90.0 }));
    let v = e.push(at(900, baro(99_970.0)));
    assert_eq!(v.vertical.reference_ms, Some(420));
    assert_eq!(v.relative_height.unwrap().reference_ms, 256);
    assert_eq!(
        v.vertical.msl_m,
        Some(90.0 + relative_height_m(99_985.0, 99_970.0).unwrap())
    );
    assert!(v.vertical.error_m.is_none());
}

#[test]
fn pressure_pairing_is_inclusive_and_not_recursively_rebased() {
    for (p, h) in [(1_000, 1_250), (1_250, 1_000), (1_000, 1_000)] {
        let mut e = Engine::default();
        if p <= h {
            e.push(at(p, baro(100_000.0)));
            e.push(at(h, fix(Some(30.0))));
        } else {
            e.push(at(h, fix(Some(30.0))));
            e.push(at(p, baro(100_000.0)));
        }
        e.push(at(1_600, baro(99_960.0)));
        let later = e.push(at(2_000, baro(99_930.0)));
        assert_eq!(later.vertical.reference_ms, Some(h));
        assert_eq!(
            later.vertical.msl_m,
            Some(30.0 + relative_height_m(100_000.0, 99_930.0).unwrap())
        );
        let idle = e.push(at(32_001, baro(99_920.0)));
        assert_eq!(idle.vertical.state, State::Relative);
        assert_eq!(idle.vertical.up_m, Some(0.0));
        assert_eq!(idle.vertical.reference_ms, Some(32_001));
    }
}

#[test]
fn direct_climb_breaks_barometric_chain_without_double_counting() {
    let mut e = Engine::default();
    e.push_with(at(1, fix(Some(5.0))), accuracy(1.0));
    e.push(at(1, baro(100_000.0)));
    let v = e.push(at(2, climb(2.0)));
    assert_eq!(v.vertical.msl_m, Some(7.0));
    assert_eq!(v.vertical.error_m, Some(1.5));
    let p = e.push(at(500, baro(99_950.0)));
    assert_eq!(p.vertical.msl_m, None);
    assert_eq!(p.vertical.up_m, relative_height_m(100_000.0, 99_950.0));
}

#[test]
fn vertical_and_horizontal_age_and_gap_are_independent() {
    let mut e = new(Policy {
        max_vertical_age_ms: 500,
        max_vertical_gap_ms: 1_000,
        ..Policy::default()
    });
    e.push(at(1, fix(Some(9.0))));
    assert_eq!(
        e.push(at(501, Sample::Tick)).vertical.state,
        State::Confirmed
    );
    let expired = e.push(at(502, Sample::Tick));
    assert_eq!(expired.vertical.reason, Reason::Stale);
    assert_eq!(expired.state, State::Confirmed);
    let v = e.push(at(1_001, climb(-1.0)));
    assert_eq!(v.vertical.msl_m, Some(8.0));
    assert_eq!(
        e.push(at(1_002, Sample::Tick)).vertical.reason,
        Reason::GapExceeded
    );
    let v = e.push(at(1_003, climb(2.0)));
    assert_eq!(v.vertical.state, State::Relative);
    assert_eq!(v.vertical.up_m, Some(2.0));
    let mut e = new(Policy {
        max_vertical_age_ms: 7_000,
        ..Policy::default()
    });
    e.push(at(0, fix(Some(0.0))));
    let v = e.push(at(5_001, Sample::Tick));
    assert_eq!(v.state, State::Unknown);
    assert_eq!(v.local, None);
    assert_eq!(v.vertical.msl_m, Some(0.0));
    assert_eq!(v.xyz(), None);
}

#[test]
fn invalid_or_incomplete_vertical_accuracy_never_becomes_zero() {
    let mut e = new(Policy {
        max_vertical_error_m: 1.0,
        ..Policy::default()
    });
    for (n, error) in [f64::NAN, f64::INFINITY, -1.0, 1.1].into_iter().enumerate() {
        let d = e.push_with(at(n as u64, fix(Some(0.0))), accuracy(error));
        assert_eq!(d.state, State::Confirmed);
        assert!(d.position.unwrap().msl_m.is_none());
        assert_eq!(d.vertical.state, State::Unknown);
        assert_eq!(
            d.vertical.reason,
            if error == 1.1 {
                Reason::ErrorExceeded
            } else {
                Reason::Invalid
            }
        );
    }
    e.push(at(10, fix(Some(0.0))));
    assert!(e.push(at(20, climb(1.0))).vertical.error_m.is_none());
    assert_eq!(e.push(at(30, climb(1.0))).vertical.state, State::Estimated);
    let d = e.push(at(40, climb(1.0)));
    assert_eq!(d.vertical.reason, Reason::ErrorExceeded);
    assert_eq!(d.vertical.msl_m, None);
    e.push_with(at(100, fix(Some(25.0))), accuracy(0.9));
    e.push_with(at(100, baro(100_000.0)), pressure_error(2.0));
    let d = e.push_with(at(1_000, baro(99_980.0)), pressure_error(2.0));
    assert_eq!(d.vertical.reason, Reason::ErrorExceeded);
    assert!(d.vertical.msl_m.is_none());
}

#[test]
fn invalid_pressure_bounds_do_not_poison_a_valid_zero() {
    let mut e = Engine::default();
    e.push(at(100, baro(100_000.0)));
    for error in [-1.0, 11_000.0, f64::NAN] {
        let d = e.push_with(at(110, baro(100_000.0)), pressure_error(error));
        assert_eq!(d.reason, Reason::Invalid);
        assert_eq!(d.relative_height.unwrap().measured_ms, 100);
    }
    assert_eq!(e.push(at(110, baro(99_964.0))).reason, Reason::Pressure);
    assert_eq!(e.push(at(110, baro(0.0))).reason, Reason::Duplicate);
    let d = e.push(Event {
        received_ms: 120,
        ..at(109, baro(0.0))
    });
    assert_eq!(d.reason, Reason::OutOfOrder);
    assert_eq!(d.relative_height.unwrap().reference_ms, 100);
}

#[test]
fn vertical_conflict_blocks_buffered_pressure_even_after_recovery() {
    let mut e = Engine::default();
    e.push(at(0, fix(Some(10.0))));
    e.push(at(0, baro(100_000.0)));
    let hold = e.push(at(100, Sample::VerticalConflict));
    assert_eq!(hold.state, State::Confirmed);
    assert_eq!(hold.vertical.state, State::Held);
    assert!(hold.relative_height.is_none());
    assert_eq!(e.push(at(101, climb(2.0))).reason, Reason::VerticalConflict);
    assert_eq!(
        e.push(at(102, baro(100_000.0))).reason,
        Reason::VerticalConflict
    );
    e.push(at(110, Sample::Altitude { msl_m: 20.0 }));
    let delayed = e.push(Event {
        received_ms: 120,
        ..at(100, baro(99_000.0))
    });
    assert_eq!(delayed.reason, Reason::VerticalConflict);
    assert!(delayed.relative_height.is_none());
    assert_eq!(delayed.vertical.msl_m, Some(20.0));
    let d = e.push(at(600, baro(98_990.0)));
    assert_eq!(d.vertical.state, State::Relative);
    assert_eq!(d.vertical.up_m, Some(0.0));
}

#[test]
fn candidate_is_coarse_and_never_unlocks_a_conflict() {
    let mut e = Engine::default();
    e.push(at(1, fix(Some(22.0))));
    let s = Sample::Candidate { area_id: 0 };
    let d = e.push_with(at(2, s), source(Source::Radio));
    assert_eq!((d.state, d.area_id), (State::Candidate, Some(0)));
    assert_eq!(d.vertical.msl_m, Some(22.0));
    assert!(d.position.is_none() && d.local.is_none() && d.xyz().is_none());
    let relative = e.push(at(3, motion()));
    assert_eq!((relative.state, relative.area_id), (State::Relative, None));
    e.push(at(4, Sample::Conflict));
    assert_eq!(e.push(at(5, s)).state, State::Held);
    assert_eq!(e.push(at(6, motion())).state, State::Held);
    assert_eq!(e.push(at(7, fix(None))).state, State::Confirmed);
}

#[test]
fn independent_and_comparison_modes_accept_only_their_designated_anchors() {
    use Source::*;
    let sources = [
        Verified, Satellite, Radio, DeviceGnss, System, Barometer, Inertial,
    ];
    for mode in [Mode::Independent, Mode::DeviceGnss, Mode::System] {
        for src in sources {
            let allowed = match mode {
                Mode::Independent => matches!(src, Verified | Satellite | Radio),
                Mode::DeviceGnss => src == DeviceGnss,
                Mode::System => src == System,
            };
            for sample in [
                fix(Some(9.0)),
                Sample::Altitude { msl_m: 9.0 },
                Sample::Candidate { area_id: 3 },
            ] {
                let mut e = new(Policy {
                    mode,
                    ..Policy::default()
                });
                let result = e.push_with(at(1, sample), source(src));
                assert_eq!(result.reason != Reason::SourceExcluded, allowed);
                if !allowed {
                    assert!(
                        result.position.is_none()
                            && result.vertical.msl_m.is_none()
                            && result.area_id.is_none()
                    );
                }
            }
        }
    }
    let mut e = Engine::default();
    assert_eq!(
        e.push_with(at(1, motion()), source(System)).reason,
        Reason::SourceExcluded
    );
    assert_eq!(
        e.push_with(at(2, baro(99_000.0)), source(Radio)).reason,
        Reason::SourceExcluded
    );
}

#[test]
fn revoke_and_reset_clear_every_axis_and_block_queued_samples() {
    for boundary in [Sample::Revoke, Sample::Reset] {
        let mut e = Engine::default();
        e.push(at(5, fix(Some(5.0))));
        e.push(at(5, baro(98_000.0)));
        let clear = e.push(Event {
            measured_ms: u64::MAX,
            received_ms: 10,
            sample: boundary,
        });
        assert!(
            clear.position.is_none() && clear.local.is_none() && clear.relative_height.is_none()
        );
        assert!(clear.xyz().is_none() && clear.vertical.msl_m.is_none() && clear.source.is_none());
        if boundary == Sample::Revoke {
            assert_eq!(e.push(at(11, Sample::Reset)).state, State::Disabled);
            e.push(at(12, Sample::Grant));
        }
        for sample in [
            baro(99_000.0),
            climb(2.0),
            Sample::Altitude { msl_m: 9.0 },
            fix(Some(5.0)),
        ] {
            let d = e.push(Event {
                received_ms: 20,
                ..at(9, sample)
            });
            assert_eq!(d.reason, Reason::BeforeReset);
        }
        assert!(e.push(at(21, baro(99_000.0))).vertical.msl_m.is_none());
    }
}

#[test]
fn zero_sync_and_large_timestamps_use_exact_integer_time() {
    let mut e = new(Policy {
        sync_ms: 0,
        ..Policy::default()
    });
    let t = u64::MAX - 2;
    e.push(at(t, fix(Some(0.0))));
    let partial = e.push(at(t + 1, motion()));
    assert!(!partial.synchronized);
    let full = e.push(at(t + 1, climb(1.0)));
    assert_eq!(full.xyz().unwrap().reference_ms, t);
    assert!(e.push(at(u64::MAX, Sample::Tick)).xyz().is_some());
    for bad in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        assert!(Engine::with_policy(
            Config::default(),
            Policy {
                max_vertical_error_m: bad,
                ..Policy::default()
            }
        )
        .is_err());
    }
}
