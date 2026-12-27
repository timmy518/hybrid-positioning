use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::ExitCode;

use hybrid_positioning::{Config, Decision, Engine, Event, Sample, VERSION};
use serde::Deserialize;
use serde_json::{json, Value};

const USAGE: &str = "Usage: hp-replay [OPTIONS] <FILE|->

Read one JSON event per line. Use - for standard input.
  --max-age-ms N       Limit delivery delay and visible age (default 5000)
  --max-gap-ms N       Limit projection from a fix (default 30000)
  --max-error-m N      Limit horizontal error in meters (default 50)
  --compare-gap-ms N   Compare a second gap limit, omitting sensor values
  -h, --help           Show this message
  -V, --version        Print the core and replay format versions";
const SCHEMA: u32 = 1;
const MAX_LINE_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Times {
    measured_ms: u64,
    received_ms: u64,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Fix {
        measured_ms: u64,
        received_ms: u64,
        latitude_deg: f64,
        longitude_deg: f64,
        horizontal_error_m: f64,
        msl_m: Option<f64>,
    },
    Motion {
        measured_ms: u64,
        received_ms: u64,
        east_m: f64,
        north_m: f64,
        error_m: f64,
    },
    Pressure {
        measured_ms: u64,
        received_ms: u64,
        pressure_pa: f64,
    },
    Tick(Times),
    Reset(Times),
    Revoke(Times),
    Grant(Times),
    Conflict(Times),
}

impl From<Input> for Event {
    fn from(input: Input) -> Self {
        let (measured_ms, received_ms, sample) = match input {
            Input::Fix {
                measured_ms,
                received_ms,
                latitude_deg,
                longitude_deg,
                horizontal_error_m,
                msl_m,
            } => (
                measured_ms,
                received_ms,
                Sample::Fix {
                    latitude_deg,
                    longitude_deg,
                    horizontal_error_m,
                    msl_m,
                },
            ),
            Input::Motion {
                measured_ms,
                received_ms,
                east_m,
                north_m,
                error_m,
            } => (
                measured_ms,
                received_ms,
                Sample::Motion {
                    east_m,
                    north_m,
                    error_m,
                },
            ),
            Input::Pressure {
                measured_ms,
                received_ms,
                pressure_pa,
            } => (measured_ms, received_ms, Sample::Pressure { pressure_pa }),
            Input::Tick(t) => (t.measured_ms, t.received_ms, Sample::Tick),
            Input::Reset(t) => (t.measured_ms, t.received_ms, Sample::Reset),
            Input::Revoke(t) => (t.measured_ms, t.received_ms, Sample::Revoke),
            Input::Grant(t) => (t.measured_ms, t.received_ms, Sample::Grant),
            Input::Conflict(t) => (t.measured_ms, t.received_ms, Sample::Conflict),
        };
        Event {
            measured_ms,
            received_ms,
            sample,
        }
    }
}

fn output(line: u64, event: &Event, decision: Decision) -> Value {
    json!({
        "schema": SCHEMA,
        "core_version": VERSION,
        "line": line,
        "measured_ms": event.measured_ms,
        "received_ms": event.received_ms,
        "state": decision.state.as_str(),
        "reason": decision.reason.as_str(),
        "position": decision.position.map(|p| json!({
            "latitude_deg": p.latitude_deg,
            "longitude_deg": p.longitude_deg,
            "horizontal_error_m": p.horizontal_error_m,
            "msl_m": p.msl_m,
            "measured_ms": p.measured_ms,
            "fix_ms": p.fix_ms,
        })),
        "relative": decision.relative.map(|r| json!({
            "east_m": r.east_m,
            "north_m": r.north_m,
            "error_m": r.error_m,
            "measured_ms": r.measured_ms,
        })),
        "relative_height": decision.relative_height.map(|h| json!({
            "change_m": h.change_m,
            "reference_ms": h.reference_ms,
            "measured_ms": h.measured_ms,
        })),
    })
}

fn comparison(line: u64, event: &Event, a: Decision, b: Decision, gap_a: u64, gap_b: u64) -> Value {
    let summary = |d: Decision, gap: u64| {
        json!({
            "max_gap_ms": gap,
            "state": d.state.as_str(),
            "reason": d.reason.as_str(),
        })
    };
    json!({
        "schema": SCHEMA,
        "core_version": VERSION,
        "line": line,
        "measured_ms": event.measured_ms,
        "received_ms": event.received_ms,
        "baseline": summary(a, gap_a),
        "candidate": summary(b, gap_b),
        "changed": (a.state, a.reason) != (b.state, b.reason),
    })
}

fn replay(
    config: Config,
    compare_gap: Option<u64>,
    mut input: impl BufRead,
    mut out: impl Write,
) -> Result<(), String> {
    let mut engine = Engine::new(config).map_err(|e| e.to_string())?;
    let mut candidate = compare_gap
        .map(|max_gap_ms| {
            Engine::new(Config {
                max_gap_ms,
                ..config
            })
            .map(|engine| (max_gap_ms, engine))
        })
        .transpose()
        .map_err(|e| e.to_string())?;
    let mut line = Vec::new();
    for number in 1_u64.. {
        line.clear();
        // Bound the read itself, allowing two extra bytes for CRLF.
        let size = input
            .by_ref()
            .take((MAX_LINE_BYTES + 2) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|e| format!("line {number}: {e}"))?;
        if size == 0 {
            break;
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(format!("line {number}: exceeds {MAX_LINE_BYTES} bytes"));
        }
        // Serde's full message can include raw field names or sample values.
        let record: Input = serde_json::from_slice(&line).map_err(|e| {
            if e.is_data() {
                format!("line {number}: invalid event type or fields")
            } else {
                format!("line {number}: malformed JSON at column {}", e.column())
            }
        })?;
        let event = Event::from(record);
        let decision = engine.push(event);
        let row = match &mut candidate {
            Some((gap, other)) => comparison(
                number,
                &event,
                decision,
                other.push(event),
                config.max_gap_ms,
                *gap,
            ),
            None => output(number, &event, decision),
        };
        writeln!(out, "{row}")
            .and_then(|_| out.flush())
            .map_err(|e| format!("line {number}: output: {e}"))?;
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let defaults = Config::default();
    let (mut age, mut gap, mut error, mut compare) = (None, None, None, None);
    let path = loop {
        let arg = args.next().ok_or(USAGE)?;
        let option = arg.to_string_lossy();
        if !option.starts_with('-') || option == "-" {
            break arg;
        }
        let mut value = || args.next().and_then(|s| s.into_string().ok()).ok_or(USAGE);
        let ms = |s: String| {
            s.parse::<u64>()
                .map_err(|_| format!("{option} requires an unsigned integer"))
        };
        match option.as_ref() {
            "-h" | "--help" => {
                return writeln!(io::stdout().lock(), "{USAGE}").map_err(|e| e.to_string())
            }
            "-V" | "--version" => {
                return writeln!(
                    io::stdout().lock(),
                    "hp-replay {} (core {VERSION}, schema {SCHEMA})",
                    env!("CARGO_PKG_VERSION")
                )
                .map_err(|e| e.to_string())
            }
            "--max-age-ms" if age.is_none() => age = Some(ms(value()?)?),
            "--max-gap-ms" if gap.is_none() => gap = Some(ms(value()?)?),
            "--compare-gap-ms" if compare.is_none() => compare = Some(ms(value()?)?),
            "--max-error-m" if error.is_none() => {
                error = Some(
                    value()?
                        .parse::<f64>()
                        .map_err(|_| "--max-error-m requires a number")?,
                );
            }
            _ => return Err(USAGE.into()),
        }
    };
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let config = Config {
        max_age_ms: age.unwrap_or(defaults.max_age_ms),
        max_gap_ms: gap.unwrap_or(defaults.max_gap_ms),
        max_error_m: error.unwrap_or(defaults.max_error_m),
    };
    let out = io::stdout().lock();
    if path == "-" {
        replay(config, compare, io::stdin().lock(), out)
    } else {
        let file = File::open(&path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
        replay(config, compare, BufReader::new(file), out)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr().lock(), "hp-replay: {e}");
            ExitCode::FAILURE
        }
    }
}
