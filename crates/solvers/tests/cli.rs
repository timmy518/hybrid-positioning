use std::io::Write;
use std::process::{Command, Stdio};

const SATELLITE: &str = include_str!("../fixtures/satellite.txt");
const RANGE: &str = include_str!("../fixtures/range.txt");

fn run(args: &[&str], input: &str, success: bool) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hp-solve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.success(), success, "{stdout} {stderr}");
    if success {
        assert_eq!(stdout.lines().count(), 1);
        assert!(stdout.starts_with(r#"{"schema":2,"type":"fix","#));
        assert!(stdout.trim_end().ends_with('}'));
        assert!(stderr.contains("pdop="));
    } else {
        assert!(stdout.is_empty());
        assert!(stderr.contains("hp-solve:"));
    }
    (stdout, stderr)
}

fn check_number(row: &str, key: &str, expected: f64) {
    let (_, rest) = row.split_once(&format!(r#""{key}":"#)).unwrap();
    let value: f64 = rest.split([',', '}']).next().unwrap().parse().unwrap();
    assert!(
        (value - expected).abs() < 1e-6,
        "{key}={value}, expected {expected}"
    );
}

#[test]
fn satellite_preserves_large_integer_times_and_handles_bom() {
    let (row, diagnostics) = run(
        &[
            "satellite",
            "9007199254740993",
            "18446744073709551615",
            "20",
        ],
        &format!("\u{feff}{SATELLITE}"),
        true,
    );
    assert!(row.contains(r#""source":"satellite""#));
    assert!(row.contains(r#""measured_ms":9007199254740993,"received_ms":18446744073709551615,"#));
    check_number(&row, "latitude_deg", 0.0);
    check_number(&row, "longitude_deg", 0.0);
    check_number(&row, "msl_m", 50.0);
    check_number(&row, "horizontal_error_m", 2.0 / 0.96);
    check_number(&row, "vertical_error_m", 5.0_f64.sqrt() / 0.72);
    assert!(diagnostics.contains("clock_bias_m="));
    assert!(diagnostics.contains("degrees_of_freedom=1"));
}

#[test]
fn no_geoid_omits_height_and_minimal_set_warns() {
    let minimal = SATELLITE.lines().take(4).collect::<Vec<_>>().join("\r\n");
    let (row, diagnostics) = run(&["satellite", "0", "0", "-"], &minimal, true);
    assert!(!row.contains("msl_m"));
    assert!(!row.contains("vertical_error_m"));
    assert!(diagnostics.contains("no redundant observation"));
}

#[test]
fn local_ranges_use_surveyed_origin_signed_geoid_and_radio_source() {
    let (row, _) = run(
        &["range", "600", "604", "-20", "37", "127", "70"],
        RANGE,
        true,
    );
    assert!(row.contains(r#""source":"radio""#));
    check_number(&row, "latitude_deg", 37.000036043);
    check_number(&row, "longitude_deg", 127.000033703);
    check_number(&row, "msl_m", 92.00000196);
    check_number(&row, "horizontal_error_m", 0.1);
    check_number(&row, "vertical_error_m", 0.1 / 2.0_f64.sqrt());
}

#[test]
fn invalid_arguments_or_measurements_never_emit_a_fix() {
    run(&["range", "20", "25", "0"], "", false);
    run(&["satellite", "25", "20", "0"], "", false);
    run(&["satellite", "1", "2", "NaN"], SATELLITE, false);
    run(&["range", "0", "0", "0", "91", "0", "0"], "", false);
    let args = ["satellite", "0", "1", "-"];
    for input in ["", "\n", "1 2 3 4 5", "1 2 3 4 5 6 7", "id 2 3 4 5 6"] {
        run(&args, input, false);
    }
    run(&args, &"1".repeat(1025), false);
    run(&args, &"1 1 1 1 1 1\n".repeat(129), false);
    run(&args, &SATELLITE.replace("20075000", "NaN"), false);
    run(&args, &SATELLITE.replace("2 13378207", "1 13378207"), false);
}
