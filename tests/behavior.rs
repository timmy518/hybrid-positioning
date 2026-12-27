use hybrid_positioning::{Config, Decision, Engine, Event, Reason, Sample, State};

fn at(t: u64, sample: Sample) -> Event {
    delayed(t, t, sample)
}
fn delayed(measured_ms: u64, received_ms: u64, sample: Sample) -> Event {
    Event {
        measured_ms,
        received_ms,
        sample,
    }
}

fn fix(lon: f64) -> Sample {
    Sample::Fix {
        latitude_deg: 0.0,
        longitude_deg: lon,
        horizontal_error_m: 4.0,
        msl_m: Some(12.5),
    }
}
fn step(east_m: f64, error_m: f64) -> Sample {
    Sample::Motion {
        east_m,
        north_m: 0.0,
        error_m,
    }
}

fn no_data(d: Decision) {
    assert_eq!(
        (d.position, d.relative, d.relative_height),
        (None, None, None)
    );
}

#[test]
fn measurement_order_prevents_returning_to_departure() {
    let mut e = Engine::new(Config {
        max_age_ms: 15_000,
        ..Config::default()
    })
    .unwrap();
    let entrance = e.push(at(9_000, fix(1.0)));
    let late = e.push(delayed(2_000, 12_000, fix(0.0)));
    assert_eq!(late.reason, Reason::OutOfOrder);
    assert_eq!(late.position, entrance.position);
    assert_eq!(
        e.push(delayed(9_000, 12_001, step(5.0, 1.0))).reason,
        Reason::Duplicate
    );
    assert_eq!(e.push(at(11_000, fix(2.0))).reason, Reason::OutOfOrder);
    assert_eq!(
        e.push(delayed(13_000, 12_002, fix(2.0))).reason,
        Reason::Future
    );
    assert_eq!(e.push(at(12_003, Sample::Tick)).position, entrance.position);
}

#[test]
fn reset_drops_all_axes_and_rejects_buffered_measurements() {
    let mut e = Engine::default();
    e.push(at(0, fix(-10.0)));
    e.push(at(
        1,
        Sample::Pressure {
            pressure_pa: 100000.0,
        },
    ));
    let reset = e.push(delayed(30, 20, Sample::Reset));
    assert_eq!((reset.state, reset.reason), (State::Unknown, Reason::Reset));
    no_data(reset);
    for sample in [
        fix(-10.0),
        Sample::Pressure {
            pressure_pa: 90000.0,
        },
        step(1.0, 1.0),
    ] {
        let d = e.push(delayed(20, 22, sample));
        assert_eq!(d.reason, Reason::BeforeReset);
        no_data(d);
    }
    assert_eq!(
        e.push(at(
            23,
            Sample::Pressure {
                pressure_pa: 90000.0
            }
        ))
        .relative_height
        .map(|h| h.change_m),
        Some(0.0)
    );
    assert_eq!(e.push(at(24, step(2.0, 0.5))).state, State::Relative);
    assert_eq!(
        e.push(at(25, fix(100.0))).position.unwrap().longitude_deg,
        100.0
    );
}

#[test]
fn permission_withdrawal_dominates_even_malformed_timestamps() {
    let mut e = Engine::default();
    e.push(at(70, fix(1.0)));
    e.push(at(
        80,
        Sample::Pressure {
            pressure_pa: 101000.0,
        },
    ));
    let d = e.push(delayed(u64::MAX, 0, Sample::Revoke));
    assert_eq!((d.state, d.reason), (State::Disabled, Reason::Revoked));
    no_data(d);
    for sample in [
        Sample::Reset,
        Sample::Conflict,
        fix(0.0),
        step(2.0, 0.1),
        Sample::Pressure {
            pressure_pa: 98000.0,
        },
    ] {
        let d = e.push(at(90, sample));
        assert_eq!(d.state, State::Disabled);
        no_data(d);
    }
    assert_eq!(
        e.push(delayed(70, 100, Sample::Grant)).state,
        State::Disabled
    );
    let restored = e.push(delayed(110, 120, Sample::Grant));
    assert_eq!(restored.state, State::Unknown);
    no_data(restored);
    no_data(e.push(delayed(115, 130, fix(12.0))));
    assert_eq!(e.push(at(131, step(2.0, 0.1))).state, State::Relative);
}

#[test]
fn projections_are_bounded_by_the_fix_not_the_last_step() {
    let limits = Config {
        max_gap_ms: 5_000,
        max_error_m: 6.0,
        ..Config::default()
    };
    let mut e = Engine::new(limits).unwrap();
    e.push(at(0, fix(179.99999)));
    let p = e.push(at(2_500, step(4.0, 1.0))).position.unwrap();
    assert!(p.longitude_deg < -179.99);
    assert_eq!(p.msl_m, None);
    let edge = e.push(at(5_000, step(4.0, 1.0)));
    assert_eq!(edge.state, State::Estimated);
    assert_eq!(edge.position.unwrap().horizontal_error_m, 6.0);
    let expired = e.push(at(5_001, Sample::Tick));
    assert_eq!(
        (expired.state, expired.reason),
        (State::Unknown, Reason::GapExceeded)
    );
    let local = e.push(at(5_002, step(0.5, 0.1)));
    assert_eq!(
        (local.state, local.reason),
        (State::Relative, Reason::GapExceeded)
    );
    assert!(local.position.is_none());
    assert_eq!(local.relative.unwrap().east_m, 0.5);
    assert_eq!(e.push(at(5_003, fix(1.0))).state, State::Confirmed);
}

#[test]
fn accuracy_budget_is_conservative_and_requires_a_new_fix() {
    let mut e = Engine::default();
    e.push(at(0, fix(0.0)));
    e.push(at(1, step(2.0, 46.0)));
    let d = e.push(at(2, step(1.0, 0.1)));
    assert_eq!(
        (d.reason, d.state),
        (Reason::ErrorExceeded, State::Relative)
    );
    assert_eq!(d.relative.unwrap().east_m, 1.0);
    assert_eq!(e.push(at(3, step(-0.5, 0.3))).relative.unwrap().east_m, 0.5);
    let update = e.push(at(4, fix(10.0)));
    assert_eq!(update.relative, None);
    assert_eq!(update.position.unwrap().horizontal_error_m, 4.0);
}

#[test]
fn pressure_is_independent_and_does_not_refresh_a_coordinate() {
    let mut e = Engine::new(Config {
        max_gap_ms: 0,
        ..Config::default()
    })
    .unwrap();
    e.push(at(0, fix(0.0)));
    e.push(at(
        0,
        Sample::Pressure {
            pressure_pa: 101325.0,
        },
    ));
    let d = e.push(at(
        5_000,
        Sample::Pressure {
            pressure_pa: 101300.0,
        },
    ));
    assert!(d.relative_height.unwrap().change_m > 1.9);
    assert_eq!(d.position.unwrap().measured_ms, 0);
    let d = e.push(at(
        5_001,
        Sample::Pressure {
            pressure_pa: 101200.0,
        },
    ));
    assert_eq!(d.state, State::Unknown);
    assert!(d.relative_height.unwrap().change_m > 10.0);
    let old = e.push(delayed(
        5_000,
        5_010,
        Sample::Pressure {
            pressure_pa: 90000.0,
        },
    ));
    assert_eq!(old.reason, Reason::OutOfOrder);
    assert_eq!(d.relative_height, old.relative_height);
    no_data(e.push(at(10_002, Sample::Tick)));
    assert_eq!(
        e.push(at(
            36_000,
            Sample::Pressure {
                pressure_pa: 90000.0
            }
        ))
        .relative_height
        .map(|h| h.change_m),
        Some(0.0)
    );
}

#[test]
fn conflicts_withhold_horizontal_data_until_fresh_evidence() {
    let mut e = Engine::default();
    e.push(at(1, fix(1.0)));
    e.push(at(
        2,
        Sample::Pressure {
            pressure_pa: 100000.0,
        },
    ));
    let held = e.push(at(4, Sample::Conflict));
    assert_eq!(held.state, State::Held);
    assert!(held.position.is_none());
    assert_eq!(held.relative_height.map(|h| h.change_m), Some(0.0));
    assert_eq!(e.push(delayed(3, 6, fix(2.0))).state, State::Held);
    assert_eq!(e.push(at(7, step(4.0, 0.5))).state, State::Held);
    assert_eq!(e.push(at(8, fix(2.0))).state, State::Confirmed);
}

#[test]
fn invalid_observations_do_not_poison_or_move_watermarks() {
    let mut e = Engine::default();
    for bad in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
        assert!(Engine::new(Config {
            max_error_m: bad,
            ..Config::default()
        })
        .is_err());
        for sample in [
            fix(bad),
            step(bad, 0.0),
            step(1.0, bad),
            Sample::Pressure { pressure_pa: bad },
        ] {
            let d = e.push(at(5, sample));
            assert_eq!(d.reason, Reason::Invalid);
            no_data(d);
        }
    }
    for bad in [
        fix(181.0),
        step(10_001.0, 0.0),
        step(1.0, -1.0),
        Sample::Pressure {
            pressure_pa: 1013.25,
        },
    ] {
        assert_eq!(e.push(at(5, bad)).reason, Reason::Invalid);
    }
    assert_eq!(e.push(at(5, fix(0.0))).reason, Reason::Fix);
    assert_eq!(
        e.push(at(
            5,
            Sample::Pressure {
                pressure_pa: 101325.0
            }
        ))
        .reason,
        Reason::Pressure
    );
}

#[test]
fn clocks_near_u64_limits_do_not_wrap() {
    let mut e = Engine::default();
    assert_eq!(
        e.push(delayed(0, u64::MAX - 2, fix(1.0))).reason,
        Reason::Stale
    );
    assert_eq!(e.push(at(u64::MAX - 1, fix(1.0))).state, State::Confirmed);
    assert_eq!(e.push(at(u64::MAX, step(5.0, 1.0))).state, State::Estimated);
    assert_eq!(e.push(at(0, Sample::Tick)).reason, Reason::OutOfOrder);
    no_data(e.push(at(0, Sample::Revoke)));
}

#[test]
fn tick_frequency_cannot_change_the_next_sensor_decision() {
    let mut a = Engine::default();
    let mut b = Engine::default();
    for event in [at(1, fix(20.0)), at(2, step(1.0, 1.0))] {
        a.push(event);
        b.push(event);
    }
    assert_eq!(a.push(at(10_000, Sample::Tick)).state, State::Unknown);
    // This supplied increment explicitly covers the complete interval.
    let update = at(10_001, step(2.0, 2.0));
    assert_eq!(a.push(update), b.push(update));
}

#[test]
fn state_and_data_agree_for_every_five_event_trace() {
    let samples = [
        fix(1.0),
        step(1.0, 0.4),
        Sample::Pressure {
            pressure_pa: 101000.0,
        },
        Sample::Conflict,
        Sample::Revoke,
        Sample::Grant,
        Sample::Tick,
        Sample::Reset,
    ];
    for mut path in 0..samples.len().pow(5) {
        let mut engine = Engine::default();
        let mut allowed = true;
        let mut seen_fix = false;
        for t in 1..=5 {
            let sample = samples[path % samples.len()];
            path /= samples.len();
            match sample {
                Sample::Revoke => {
                    allowed = false;
                    seen_fix = false;
                }
                Sample::Grant => allowed = true,
                Sample::Fix { .. } if allowed => seen_fix = true,
                Sample::Reset | Sample::Conflict => seen_fix = false,
                _ => {}
            }
            let d = engine.push(at(t, sample));
            assert_eq!(d.state == State::Disabled, !allowed);
            assert_eq!(d.position.is_some(), seen_fix);
            assert_eq!(
                d.position.is_some(),
                matches!(d.state, State::Confirmed | State::Estimated)
            );
            assert_eq!(d.relative.is_some(), d.state == State::Relative);
            if !allowed {
                no_data(d);
            }
        }
    }
}
