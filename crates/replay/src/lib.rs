//! Shared streaming JSONL reader for the native CLI and the WebAssembly adapter.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

use hybrid_positioning::{
    Config, Confirmation, Decision, Engine, Event, Metadata, Mode, Policy, Sample, Source, VERSION,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Current decision format version.
pub const SCHEMA: u32 = 2;
/// Per-record size limit, excluding newline bytes.
pub const MAX_LINE_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
struct Record {
    measured_ms: u64,
    received_ms: u64,
    #[serde(default = "current_schema")]
    schema: u32,
    #[serde(default = "verified")]
    source: String,
    #[serde(flatten)]
    payload: Input,
}

fn current_schema() -> u32 {
    SCHEMA
}
fn verified() -> String {
    "verified".into()
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Fix {
        latitude_deg: f64,
        longitude_deg: f64,
        horizontal_error_m: f64,
        msl_m: Option<f64>,
        vertical_error_m: Option<f64>,
    },
    Motion {
        east_m: f64,
        north_m: f64,
        error_m: f64,
    },
    Travel {
        distance_m: f64,
        heading_deg: f64,
        distance_error_m: f64,
        heading_error_deg: f64,
    },
    Steps {
        count: u32,
        step_m: f64,
        heading_deg: f64,
        step_error_m: f64,
        heading_error_deg: f64,
    },
    Pressure {
        pressure_pa: f64,
        pressure_error_pa: Option<f64>,
    },
    Altitude {
        msl_m: f64,
        vertical_error_m: Option<f64>,
    },
    Climb {
        up_m: f64,
        error_m: f64,
    },
    Candidate {
        area_id: u32,
    },
    Tick {},
    Reset {},
    Revoke {},
    Grant {},
    Conflict {},
    VerticalConflict {},
}

impl Record {
    fn decode(self) -> Option<(Event, Metadata)> {
        if !matches!(self.schema, 1 | SCHEMA) {
            return None;
        }
        let mut meta = Metadata {
            source: self.source.parse::<Source>().ok()?,
            ..Metadata::default()
        };
        let sample = match self.payload {
            Input::Fix {
                latitude_deg,
                longitude_deg,
                horizontal_error_m,
                msl_m,
                vertical_error_m,
            } => {
                meta.vertical_error_m = vertical_error_m;
                Sample::Fix {
                    latitude_deg,
                    longitude_deg,
                    horizontal_error_m,
                    msl_m,
                }
            }
            Input::Motion {
                east_m,
                north_m,
                error_m,
            } => Sample::Motion {
                east_m,
                north_m,
                error_m,
            },
            Input::Travel {
                distance_m,
                heading_deg,
                distance_error_m,
                heading_error_deg,
            } => {
                if self.schema == 1 {
                    return None;
                }
                hybrid_positioning::travel(
                    distance_m,
                    heading_deg,
                    distance_error_m,
                    heading_error_deg,
                )?
            }
            Input::Steps {
                count,
                step_m,
                heading_deg,
                step_error_m,
                heading_error_deg,
            } => {
                if self.schema == 1 {
                    return None;
                }
                hybrid_positioning::steps(
                    count,
                    step_m,
                    heading_deg,
                    step_error_m,
                    heading_error_deg,
                )?
            }
            Input::Pressure {
                pressure_pa,
                pressure_error_pa,
            } => {
                meta.pressure_error_pa = pressure_error_pa;
                Sample::Pressure { pressure_pa }
            }
            Input::Altitude {
                msl_m,
                vertical_error_m,
            } => {
                meta.vertical_error_m = vertical_error_m;
                Sample::Altitude { msl_m }
            }
            Input::Climb { up_m, error_m } => Sample::Climb { up_m, error_m },
            Input::Candidate { area_id } => Sample::Candidate { area_id },
            Input::Tick {} => Sample::Tick,
            Input::Reset {} => Sample::Reset,
            Input::Revoke {} => Sample::Revoke,
            Input::Grant {} => Sample::Grant,
            Input::Conflict {} => Sample::Conflict,
            Input::VerticalConflict {} => Sample::VerticalConflict,
        };
        if self.schema == 1
            && (meta != Metadata::default()
                || matches!(
                    sample,
                    Sample::Altitude { .. }
                        | Sample::Climb { .. }
                        | Sample::VerticalConflict
                        | Sample::Candidate { .. }
                ))
        {
            return None;
        }
        Some((
            Event {
                measured_ms: self.measured_ms,
                received_ms: self.received_ms,
                sample,
            },
            meta,
        ))
    }
}

fn policy_record(config: Config, policy: Policy, check: Option<Confirmation>) -> Value {
    json!({
        "version": 1,
        "max_age_ms":config.max_age_ms, "max_gap_ms":config.max_gap_ms,
        "max_error_m":config.max_error_m, "sync_ms":policy.sync_ms,
        "max_vertical_age_ms":policy.max_vertical_age_ms,
        "max_vertical_gap_ms":policy.max_vertical_gap_ms,
        "max_vertical_error_m":policy.max_vertical_error_m,
        "confirmation":check.map(|c|json!({
            "max_speed_mps":c.max_speed_mps,"max_interval_ms":c.max_interval_ms
        })),
    })
}

fn output(
    line: u64,
    event: &Event,
    decision: Decision,
    mode: Mode,
    policy: &Value,
    input_source: Source,
) -> Value {
    let z = decision.vertical;
    json!({
        "schema": SCHEMA,
        "core_version": VERSION,
        "line": line,
        "measured_ms": event.measured_ms,
        "received_ms": event.received_ms,
        "state": decision.state.as_str(),
        "mode":mode.as_str(),
        "policy":policy,
        "input_source":input_source.as_str(),
        "source":decision.source.map(Source::as_str),
        "synchronized":decision.synchronized,
        "area_id":decision.area_id,
        "xyz":decision.xyz().map(|v|json!({
            "x_m":v.x_m,"y_m":v.y_m,"z_m":v.z_m,"reference_ms":v.reference_ms,
            "horizontal_ms":v.horizontal_ms,"vertical_ms":v.vertical_ms,
        })),
        "local":decision.local.map(|v|json!({
            "east_m":v.east_m,"north_m":v.north_m,"error_m":v.error_m,
            "reference_ms":v.reference_ms,"measured_ms":v.measured_ms,
        })),
        "vertical":{
            "state":z.state.as_str(),"reason":z.reason.as_str(),"msl_m":z.msl_m,"up_m":z.up_m,
            "error_m":z.error_m,"source":z.source.map(Source::as_str),
            "measured_ms":z.measured_ms,"reference_ms":z.reference_ms,
        },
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

/// One causal stream. Start a new stream for a different device or clock epoch.
pub struct Stream {
    engine: Engine,
    candidate: Option<(u64, Engine)>,
    limits: Value,
    mode: Mode,
    gap: u64,
    number: u64,
}

impl Stream {
    /// Validate options before processing the first event.
    pub fn new(
        config: Config,
        policy: Policy,
        compare_gap: Option<u64>,
        check: Option<Confirmation>,
    ) -> Result<Self, String> {
        let limits = policy_record(config, policy, check);
        let make_engine = |c| match check {
            Some(settings) => Engine::with_confirmation(c, policy, settings),
            None => Engine::with_policy(c, policy),
        };
        let engine = make_engine(config).map_err(|e| e.to_string())?;
        let candidate = compare_gap
            .map(|max_gap_ms| {
                make_engine(Config {
                    max_gap_ms,
                    ..config
                })
                .map(|engine| (max_gap_ms, engine))
            })
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            engine,
            candidate,
            limits,
            mode: policy.mode,
            gap: config.max_gap_ms,
            number: 0,
        })
    }

    /// Consume one UTF-8 record without a line terminator. Discard the stream
    /// and any partial output on a format error. Diagnostics exclude raw values.
    pub fn push_line(&mut self, line: &[u8]) -> Result<String, String> {
        self.number = self.number.checked_add(1).ok_or("line count overflow")?;
        let number = self.number;
        if line.len() > MAX_LINE_BYTES {
            return Err(format!("line {number}: exceeds {MAX_LINE_BYTES} bytes"));
        }
        // Serde's full message can include raw field names or sample values.
        let data = if number == 1 {
            line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line)
        } else {
            line
        };
        let record: Record = serde_json::from_slice(data).map_err(|e| {
            if e.is_data() {
                format!("line {number}: invalid event type or fields")
            } else {
                format!("line {number}: malformed JSON at column {}", e.column())
            }
        })?;
        let (event, meta) = record
            .decode()
            .ok_or_else(|| format!("line {number}: unsupported schema, source or travel data"))?;
        let decision = self.engine.push_with(event, meta);
        let row = match &mut self.candidate {
            Some((gap, other)) => comparison(
                number,
                &event,
                decision,
                other.push_with(event, meta),
                self.gap,
                *gap,
            ),
            None => output(
                number,
                &event,
                decision,
                self.mode,
                &self.limits,
                meta.source,
            ),
        };
        Ok(row.to_string())
    }
}
