use crate::{
    confirmation::History, offset_wgs84, vertical::Heights, Config, ConfigError, Confirmation,
    Decision, Displacement, Event, LocalPosition, Metadata, Mode, Policy, Position, Reason, Sample,
    Source, State, Vertical,
};

#[derive(Default)]
enum Horizontal {
    #[default]
    Empty,
    Absolute(Position),
    Relative(Displacement),
    Candidate {
        time: u64,
        area_id: u32,
    },
    Held {
        since_ms: u64,
    },
}

impl Horizontal {
    // Retain the watermark even when its corresponding output has expired.
    fn watermark(&self) -> Option<u64> {
        match self {
            Self::Empty => None,
            Self::Candidate { time, .. } => Some(*time),
            Self::Absolute(point) => Some(point.measured_ms),
            Self::Relative(step) => Some(step.measured_ms),
            Self::Held { since_ms } => Some(*since_ms),
        }
    }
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
    heights: Heights,
    policy: Policy,
    source: Option<Source>,
    local: Option<LocalPosition>,
    confirmation: Option<Confirmation>,
    history: History,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            limits: Config::default(),
            now_ms: 0,
            enabled: true,
            boundary_ms: None,
            horizontal: Horizontal::Empty,
            heights: Heights::default(),
            policy: Policy::default(),
            confirmation: None,
            history: History::default(),
            source: None,
            local: None,
        }
    }
}

impl Engine {
    /// Start with a custom policy. Zero age requires immediate delivery.
    ///
    /// # Errors
    /// Returns an error for a nonpositive or non-finite error budget.
    pub fn new(limits: Config) -> Result<Self, ConfigError> {
        Self::with_policy(
            limits,
            Policy {
                max_vertical_age_ms: limits.max_age_ms,
                ..Policy::default()
            },
        )
    }

    /// Configure independent limits, time synchronization and source isolation.
    ///
    /// # Errors
    /// Both error limits must be finite and strictly positive.
    pub fn with_policy(limits: Config, policy: Policy) -> Result<Self, ConfigError> {
        if [limits.max_error_m, policy.max_vertical_error_m]
            .iter()
            .any(|e| !e.is_finite() || *e <= 0.0)
        {
            return Err(ConfigError);
        }
        Ok(Self {
            limits,
            policy,
            ..Self::default()
        })
    }

    /// Require a pair of compatible fixes after startup, gaps, source changes
    /// and conflicts. The second observation supplies the published position.
    /// This checks continuity only. It cannot authenticate a receiver.
    ///
    /// # Errors
    /// Requires positive, finite error limits and speed and a nonzero interval.
    pub fn with_confirmation(
        limits: Config,
        policy: Policy,
        confirmation: Confirmation,
    ) -> Result<Self, ConfigError> {
        if !confirmation.max_speed_mps.is_finite()
            || confirmation.max_speed_mps <= 0.0
            || confirmation.max_interval_ms == 0
        {
            return Err(ConfigError);
        }
        let mut engine = Self::with_policy(limits, policy)?;
        engine.confirmation = Some(confirmation);
        Ok(engine)
    }

    /// Apply one event in receipt order and return the current snapshot.
    ///
    /// Revoke and reset take effect even with malformed timestamps. A reset clears
    /// the segment without reauthorizing a disabled session. After a reset or
    /// restored permission, samples must be measured strictly after the boundary.
    pub fn push(&mut self, event: Event) -> Decision {
        self.push_with(event, Metadata::default())
    }

    /// Process a measurement with explicit provenance and optional error bounds.
    pub fn push_with(&mut self, event: Event, meta: Metadata) -> Decision {
        let mut vertical_issue = None;
        let reason = self.process(event, meta, &mut vertical_issue);
        let mut d = self.snapshot(reason);
        if self.enabled {
            if let Some(r) = vertical_issue {
                d.vertical.reason = r;
            } else if matches!(
                event.sample,
                Sample::Altitude { .. } | Sample::Climb { .. } | Sample::Pressure { .. }
            ) && !matches!(reason, Reason::Altitude | Reason::Climb | Reason::Pressure)
            {
                d.vertical.reason = reason;
            }
        }
        d
    }

    /// Compatibility view for C ABI v1. Only the fix itself can supply MSL.
    #[doc(hidden)]
    pub fn push_legacy(&mut self, event: Event) -> Decision {
        let mut d = self.push(event);
        if let (Some(pos), Horizontal::Absolute(original)) = (&mut d.position, &self.horizontal) {
            pos.msl_m = original.msl_m;
        }
        d
    }

    fn clear(&mut self) {
        self.boundary_ms = Some(self.now_ms);
        self.horizontal = Horizontal::Empty;
        self.history = History::default();
        self.heights = Heights::default();
        self.local = None;
        self.source = None;
    }

    fn process(
        &mut self,
        event: Event,
        meta: Metadata,
        vertical_issue: &mut Option<Reason>,
    ) -> Reason {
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
        let is_vertical = matches!(
            sample,
            Sample::Altitude { .. }
                | Sample::Pressure { .. }
                | Sample::Climb { .. }
                | Sample::VerticalConflict
        );
        let max_age = if is_vertical {
            self.policy.max_vertical_age_ms
        } else {
            self.limits.max_age_ms
        };
        if self.now_ms - t > max_age {
            return Reason::Stale;
        }
        let Some(source) = self.select_source(sample, meta.source) else {
            return Reason::SourceExcluded;
        };
        if (meta.vertical_error_m.is_some()
            && !matches!(
                sample,
                Sample::Altitude { .. } | Sample::Fix { msl_m: Some(_), .. }
            ))
            || (meta.pressure_error_pa.is_some() && !matches!(sample, Sample::Pressure { .. }))
        {
            return Reason::Invalid;
        }
        if matches!(
            sample,
            Sample::Fix { .. } | Sample::Motion { .. } | Sample::Candidate { .. }
        ) {
            if let Some(r) = time_error(self.horizontal.watermark(), t) {
                return r;
            }
        }
        let outcome = match sample {
            Sample::Grant => {
                if !self.enabled {
                    self.clear();
                    self.enabled = true;
                }
                return Reason::Granted;
            }
            Sample::Pressure { pressure_pa } => {
                return self.heights.pressure(
                    t,
                    self.now_ms,
                    pressure_pa,
                    meta.pressure_error_pa,
                    self.policy,
                )
            }
            Sample::Altitude { msl_m } => return self.heights.anchor(t, msl_m, meta, self.policy),
            Sample::Climb { up_m, error_m } => {
                return self
                    .heights
                    .climb(t, self.now_ms, up_m, error_m, self.policy)
            }
            Sample::VerticalConflict => {
                self.heights.hold(self.now_ms);
                return Reason::VerticalConflict;
            }
            Sample::Conflict => {
                self.history = History::default();
                self.horizontal = Horizontal::Held {
                    since_ms: self.now_ms,
                };
                self.source = None;
                self.local = None;
                return Reason::Conflict;
            }
            Sample::Candidate { area_id } => {
                if matches!(self.horizontal, Horizontal::Held { .. }) {
                    return Reason::Conflict;
                }
                self.history = History::default();
                Ok((
                    Horizontal::Candidate { time: t, area_id },
                    Reason::Candidate,
                ))
            }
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
            Sample::Reset | Sample::Revoke | Sample::Tick => {
                unreachable!("handled before measurements")
            }
        };
        let (next, reason) = match outcome {
            Ok(v) => v,
            Err(r) => return r,
        };
        if let (Some(check), Horizontal::Absolute(point), Sample::Fix { .. }) =
            (self.confirmation, &next, sample)
        {
            if let Some(issue) = self.history.check(check, *point, source) {
                self.horizontal = Horizontal::Held { since_ms: t };
                self.source = None;
                self.local = None;
                return issue;
            }
        }
        self.local = match (&next, sample) {
            (Horizontal::Absolute(_), Sample::Fix { msl_m, .. }) => {
                if let Some(value) = msl_m {
                    let v = if self.now_ms - t > self.policy.max_vertical_age_ms {
                        Reason::Stale
                    } else {
                        self.heights.anchor(t, value, meta, self.policy)
                    };
                    if v != Reason::Altitude {
                        *vertical_issue = Some(v);
                    }
                }
                Some(LocalPosition {
                    east_m: 0.0,
                    north_m: 0.0,
                    error_m: 0.0,
                    measured_ms: t,
                    reference_ms: t,
                })
            }
            (
                Horizontal::Absolute(_),
                Sample::Motion {
                    east_m,
                    north_m,
                    error_m,
                },
            ) => self.local.map(|p| LocalPosition {
                east_m: p.east_m + east_m,
                north_m: p.north_m + north_m,
                error_m: p.error_m + error_m,
                measured_ms: t,
                reference_ms: p.reference_ms,
            }),
            (Horizontal::Relative(d), _) => {
                let reference_ms = if reason == Reason::NoAnchor {
                    self.local.map_or(t, |p| p.reference_ms)
                } else {
                    t
                };
                Some(LocalPosition {
                    east_m: d.east_m,
                    north_m: d.north_m,
                    error_m: d.error_m,
                    measured_ms: t,
                    reference_ms,
                })
            }
            _ => None,
        };
        self.horizontal = next;
        self.source = Some(source);
        reason
    }

    fn select_source(&self, sample: Sample, source: Source) -> Option<Source> {
        match sample {
            Sample::Fix { .. } | Sample::Altitude { .. } | Sample::Candidate { .. } => {
                let allowed = match self.policy.mode {
                    Mode::Independent => {
                        matches!(source, Source::Verified | Source::Satellite | Source::Radio)
                    }
                    Mode::DeviceGnss => source == Source::DeviceGnss,
                    Mode::System => source == Source::System,
                };
                allowed.then_some(source)
            }
            Sample::Pressure { .. } => {
                matches!(source, Source::Verified | Source::Barometer).then_some(Source::Barometer)
            }
            Sample::Motion { .. } | Sample::Climb { .. } => {
                matches!(source, Source::Verified | Source::Inertial).then_some(Source::Inertial)
            }
            _ => Some(source),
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
            Horizontal::Empty | Horizontal::Candidate { .. } => Reason::NoAnchor,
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
            Horizontal::Held { .. } if self.history.waiting() => Reason::AwaitingFix,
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
            local: None,
            source: None,
            area_id: None,
            vertical: Vertical::empty(State::Disabled, reason),
            synchronized: false,
        };
        if !self.enabled {
            return decision;
        }
        decision.relative_height = self.heights.relative(self.now_ms, self.policy);
        decision.vertical = self.heights.snapshot(self.now_ms, self.policy);
        if matches!(reason, Reason::Reset | Reason::Granted)
            && decision.vertical.state == State::Unknown
        {
            decision.vertical.reason = reason;
        }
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
            Horizontal::Relative(d) => {
                decision.relative = Some(d);
                State::Relative
            }
            Horizontal::Candidate { area_id, .. } => {
                decision.area_id = Some(area_id);
                State::Candidate
            }
        };
        if !matches!(decision.state, State::Unknown | State::Held) {
            decision.source = self.source;
            decision.local = self.local;
        }
        decision.synchronized = decision
            .local
            .zip(decision.vertical.measured_ms)
            .is_some_and(|(xy, z)| xy.measured_ms.abs_diff(z) <= self.policy.sync_ms);
        if let Some(p) = &mut decision.position {
            p.msl_m = decision.vertical.msl_m.filter(|_| decision.synchronized);
        }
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
