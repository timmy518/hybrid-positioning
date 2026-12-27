//! The pressure stream has its own zero. A second, time-paired reference is
//! needed to translate pressure changes into an absolute height.
use crate::{relative_height_m, Metadata, Policy, Reason, RelativeHeight, Source, State, Vertical};

const MAX_PRESSURE_PAUSE_MS: u64 = 30_000;

#[derive(Clone, Copy)]
struct Reading {
    pa: f64,
    error_pa: Option<f64>,
    time: u64,
}

#[derive(Clone, Copy)]
struct Barometer {
    zero: Reading,
    last: Reading,
    relative: RelativeHeight,
}

/// Keep the known part of an incomplete bound so it can still exhaust the budget.
#[derive(Clone, Copy)]
struct Bound {
    meters: f64,
    complete: bool,
}

impl Bound {
    fn new(meters: Option<f64>) -> Self {
        Self {
            meters: meters.unwrap_or(0.0),
            complete: meters.is_some(),
        }
    }

    fn add(self, other: Self) -> Self {
        Self {
            meters: self.meters + other.meters,
            complete: self.complete && other.complete,
        }
    }
}

#[derive(Clone, Copy)]
struct Height {
    time: u64,
    origin: u64,
    msl: Option<f64>,
    up: f64,
    bound: Bound,
    source: Source,
    reason: Reason,
}

#[derive(Default)]
pub(super) struct Heights {
    current: Option<Height>,
    pressure: Option<Barometer>,
    // Never pair a projected height as a new absolute reference.
    pairing: Option<(Height, Reading)>,
    // Keep the cutoff even after recovery so delayed pressure cannot re-pair.
    conflict_ms: Option<u64>,
}

impl Vertical {
    pub(super) fn empty(state: State, reason: Reason) -> Self {
        Self {
            state,
            reason,
            msl_m: None,
            up_m: None,
            error_m: None,
            reference_ms: None,
            measured_ms: None,
            source: None,
        }
    }
}

impl Heights {
    pub(super) fn hold(&mut self, now: u64) {
        *self = Self {
            conflict_ms: Some(now),
            ..Self::default()
        };
    }

    pub(super) fn anchor(&mut self, time: u64, msl: f64, meta: Metadata, policy: Policy) -> Reason {
        if !msl.is_finite()
            || meta
                .vertical_error_m
                .is_some_and(|e| !e.is_finite() || e < 0.0)
        {
            return Reason::Invalid;
        }
        if meta
            .vertical_error_m
            .is_some_and(|e| e > policy.max_vertical_error_m)
        {
            return Reason::ErrorExceeded;
        }
        if self.conflict_ms.is_some_and(|t| time <= t) {
            return Reason::VerticalConflict;
        }
        if let Some(prev) = self.current {
            if time < prev.time {
                return Reason::OutOfOrder;
            }
            // A direct observation supersedes a simultaneous displacement.
            if time == prev.time && prev.reason == Reason::Altitude {
                return Reason::Duplicate;
            }
        }
        let anchor = Height {
            time,
            origin: time,
            up: 0.0,
            msl: Some(msl),
            bound: Bound::new(meta.vertical_error_m),
            source: meta.source,
            reason: Reason::Altitude,
        };
        self.current = Some(anchor);
        self.pairing = self
            .pressure
            .filter(|p| p.last.time.abs_diff(time) <= policy.sync_ms)
            .map(|p| (anchor, p.last));
        Reason::Altitude
    }

    pub(super) fn climb(
        &mut self,
        time: u64,
        now: u64,
        up: f64,
        error: f64,
        policy: Policy,
    ) -> Reason {
        if !up.is_finite() || up.abs() > 10_000.0 || !error.is_finite() || error < 0.0 {
            return Reason::Invalid;
        }
        if self
            .conflict_ms
            .is_some_and(|b| self.current.is_none() || time <= b)
        {
            return Reason::VerticalConflict;
        }
        let mut next = Height {
            time,
            origin: time,
            msl: None,
            up,
            bound: Bound::new(Some(error)),
            source: Source::Inertial,
            reason: Reason::NoAnchor,
        };
        if let Some(prev) = self.current {
            if time < prev.time {
                return Reason::OutOfOrder;
            }
            if time == prev.time {
                return Reason::Duplicate;
            }
            let bound = prev.bound.add(next.bound);
            if time - prev.time > policy.max_vertical_gap_ms
                || (prev.msl.is_some() && now - prev.origin > policy.max_vertical_gap_ms)
            {
                next.reason = Reason::GapExceeded;
            } else if prev.msl.is_some() && bound.meters > policy.max_vertical_error_m {
                next.reason = Reason::ErrorExceeded;
            } else {
                next.origin = prev.origin;
                next.up += prev.up;
                next.bound = bound;
                next.msl = prev.msl.map(|v| v + up);
                if next.msl.is_some() {
                    next.reason = Reason::Climb;
                }
            }
        }
        if !next.up.is_finite()
            || !next.bound.meters.is_finite()
            || next.msl.is_some_and(|v| !v.is_finite())
        {
            return Reason::Invalid;
        }
        // Do not mix independent incremental and barometric propagation chains.
        self.pairing = None;
        self.current = Some(next);
        Reason::Climb
    }

    pub(super) fn pressure(
        &mut self,
        t: u64,
        now: u64,
        pa: f64,
        error: Option<f64>,
        policy: Policy,
    ) -> Reason {
        if self
            .conflict_ms
            .is_some_and(|b| self.current.is_none() || t <= b)
        {
            return Reason::VerticalConflict;
        }
        let last = Reading {
            pa,
            error_pa: error,
            time: t,
        };
        let mut zero = last;
        if let Some(prev) = self.pressure {
            if t < prev.last.time {
                return Reason::OutOfOrder;
            }
            if t == prev.last.time {
                return Reason::Duplicate;
            }
            if t - prev.last.time <= MAX_PRESSURE_PAUSE_MS {
                zero = prev.zero;
            }
        }
        if !(30_000.0..=110_000.0).contains(&pa)
            || error.is_some_and(|e| {
                !e.is_finite() || e < 0.0 || pa - e < 30_000.0 || pa + e > 110_000.0
            })
        {
            return Reason::Invalid;
        }
        let Some(change_m) = relative_height_m(zero.pa, pa) else {
            return Reason::Invalid;
        };
        let relative = RelativeHeight {
            change_m,
            reference_ms: zero.time,
            measured_ms: t,
        };
        self.pressure = Some(Barometer {
            zero,
            last,
            relative,
        });
        if t == zero.time {
            self.pairing = None;
        }
        if let Some(prev) = self.current {
            if prev.reason == Reason::Altitude
                && t.abs_diff(prev.time) <= policy.sync_ms
                && self.pairing.is_none_or(|(_, reference)| {
                    t.abs_diff(prev.time) < reference.time.abs_diff(prev.time)
                })
            {
                self.pairing = Some((prev, last));
                return Reason::Pressure;
            }
            if t <= prev.time {
                return Reason::Pressure;
            }
        }

        let mut height = Height {
            time: t,
            origin: zero.time,
            msl: None,
            up: change_m,
            bound: pressure_bound(zero, last, change_m),
            source: Source::Barometer,
            reason: Reason::NoAnchor,
        };
        if let Some((anchor, reference)) = self.pairing {
            let Some(delta) = relative_height_m(reference.pa, pa) else {
                return Reason::Invalid;
            };
            let bound = anchor.bound.add(pressure_bound(reference, last, delta));
            if now - anchor.time > policy.max_vertical_gap_ms {
                height.reason = Reason::GapExceeded;
                self.pairing = None;
            } else if bound.meters > policy.max_vertical_error_m {
                height.reason = Reason::ErrorExceeded;
                self.pairing = None;
            } else {
                height.origin = anchor.time;
                height.msl = anchor.msl.map(|v| v + delta);
                height.up = delta;
                height.bound = bound;
                height.reason = Reason::Pressure;
            }
        }
        self.current = Some(height);
        Reason::Pressure
    }

    pub(super) fn relative(&self, now: u64, policy: Policy) -> Option<RelativeHeight> {
        self.pressure
            .filter(|p| now - p.last.time <= policy.max_vertical_age_ms)
            .map(|p| p.relative)
    }

    pub(super) fn snapshot(&self, now: u64, policy: Policy) -> Vertical {
        if self.conflict_ms.is_some() && self.current.is_none() {
            return Vertical::empty(State::Held, Reason::VerticalConflict);
        }
        let Some(h) = self.current else {
            return Vertical::empty(State::Unknown, Reason::NoAnchor);
        };
        if now - h.time > policy.max_vertical_age_ms {
            return Vertical::empty(State::Unknown, Reason::Stale);
        }
        let state = if h.msl.is_none() {
            State::Relative
        } else if h.reason == Reason::Altitude {
            State::Confirmed
        } else if now - h.origin > policy.max_vertical_gap_ms {
            return Vertical::empty(State::Unknown, Reason::GapExceeded);
        } else {
            State::Estimated
        };
        Vertical {
            state,
            reason: h.reason,
            msl_m: h.msl,
            up_m: Some(h.up),
            error_m: h.bound.complete.then_some(h.bound.meters),
            measured_ms: Some(h.time),
            reference_ms: Some(h.origin),
            source: Some(h.source),
        }
    }
}

// The model is monotone in each pressure input. Check both extreme ratios.
// This covers supplied measurement bounds only, never weather or HVAC drift.
fn pressure_bound(a: Reading, b: Reading, nominal: f64) -> Bound {
    if a.time == b.time {
        return Bound::new(Some(0.0));
    }
    let da = a.error_pa.unwrap_or(0.0);
    let db = b.error_pa.unwrap_or(0.0);
    let low = relative_height_m(a.pa - da, b.pa + db);
    let high = relative_height_m(a.pa + da, b.pa - db);
    match (low, high) {
        (Some(lo), Some(hi)) => Bound {
            meters: (nominal - lo).abs().max((hi - nominal).abs()),
            complete: a.error_pa.is_some() && b.error_pa.is_some(),
        },
        _ => Bound::new(None),
    }
}
