//! A repeatable CPU smoke test with a synthetic 100 Hz input timeline.
//! The per-event measurement includes the clock calls. This is not a power test.
use hybrid_positioning::{Engine, Event, Sample, State};
use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

fn main() {
    const WARMUP: u64 = 10_000;
    const EVENTS: u64 = 100_000;
    let mut elapsed = Vec::with_capacity(EVENTS as usize);
    let mut engine = Engine::default();
    for i in 0..WARMUP + EVENTS {
        let t = i * 10;
        let sample = if i % 1000 == 0 {
            Sample::Fix {
                latitude_deg: 37.0,
                longitude_deg: 127.0,
                horizontal_error_m: 2.0,
                msl_m: Some(50.0),
            }
        } else {
            Sample::Motion {
                east_m: 0.01,
                north_m: 0.005,
                error_m: 0.002,
            }
        };
        let event = black_box(Event {
            measured_ms: t,
            received_ms: t,
            sample,
        });
        let start = Instant::now();
        let result = black_box(engine.push(event));
        let time_ns = start.elapsed().as_nanos();
        assert!(matches!(result.state, State::Confirmed | State::Estimated));
        if i >= WARMUP {
            elapsed.push(time_ns);
        }
    }
    elapsed.sort_unstable();
    let percentile = |p: usize| elapsed[p * elapsed.len() / 100 - 1];
    println!(
        "arch={} os={} state_bytes={} events={} p50_ns={} p95_ns={} p99_ns={}",
        std::env::consts::ARCH,
        std::env::consts::OS,
        size_of::<Engine>(),
        EVENTS,
        percentile(50),
        percentile(95),
        percentile(99)
    );
}
