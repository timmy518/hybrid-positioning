use crate::{
    offset_wgs84, relative_height_m, Config, ConfigError, Decision, Displacement, Event, Position,
    Reason, RelativeHeight, Sample, State,
};

#[derive(Default)]
enum Horizontal {
    #[default]
    Empty,
    Absolute(Position),
    Relative(Displacement),
    Held {
        since_ms: u64,
    },
}

impl Horizontal {
    // Retain the watermark even when its corresponding output has expired.
    fn watermark(&self) -> Option<u64> {
        match self {
            Self::Empty => None,
            Self::Absolute(point) => Some(point.measured_ms),
            Self::Relative(step) => Some(step.measured_ms),
            Self::Held { since_ms } => Some(*since_ms),
        }
    }
}

// Keep the vertical reference independent of horizontal policy experiments.
const MAX_PRESSURE_PAUSE_MS: u64 = 30_000;

struct Barometer {
    reference_pa: f64,
    height: RelativeHeight,
}

/// One offline, fixed-size stream processor. It stores no history or device identifiers.
///
/// Create one instance per device and monotonic clock epoch. Its initial state assumes
/// the caller has permission. Use a new instance after a clock restart.
pub struct Engine {
    limits: Config,
    now_ms: u64,
    enabled: bool,
    // Inputs buffered before a control action cannot enter a new segment.
    boundary_ms: Option<u64>,
    horizontal: Horizontal,
    barometer: Option<Barometer>,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            limits: Config::default(),
            now_ms: 0,
            enabled: true,
            boundary_ms: None,
            horizontal: Horizontal::Empty,
            barometer: None,
        }
    }
}

impl Engine {
    /// Start with a custom policy. Zero age requires immediate delivery.
    ///
    /// # Errors
    /// Returns an error for a nonpositive or non-finite error budget.
    pub fn new(limits: Config) -> Result<Self, ConfigError> {
        if !limits.max_error_m.is_finite() || limits.max_error_m <= 0.0 {
            return Err(ConfigError);
        }
        Ok(Self {
            limits,
            ..Self::default()
        })
    }

    /// Apply one event in receipt order and return the current snapshot.
    ///
    /// Revoke and reset take effect even with malformed timestamps. A reset clears
    /// the segment without reauthorizing a disabled session. After a reset or
    /// restored permission, samples must be measured strictly after the boundary.
    pub fn push(&mut self, event: Event) -> Decision {
        let reason = self.process(event);
        self.snapshot(reason)
    }

    fn clear(&mut self) {
        self.boundary_ms = Some(self.now_ms);
        self.horizontal = Horizontal::Empty;
        self.barometer = None;
    }

    fn process(&mut self, event: Event) -> Reason {
        let Event {
            measured_ms: t,
            received_ms,
            sample,
        } = event;
        if matches!(sample, Sample::Revoke | Sample::Reset) {
            self.now_ms = self.now_ms.max(received_ms);
            self.clear();
            if matches!(sample, Sample::Reset) {
                return Reason::Reset;
            }
            self.enabled = false;
            return Reason::Revoked;
        }
        if received_ms < self.now_ms {
            return Reason::OutOfOrder;
        }
        self.now_ms = received_ms;
        if t > received_ms {
            return Reason::Future;
        }
        if !self.enabled && !matches!(sample, Sample::Grant) {
            return Reason::Disabled;
        }
        if matches!(sample, Sample::Tick) {
            return self.tick_reason();
        }
        if self.boundary_ms.is_some_and(|b| t <= b) {
            return Reason::BeforeReset;
        }
        if self.now_ms - t > self.limits.max_age_ms {
            return Reason::Stale;
        }
        match sample {
            Sample::Grant => {
                if !self.enabled {
                    self.clear();
                    self.enabled = true;
                }
                return Reason::Granted;
            }
            Sample::Pressure { pressure_pa } => return self.pressure(t, pressure_pa),
            Sample::Conflict => {
                // A conflict never validates, moves or restores a position.
                self.horizontal = Horizontal::Held {
                    since_ms: self.now_ms,
                };
                return Reason::Conflict;
            }
            _ => {}
        }

        if let Some(r) = time_error(self.horizontal.watermark(), t) {
            return r;
        }
        let outcome = match sample {
            Sample::Fix {
                latitude_deg,
                longitude_deg,
                horizontal_error_m,
                msl_m,
            } => self.fix(Position {
                latitude_deg,
                longitude_deg,
                horizontal_error_m,
                msl_m,
                measured_ms: t,
                fix_ms: t,
            }),
            Sample::Motion {
                east_m,
                north_m,
                error_m,
            } => self.motion(Displacement {
                east_m,
                north_m,
                error_m,
                measured_ms: t,
            }),
            _ => unreachable!("control and pressure samples handled above"),
        };
        match outcome {
            Ok((next, reason)) => {
                self.horizontal = next;
                reason
            }
            Err(reason) => reason,
        }
    }

    fn fix(&self, point: Position) -> Result<(Horizontal, Reason), Reason> {
        if !(-90.0..=90.0).contains(&point.latitude_deg)
            || !(-180.0..=180.0).contains(&point.longitude_deg)
            || !valid_error(point.horizontal_error_m)
            || point.msl_m.is_some_and(|alt| !alt.is_finite())
        {
            return Err(Reason::Invalid);
        }
        if point.horizontal_error_m > self.limits.max_error_m {
            return Err(Reason::ErrorExceeded);
        }
        Ok((Horizontal::Absolute(point), Reason::Fix))
    }

    fn motion(&self, step: Displacement) -> Result<(Horizontal, Reason), Reason> {
        let t = step.measured_ms;
        if !valid_error(step.error_m)
            || !(0.0..=10_000.0).contains(&step.east_m.hypot(step.north_m))
        {
            return Err(Reason::Invalid);
        }
        let reason = match self.horizontal {
            Horizontal::Held { .. } => return Err(Reason::Conflict),
            Horizontal::Empty => Reason::NoAnchor,
            Horizontal::Absolute(point) => {
                let error = point.horizontal_error_m + step.error_m;
                if self.now_ms - point.fix_ms > self.limits.max_gap_ms {
                    Reason::GapExceeded
                } else if error > self.limits.max_error_m {
                    Reason::ErrorExceeded
                } else {
                    let (latitude_deg, longitude_deg) = offset_wgs84(
                        point.latitude_deg,
                        point.longitude_deg,
                        step.east_m,
                        step.north_m,
                    )
                    .ok_or(Reason::Invalid)?;
                    let point = Position {
                        latitude_deg,
                        longitude_deg,
                        horizontal_error_m: error,
                        msl_m: None,
                        measured_ms: t,
                        fix_ms: point.fix_ms,
                    };
                    return Ok((Horizontal::Absolute(point), Reason::Motion));
                }
            }
            Horizontal::Relative(previous) => {
                if t - previous.measured_ms <= self.limits.max_gap_ms {
                    let sum = Displacement {
                        east_m: previous.east_m + step.east_m,
                        north_m: previous.north_m + step.north_m,
                        error_m: previous.error_m + step.error_m,
                        measured_ms: t,
                    };
                    if !sum.error_m.is_finite() {
                        return Err(Reason::Invalid);
                    }
                    return Ok((Horizontal::Relative(sum), Reason::NoAnchor));
                }
                Reason::GapExceeded
            }
        };
        // The first step that cannot be projected begins a new local segment.
        Ok((Horizontal::Relative(step), reason))
    }

    fn pressure(&mut self, t: u64, pressure_pa: f64) -> Reason {
        let mut reference_pa = pressure_pa;
        let mut reference_ms = t;
        if let Some(previous) = &self.barometer {
            if let Some(r) = time_error(Some(previous.height.measured_ms), t) {
                return r;
            }
            if t - previous.height.measured_ms <= MAX_PRESSURE_PAUSE_MS {
                reference_pa = previous.reference_pa;
                reference_ms = previous.height.reference_ms;
            }
        }
        let Some(height_m) = relative_height_m(reference_pa, pressure_pa) else {
            return Reason::Invalid;
        };
        self.barometer = Some(Barometer {
            reference_pa,
            height: RelativeHeight {
                change_m: height_m,
                measured_ms: t,
                reference_ms,
            },
        });
        Reason::Pressure
    }

    // Expiration is a pure view of the clock. Inserting an intermediate tick
    // cannot alter the result of a later sensor event.
    fn expiry(&self) -> Option<Reason> {
        if let Horizontal::Absolute(point) = self.horizontal {
            if point.measured_ms != point.fix_ms
                && self.now_ms - point.fix_ms > self.limits.max_gap_ms
            {
                return Some(Reason::GapExceeded);
            }
        }
        self.horizontal
            .watermark()
            .filter(|t| self.now_ms - t > self.limits.max_age_ms)
            .map(|_| Reason::Stale)
    }

    fn tick_reason(&self) -> Reason {
        match self.horizontal {
            Horizontal::Held { .. } => Reason::Conflict,
            Horizontal::Empty => Reason::Tick,
            _ => self.expiry().unwrap_or(Reason::Tick),
        }
    }

    fn snapshot(&self, reason: Reason) -> Decision {
        let mut decision = Decision {
            state: State::Disabled,
            reason,
            position: None,
            relative: None,
            relative_height: None,
        };
        if !self.enabled {
            return decision;
        }
        decision.relative_height = self
            .barometer
            .as_ref()
            .filter(|sensor| self.now_ms - sensor.height.measured_ms <= self.limits.max_age_ms)
            .map(|sensor| sensor.height);
        decision.state = match self.horizontal {
            Horizontal::Held { .. } => State::Held,
            Horizontal::Empty => State::Unknown,
            _ if self.expiry().is_some() => State::Unknown,
            Horizontal::Absolute(point) => {
                decision.position = Some(point);
                if point.measured_ms == point.fix_ms {
                    State::Confirmed
                } else {
                    State::Estimated
                }
            }
            Horizontal::Relative(delta) => {
                decision.relative = Some(delta);
                State::Relative
            }
        };
        decision
    }
}

fn valid_error(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

fn time_error(last_ms: Option<u64>, t: u64) -> Option<Reason> {
    match last_ms {
        Some(last) if t < last => Some(Reason::OutOfOrder),
        Some(last) if t == last => Some(Reason::Duplicate),
        _ => None,
    }
}
