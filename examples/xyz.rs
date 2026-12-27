//! Run with `cargo run --locked --example xyz`. All readings are synthetic.
use hybrid_positioning::{Engine, Event, Metadata, Sample, Source};

fn main() {
    let mut engine = Engine::default();
    let mut send = |ms, sample, meta| {
        engine.push_with(
            Event {
                measured_ms: ms,
                received_ms: ms,
                sample,
            },
            meta,
        )
    };

    let origin = send(
        1_000,
        Sample::Fix {
            latitude_deg: 37.0,
            longitude_deg: 127.0,
            horizontal_error_m: 4.0,
            msl_m: Some(50.0),
        },
        Metadata {
            vertical_error_m: Some(1.5),
            ..Default::default()
        },
    );
    assert_eq!(origin.xyz().unwrap().z_m, 0.0);
    let pressure = Metadata {
        source: Source::Barometer,
        pressure_error_pa: Some(2.0),
        ..Default::default()
    };
    send(
        1_000,
        Sample::Pressure {
            pressure_pa: 100_000.0,
        },
        pressure,
    );
    let partial = send(
        2_000,
        Sample::Motion {
            east_m: 3.0,
            north_m: 4.0,
            error_m: 0.5,
        },
        Metadata::default(),
    );
    assert!(partial.xyz().is_none());
    println!("XY updated. Waiting for a height at the same time.");

    let result = send(
        2_000,
        Sample::Pressure {
            pressure_pa: 99_964.0,
        },
        pressure,
    );
    let xyz = result.xyz().expect("co-timed XYZ from the same origin");
    let point = result.position.expect("fresh absolute position");
    println!(
        "East {:.3} m, north {:.3} m, up {:.3} m",
        xyz.x_m, xyz.y_m, xyz.z_m
    );
    println!(
        "Latitude {:.8}°, longitude {:.8}°, MSL {:.3} m",
        point.latitude_deg,
        point.longitude_deg,
        point.msl_m.expect("paired MSL")
    );
}
