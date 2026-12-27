use std::io::Write;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

const TUNNEL: &str = "../../examples/replay/tunnel.jsonl";
const TICK: &str = r#"{"type":"tick","measured_ms":1,"received_ms":1}"#;

fn run(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hp-replay"))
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
    child.wait_with_output().unwrap()
}

fn rows(result: &Output) -> Vec<Value> {
    assert!(result.status.success(), "{result:?}");
    assert!(result.stderr.is_empty());
    std::str::from_utf8(&result.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn tunnel_matches_stdin_and_responds_to_gap_policy() {
    let file = run(&[TUNNEL], "");
    let stdin = run(
        &["-"],
        include_str!("../../../examples/replay/tunnel.jsonl"),
    );
    let default = rows(&file);
    assert!(stdin.status.success());
    assert_eq!(file.stdout, stdin.stdout);
    assert_eq!(default.len(), 5);
    for (index, row) in default.iter().enumerate() {
        assert_eq!(row["line"], index + 1);
    }
    assert_eq!(default[1]["measured_ms"], 2000);
    assert_eq!(default[1]["received_ms"], 2020);
    assert!(default[1].get("east_m").is_none());
    assert_eq!(default[0]["state"], "confirmed");
    assert_eq!(default[0]["position"]["msl_m"], 10.0);
    assert_eq!(default[2]["state"], "estimated");
    assert_eq!(default[2]["reason"], "motion");
    assert_eq!(default[2]["position"]["measured_ms"], 5000);
    assert_eq!(default[2]["position"]["fix_ms"], 1000);
    assert_eq!(default[3]["position"], Value::Null);
    assert_eq!(default[4]["state"], "confirmed");
    assert_eq!(default[4]["position"]["msl_m"], Value::Null);

    let short = rows(&run(&["--max-gap-ms", "2000", TUNNEL], ""));
    assert_eq!(short[1]["position"], default[1]["position"]);
    assert_eq!(short[1]["policy"]["max_gap_ms"], 2000);
    assert_eq!(short[2]["reason"], "gap_exceeded");
    assert_eq!(short[2]["position"], Value::Null);
    assert_eq!(short[4]["position"], default[4]["position"]);
}

#[test]
fn privacy_controls_clear_observations() {
    let data = rows(&run(&["../../examples/replay/privacy.jsonl"], ""));
    assert_eq!(data.len(), 9);
    assert_eq!(data[0]["relative_height"]["change_m"], 0.0);
    assert_eq!(data[2]["relative_height"]["reference_ms"], 1000);
    assert_eq!(data[2]["relative_height"]["measured_ms"], 2000);
    assert_eq!(data[2]["relative"]["measured_ms"], 3000);
    assert!(data[0].get("pressure_pa").is_none());
    assert_eq!(data[2]["relative"]["north_m"], 1.0);
    for row in &data[3..=5] {
        assert_eq!(row["position"], Value::Null);
        assert_eq!(row["relative"], Value::Null);
        assert_eq!(row["relative_height"], Value::Null);
    }
    assert_eq!(data[4]["state"], "disabled");
    assert_eq!(data[5]["reason"], "granted");
    assert_eq!(data[6]["state"], "confirmed");
    assert_eq!(data[7]["state"], "held");
    assert_eq!(data[8]["reason"], "reset");
}

#[test]
fn invalid_observation_still_yields_a_decision() {
    let input = concat!(
        r#"{"type":"fix","measured_ms":1,"received_ms":1,"latitude_deg":0,"longitude_deg":0,"horizontal_error_m":4}"#,
        "\n",
        r#"{"type":"fix","measured_ms":2,"received_ms":3,"latitude_deg":91,"longitude_deg":0,"horizontal_error_m":4}"#,
    );
    let data = rows(&run(&["-"], input));
    assert_eq!(data.len(), 2);
    assert_eq!(data[1]["reason"], "invalid");
    assert_eq!(data[1]["measured_ms"], 2);
    assert_eq!(data[1]["received_ms"], 3);
    assert_eq!(data[1]["position"]["measured_ms"], 1);
    assert_eq!(data[1]["position"]["latitude_deg"], 0.0);
}

#[test]
fn bad_records_stop_at_the_first_error() {
    for bad in [
        "{",
        "",
        "[]",
        r#"{"type":"pressure","measured_ms":2,"received_ms":2,"pressure_pa":"private"}"#,
        r#"{"type":"tick","measured_ms":2,"received_ms":"2"}"#,
        r#"{"type":"tock","measured_ms":2,"received_ms":2}"#,
        r#"{"type":"tick","measured_ms":2,"received_ms":2,"pressure_pa":1}"#,
        r#"{"type":"pressure","measured_ms":2,"received_ms":2,"pressure_pa":1,"hPa":1}"#,
        r#"{"type":"motion","measured_ms":2,"received_ms":2}"#,
        r#"{"type":"tick","measured_ms":-1,"received_ms":2}"#,
        r#"{"type":"tick","measured_ms":2,"received_ms":2,"received_ms":3}"#,
    ] {
        let result = run(&["-"], &format!("{TICK}\n{bad}\n{TICK}\n"));
        assert!(!result.status.success(), "{bad}");
        assert!(!String::from_utf8_lossy(&result.stderr).contains("private"));
        assert!(
            String::from_utf8_lossy(&result.stderr).starts_with("hp-replay: line 2:"),
            "{result:?}"
        );
        assert_eq!(result.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    }
}

#[test]
fn line_limit_excludes_crlf_and_applies_even_without_newline() {
    let line = format!("{TICK}{}", " ".repeat(65536 - TICK.len()));
    assert_eq!(rows(&run(&["-"], &format!("{line}\r\n{TICK}"))).len(), 2);
    let result = run(&["-"], &format!("{line} "));
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("line 1: exceeds"));
    assert!(result.stdout.is_empty());
}

#[test]
fn invalid_arguments_fail_before_replay() {
    for args in [
        &[][..],
        &["--compare-gap-ms", "-2", "-"],
        &["--max-age-ms", "1.5", "-"],
        &["--max-gap-ms", "1", "--max-gap-ms", "2", "-"],
        &["--max-error-m", "NaN", "-"],
        &["--max-error-m", "inf", "-"],
        &["--max-error-m", "0", "-"],
        &["--max-gap-ms", "-1", "-"],
        &["--max-gp-ms", "1", "-"],
        &["-", "-"],
    ] {
        let result = run(args, "");
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn comparison_matches_separate_replays_without_exposing_readings() {
    let a = rows(&run(&[TUNNEL], ""));
    let b = rows(&run(&["--max-gap-ms", "2000", TUNNEL], ""));
    let diff = rows(&run(&["--compare-gap-ms", "2000", TUNNEL], ""));
    assert_eq!(diff.len(), a.len());
    for (i, row) in diff.iter().enumerate() {
        assert_eq!(row["schema"], 2);
        assert_eq!(row["core_version"], hybrid_positioning::VERSION);
        assert_eq!(row["line"], i + 1);
        assert_eq!(row["changed"], i == 2 || i == 3);
        for key in ["state", "reason"] {
            assert_eq!(row["baseline"][key], a[i][key]);
            assert_eq!(row["candidate"][key], b[i][key]);
        }
        assert_eq!(row["baseline"]["max_gap_ms"], 30_000);
        assert_eq!(row["candidate"]["max_gap_ms"], 2000);
        for key in [
            "position",
            "relative",
            "relative_height",
            "latitude_deg",
            "pressure_pa",
        ] {
            for object in [row, &row["candidate"], &row["baseline"]] {
                assert!(object.get(key).is_none());
            }
        }
    }
}

#[test]
fn cached_observations_cannot_cross_an_arrival_boundary() {
    let data = rows(&run(&["../../examples/replay/arrival.jsonl"], ""));
    assert_eq!(data.len(), 8);
    assert_eq!(data[2]["reason"], "reset");
    assert_eq!(data[3]["reason"], "before_reset");
    for row in &data[2..7] {
        assert_eq!(row["position"], Value::Null);
    }
    assert!(data[3]["relative_height"].is_null());
    assert_eq!(data[5]["relative_height"]["change_m"], 0.0);
    assert_eq!(data[6]["state"], "relative");
    assert_eq!(data[7]["state"], "confirmed");
    assert_eq!(data[7]["position"]["longitude_deg"], 20.0);
}

#[test]
fn a_recent_but_older_fix_cannot_move_the_entrance_back_to_the_road() {
    let data = rows(&run(
        &[
            "--max-age-ms",
            "15000",
            "--max-error-m",
            "4.5",
            "../../examples/replay/parking.jsonl",
        ],
        "",
    ));
    assert_eq!(data[1]["reason"], "out_of_order");
    assert_eq!(data[1]["position"], data[0]["position"]);
    assert_eq!(data[1]["measured_ms"], 2000);
    assert_eq!(data[1]["position"]["measured_ms"], 9000);
    assert_eq!(data[2]["reason"], "error_exceeded");
    assert_eq!(data[2]["state"], "relative");
}

#[test]
fn xyz_partial_and_complete_outputs_retain_their_own_timestamps() {
    let input = include_str!("../../../examples/replay/xyz.jsonl");
    let data = rows(&run(&["-"], &format!("\u{feff}{input}")));
    assert_eq!(data.len(), 4);
    assert_eq!(data[0]["xyz"]["z_m"], 0.0);
    assert_eq!(data[2]["local"]["east_m"], 3.0);
    assert_eq!(data[2]["vertical"]["measured_ms"], 1000);
    assert!(data[2]["xyz"].is_null() && data[2]["position"]["msl_m"].is_null());
    assert_eq!(data[3]["xyz"]["y_m"], 4.0);
    assert_eq!(data[3]["xyz"]["reference_ms"], 1000);
    assert_eq!(data[3]["vertical"]["source"], "barometer");
    assert_eq!(data[3]["source"], "inertial");
    assert_eq!(data[3]["policy"]["sync_ms"], 250);
    assert!(data[3].get("pressure_pa").is_none());
    let wider = rows(&run(&["--sync-ms", "1000", "-"], input));
    assert!(wider[2]["synchronized"].as_bool().unwrap());
    let strict = rows(&run(&["--vertical-error-m", "1", "-"], input));
    assert_eq!(strict[0]["vertical"]["reason"], "error_exceeded");
    assert!(strict[3]["position"]["msl_m"].is_null());
}

#[test]
fn schema_versions_and_source_filters_are_explicit() {
    let line = r#"{"schema":2,"type":"altitude","measured_ms":0,"received_ms":0,"msl_m":0,"source":"system"}"#;
    let excluded = rows(&run(&["-"], line));
    assert_eq!(excluded[0]["reason"], "source_excluded");
    assert_eq!(excluded[0]["input_source"], "system");
    let system = rows(&run(&["--mode", "system", "-"], line));
    assert_eq!(system[0]["vertical"]["msl_m"], 0.0);
    assert_eq!(system[0]["state"], "unknown");
    for value in [
        line.replace("system", "private_secret_label"),
        line.replace("schema\":2", "schema\":3"),
        line.replace("schema\":2", "schema\":1"),
        line.replace("msl_m\":0", "msl_m\":0,\"msl_m\":1"),
        line.replace("schema\":2", "schema\":2,\"schema\":1"),
        line.replace(
            "source\":\"system\"",
            "source\":\"system\",\"source\":\"verified\"",
        ),
        format!("{TICK}\n\u{feff}{TICK}"),
    ] {
        let out = run(&["-"], &value);
        assert!(!out.status.success(), "{}", value);
        assert!(!String::from_utf8_lossy(&out.stderr).contains("private_secret_label"));
    }
    let legacy = rows(&run(&["-"], &TICK.replace('{', "{\"schema\":1,")));
    assert_eq!(legacy[0]["schema"], 2);
}

#[test]
fn invalid_policy_options_and_missing_travel_bearings_fail_closed() {
    for args in [
        &["--confirm-speed-mps", "0", "-"][..],
        &["--confirm-speed-mps", "inf", "-"],
        &[
            "--confirm-speed-mps",
            "1",
            "--confirm-interval-ms",
            "0",
            "-",
        ],
        &["--confirm-interval-ms", "5000", "-"],
        &["--mode", "automatic", "-"],
        &["--vertical-error-m", "-1", "-"],
        &["--vertical-gap-ms", "-1", "-"],
        &["--sync-ms", "1", "--sync-ms", "1", "-"],
    ] {
        assert!(!run(args, "").status.success(), "{args:?}");
    }
    let s = r#"{"type":"steps","measured_ms":0,"received_ms":0,"count":1,"step_m":0.8,"step_error_m":0.1,"heading_error_deg":20}"#;
    assert!(!run(&["-"], s).status.success());
}

#[test]
fn optional_confirmation_rejects_a_jump_and_restarts_after_permission_loss() {
    let data = rows(&run(
        &[
            "--confirm-speed-mps",
            "4",
            "../../examples/replay/controls.jsonl",
        ],
        "",
    ));
    let reasons: Vec<_> = data
        .iter()
        .map(|row| row["reason"].as_str().unwrap())
        .collect();
    assert_eq!(
        reasons,
        [
            "awaiting_fix",
            "fix",
            "conflict",
            "conflict",
            "fix",
            "revoked",
            "granted",
            "before_reset",
            "awaiting_fix",
            "fix"
        ]
    );
    for (i, row) in data.iter().enumerate() {
        assert_eq!(row["position"].is_object(), matches!(i, 1 | 4 | 9));
    }
    assert_eq!(data[0]["policy"]["confirmation"]["max_speed_mps"], 4.0);
    assert_eq!(data[0]["policy"]["confirmation"]["max_interval_ms"], 5000);
}

#[test]
fn a_walking_example_includes_a_pressure_only_interval_and_loss_of_direction() {
    let data = rows(&run(&["../../examples/replay/indoor.jsonl"], ""));
    assert_eq!(data[2]["xyz"]["x_m"], 3.0);
    assert_eq!(data[7]["state"], "unknown");
    assert_eq!(data[7]["vertical"]["state"], "relative");
    assert!(data[7]["vertical"]["msl_m"].is_null());
    let end = data.last().unwrap();
    assert_eq!(end["reason"], "error_exceeded");
    assert_eq!(end["state"], "relative");
}
