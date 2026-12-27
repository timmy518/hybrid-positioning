use hybrid_positioning::{
    Config, Confirmation, Engine, Event, Metadata, Policy, Reason, Sample, Source, State,
};

fn engine() -> Engine {
    Engine::with_confirmation(
        Config::default(),
        Policy::default(),
        Confirmation {
            max_speed_mps: 5.0,
            max_interval_ms: 1000,
        },
    )
    .unwrap()
}
fn at(ms: u64, sample: Sample) -> Event {
    Event {
        measured_ms: ms,
        received_ms: ms,
        sample,
    }
}
fn fix(ms: u64, lat: f64) -> Event {
    at(
        ms,
        Sample::Fix {
            latitude_deg: lat,
            longitude_deg: 0.0,
            horizontal_error_m: 1.0,
            msl_m: Some(20.0),
        },
    )
}

#[test]
fn held_observations_cannot_prime_altitude_or_be_replayed_twice() {
    let mut e = engine();
    let first = e.push(fix(1, 0.0));
    assert_eq!(first.reason, Reason::AwaitingFix);
    assert!(first.position.is_none() && first.vertical.msl_m.is_none());
    assert_eq!(e.push(fix(1, 0.0)).reason, Reason::Duplicate);
    assert_eq!(e.push(at(2, Sample::Tick)).reason, Reason::AwaitingFix);
    assert_eq!(e.push(fix(1001, 0.0)).state, State::Confirmed);
    assert_eq!(e.push(fix(2002, 0.0)).reason, Reason::AwaitingFix);
    assert_eq!(e.push(fix(2003, 0.0)).state, State::Confirmed);
    assert_eq!(e.push(fix(2004, 0.1)).reason, Reason::Conflict);
    assert!(e
        .push(at(
            2005,
            Sample::Motion {
                east_m: 1.0,
                north_m: 0.0,
                error_m: 0.1
            }
        ))
        .position
        .is_none());
    assert_eq!(e.push(fix(2006, 0.1)).state, State::Confirmed);
}

#[test]
fn explicit_boundaries_break_the_pair_even_for_identical_observations() {
    for boundary in [Sample::Reset, Sample::Conflict, Sample::Revoke] {
        let mut e = engine();
        e.push(fix(5, 0.0));
        e.push(at(6, boundary));
        if boundary == Sample::Revoke {
            e.push(at(7, Sample::Grant));
        }
        assert_eq!(e.push(fix(10, 0.0)).reason, Reason::AwaitingFix);
        assert_eq!(e.push(fix(11, 0.0)).state, State::Confirmed);
        assert_eq!(
            e.push(at(12, Sample::Candidate { area_id: 2 })).state,
            State::Candidate
        );
        assert_eq!(e.push(fix(13, 0.0)).reason, Reason::AwaitingFix);
    }
}

#[test]
fn a_second_source_or_rejected_measurement_cannot_confirm_a_pending_fix() {
    let mut e = engine();
    let radio = Metadata {
        source: Source::Radio,
        ..Metadata::default()
    };
    e.push(fix(0, 0.0));
    assert_eq!(e.push_with(fix(1, 0.0), radio).reason, Reason::AwaitingFix);
    let d = e.push_with(fix(2, 91.0), radio);
    assert_eq!((d.state, d.reason), (State::Held, Reason::Invalid));
    let d = e.push_with(
        fix(3, 10.0),
        Metadata {
            source: Source::System,
            ..radio
        },
    );
    assert_eq!(d.reason, Reason::SourceExcluded);
    assert_eq!(e.push_with(fix(4, 0.0), radio).state, State::Confirmed);
}

#[test]
fn invalid_confirmation_policy_is_rejected_at_construction() {
    for (max_speed_mps, max_interval_ms) in [(0.0, 1), (1.0, 0), (-1.0, 1), (f64::NAN, 100)] {
        assert!(Engine::with_confirmation(
            Config::default(),
            Policy::default(),
            Confirmation {
                max_speed_mps,
                max_interval_ms
            }
        )
        .is_err());
    }
}
