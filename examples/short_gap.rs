//! Run with `cargo run --locked --example short_gap`.
use hybrid_positioning::{Engine, Event, Sample, State};

fn main() {
    // All data is synthetic. The caller has already checked permission and fix quality.
    let mut engine = Engine::default();
    let fix = engine.push(Event {
        measured_ms: 1_000,
        received_ms: 1_020,
        sample: Sample::Fix {
            latitude_deg: 0.0,
            longitude_deg: 0.0,
            horizontal_error_m: 4.0,
            msl_m: Some(10.0),
        },
    });
    assert_eq!(fix.state, State::Confirmed);

    let update = engine.push(Event {
        measured_ms: 5_000,
        received_ms: 5_010,
        sample: Sample::Motion {
            east_m: 12.0,
            north_m: 0.0,
            error_m: 3.0,
        },
    });
    if let Some(p) = update.position {
        println!(
            "{} at {} ms from fix at {} ms, horizontal error budget used {:.1} m",
            update.state.as_str(),
            p.measured_ms,
            p.fix_ms,
            p.horizontal_error_m
        );
    }
    assert_eq!(update.state, State::Estimated);

    // No observations arrive. An explicit tick lets the display expire the estimate.
    let expired = engine.push(Event {
        measured_ms: 12_000,
        received_ms: 12_000,
        sample: Sample::Tick,
    });
    println!("{} ({})", expired.state.as_str(), expired.reason.as_str());
    assert_eq!(expired.state, State::Unknown);
    assert!(expired.position.is_none());
}
