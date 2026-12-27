#![forbid(unsafe_code)]

use hp_solvers::{
    solve_ranges, solve_satellites, Ecef, Enu, Geodetic, Range, Satellite, MAX_OBSERVATIONS,
};
use std::error::Error;
use std::io::{self, BufRead, Read};
use std::process::ExitCode;

const USAGE: &str = "Usage:
  hp-solve satellite MEASURED_MS RECEIVED_MS GEOID_M|-
    stdin rows: id x_m y_m z_m corrected_pseudorange_m sigma_m
  hp-solve range MEASURED_MS RECEIVED_MS GEOID_M|- LAT_DEG LON_DEG ELLIPSOID_M
    stdin rows: id east_m north_m up_m distance_m sigma_m
One epoch, 4 to 128 rows. Use - for unknown geoid height.";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn parse_row(line: &str) -> Option<(u32, [f64; 5])> {
    let mut fields = line.split_ascii_whitespace();
    let id = fields.next()?.parse().ok()?;
    let mut values = [0.0; 5];
    for value in &mut values {
        *value = fields.next()?.parse().ok()?;
    }
    fields.next().is_none().then_some((id, values))
}

fn read_rows<T>(build: impl Fn(u32, [f64; 5]) -> T) -> Result<Vec<T>> {
    let mut input = io::stdin().lock();
    let mut rows = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let len = input.by_ref().take(1025).read_line(&mut line)?;
        if len == 0 {
            return Ok(rows);
        }
        if rows.len() == MAX_OBSERVATIONS {
            return Err("too many observations".into());
        }
        if len > 1024 {
            return Err("observation exceeds 1024 bytes".into());
        }
        // Some Windows text pipelines prefix the stream with a UTF-8 BOM.
        let row = if rows.is_empty() {
            line.strip_prefix('\u{feff}').unwrap_or(&line)
        } else {
            &line
        };
        let (id, values) = parse_row(row)
            .ok_or_else(|| format!("invalid observation on line {}", rows.len() + 1))?;
        rows.push(build(id, values));
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!("{USAGE}");
        return Ok(());
    }
    let [mode, measured, received, geoid, origin @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let measured_ms: u64 = measured.parse()?;
    let received_ms: u64 = received.parse()?;
    if received_ms < measured_ms {
        return Err("received_ms precedes measured_ms".into());
    }
    let geoid_m = if geoid == "-" {
        None
    } else {
        Some(geoid.parse::<f64>()?)
    };
    let (source, point, quality) = match (mode.as_str(), origin) {
        ("satellite", []) => {
            let satellites = read_rows(|id, [x_m, y_m, z_m, pseudorange_m, sigma_m]| Satellite {
                id,
                position: Ecef { x_m, y_m, z_m },
                pseudorange_m,
                sigma_m,
            })?;
            let fix = solve_satellites(&satellites)?;
            eprintln!("clock_bias_m={}", fix.clock_bias_m);
            ("satellite", fix.position.to_geodetic()?, fix.quality)
        }
        ("range", [lat, lon, height]) => {
            let origin = Geodetic {
                latitude_deg: lat.parse()?,
                longitude_deg: lon.parse()?,
                ellipsoid_m: height.parse()?,
            };
            origin.to_ecef()?;
            let ranges = read_rows(|id, [east_m, north_m, up_m, distance_m, sigma_m]| Range {
                id,
                anchor: Enu {
                    east_m,
                    north_m,
                    up_m,
                },
                distance_m,
                sigma_m,
            })?;
            let fix = solve_ranges(&ranges)?;
            (
                "radio",
                fix.position.to_ecef(origin)?.to_geodetic()?,
                fix.quality,
            )
        }
        _ => return Err(USAGE.into()),
    };
    let vertical = match geoid_m {
        Some(n) => format!(
            r#","msl_m":{},"vertical_error_m":{}"#,
            point.msl_m(n)?,
            quality.vertical_error_m
        ),
        None => String::new(),
    };
    eprintln!(
        "pdop={} rms_residual_m={} max_residual_sigma={} degrees_of_freedom={}",
        quality.pdop,
        quality.rms_residual_m,
        quality.max_residual_sigma,
        quality.degrees_of_freedom
    );
    if quality.degrees_of_freedom == 0 {
        eprintln!("warning: no redundant observation for a residual check");
    }
    println!(
        r#"{{"schema":2,"type":"fix","source":"{source}","measured_ms":{measured_ms},"received_ms":{received_ms},"latitude_deg":{},"longitude_deg":{},"horizontal_error_m":{}{vertical}}}"#,
        point.latitude_deg, point.longitude_deg, quality.horizontal_error_m
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hp-solve: {error}");
            ExitCode::FAILURE
        }
    }
}
