use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::ExitCode;

use hp_replay::{Stream, MAX_LINE_BYTES, SCHEMA};
use hybrid_positioning::{Config, Confirmation, Mode, Policy, VERSION};

const USAGE: &str = "Usage: hp-replay [OPTIONS] <FILE|->

Read one JSON event per line. Use - for standard input.
  --max-age-ms N       Limit delivery delay and visible age (default 5000)
  --max-gap-ms N       Limit projection from a fix (default 30000)
  --max-error-m N      Limit horizontal error in meters (default 50)
  --mode MODE          independent (default), device_gnss, or system
  --vertical-age-ms N  Vertical delivery and display age (default 5000)
  --vertical-gap-ms N  Projection window from an MSL anchor (default 30000)
  --vertical-error-m N Maximum known vertical error in meters (default 25)
  --sync-ms N          Maximum skew between components (default 250)
  --confirm-speed-mps N   Require consecutive fixes with this speed limit
  --confirm-interval-ms N Confirmation window (default 5000, requires speed)
  --compare-gap-ms N   Compare a second gap limit, omitting sensor values
  -h, --help           Show this message
  -V, --version        Print the core and replay format versions";
fn replay(
    config: Config,
    policy: Policy,
    compare_gap: Option<u64>,
    check: Option<Confirmation>,
    mut input: impl BufRead,
    mut out: impl Write,
) -> Result<(), String> {
    let mut stream = Stream::new(config, policy, compare_gap, check)?;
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
        let row = stream.push_line(&line)?;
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
    let (mut v_age, mut v_gap, mut v_error, mut sync, mut mode) = (None, None, None, None, None);
    let (mut speed, mut interval) = (None, None);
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
            "--confirm-speed-mps" if speed.is_none() => {
                speed = Some(value()?.parse::<f64>().map_err(|_| "invalid speed")?);
            }
            "--confirm-interval-ms" if interval.is_none() => interval = Some(ms(value()?)?),
            "--mode" if mode.is_none() => {
                mode = Some(value()?.parse::<Mode>().map_err(|_| "invalid mode")?)
            }
            "--vertical-age-ms" if v_age.is_none() => v_age = Some(ms(value()?)?),
            "--vertical-gap-ms" if v_gap.is_none() => v_gap = Some(ms(value()?)?),
            "--sync-ms" if sync.is_none() => sync = Some(ms(value()?)?),
            "--vertical-error-m" if v_error.is_none() => {
                v_error = Some(
                    value()?
                        .parse::<f64>()
                        .map_err(|_| "--vertical-error-m requires a number")?,
                )
            }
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
    let z = Policy::default();
    let policy = Policy {
        mode: mode.unwrap_or(z.mode),
        sync_ms: sync.unwrap_or(z.sync_ms),
        max_vertical_age_ms: v_age.unwrap_or(z.max_vertical_age_ms),
        max_vertical_gap_ms: v_gap.unwrap_or(z.max_vertical_gap_ms),
        max_vertical_error_m: v_error.unwrap_or(z.max_vertical_error_m),
    };
    if speed.is_none() && interval.is_some() {
        return Err("--confirm-interval-ms requires --confirm-speed-mps".into());
    }
    let check = speed.map(|max_speed_mps| Confirmation {
        max_speed_mps,
        max_interval_ms: interval.unwrap_or(5_000),
    });
    let out = io::stdout().lock();
    if path == "-" {
        replay(config, policy, compare, check, io::stdin().lock(), out)
    } else {
        let file = File::open(&path).map_err(|e| format!("{}: {e}", path.to_string_lossy()))?;
        replay(config, policy, compare, check, BufReader::new(file), out)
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
