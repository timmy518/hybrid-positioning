//! XYZ extension. Keep the C-facing layouts flat and integer tags unchecked
//! until decoding, so an unrecognized C tag is never a Rust enum value.
use super::{
    boundary, create, hp_v1_destroy, push, HpDecision, HpEngine, HpEvent, HP_FIX, HP_NULL, HP_OK,
    HP_PRESSURE, HP_REVOKE,
};
use hybrid_positioning::{
    Config, Confirmation, Decision, Engine, Event, Metadata, Mode, Policy, Sample, Source,
};

pub const HP_ALTITUDE: u32 = 9;
pub const HP_CLIMB: u32 = 10;
pub const HP_VERTICAL_CONFLICT: u32 = 11;
pub const HP_CANDIDATE: u32 = 12;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HpV2Config {
    pub max_age_ms: u64,
    pub max_gap_ms: u64,
    pub max_error_m: f64,
    pub max_vertical_age_ms: u64,
    pub max_vertical_gap_ms: u64,
    pub max_vertical_error_m: f64,
    pub sync_ms: u64,
    pub mode: u32,
    pub reserved: u32,
}

impl Default for HpV2Config {
    fn default() -> Self {
        let config = Config::default();
        let policy = Policy::default();
        Self {
            max_age_ms: config.max_age_ms,
            max_gap_ms: config.max_gap_ms,
            max_error_m: config.max_error_m,
            max_vertical_age_ms: policy.max_vertical_age_ms,
            max_vertical_gap_ms: policy.max_vertical_gap_ms,
            max_vertical_error_m: policy.max_vertical_error_m,
            sync_ms: policy.sync_ms,
            mode: policy.mode.code(),
            reserved: 0,
        }
    }
}

impl HpV2Config {
    fn build(self, guard: Option<Confirmation>) -> Option<HpEngine> {
        if self.reserved != 0 {
            return None;
        }
        let config = Config {
            max_age_ms: self.max_age_ms,
            max_gap_ms: self.max_gap_ms,
            max_error_m: self.max_error_m,
        };
        let policy = Policy {
            max_vertical_age_ms: self.max_vertical_age_ms,
            max_vertical_gap_ms: self.max_vertical_gap_ms,
            max_vertical_error_m: self.max_vertical_error_m,
            sync_ms: self.sync_ms,
            mode: Mode::try_from(self.mode).ok()?,
        };
        Some(HpEngine {
            active: Some(
                match guard {
                    Some(g) => Engine::with_confirmation(config, policy, g),
                    None => Engine::with_policy(config, policy),
                }
                .ok()?,
            ),
            mode: Some(policy.mode),
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct HpV2Event {
    pub kind: u32,
    pub has_msl: u32,
    pub measured_ms: u64,
    pub received_ms: u64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub horizontal_error_m: f64,
    pub msl_m: f64,
    pub east_m: f64,
    pub north_m: f64,
    pub error_m: f64,
    pub pressure_pa: f64,
    pub source: u32,
    pub has_vertical_error: u32,
    pub has_pressure_error: u32,
    pub area_id: u32,
    pub vertical_error_m: f64,
    pub pressure_error_pa: f64,
    pub up_m: f64,
}

impl HpV2Event {
    fn decode(self) -> Option<(Event, Metadata)> {
        let event = |sample| Event {
            measured_ms: self.measured_ms,
            received_ms: self.received_ms,
            sample,
        };
        // Withdrawal must reach the core even when the rest of the event is corrupt.
        if self.kind == HP_REVOKE {
            return Some((event(Sample::Revoke), Metadata::default()));
        }
        if self.has_msl > 1
            || (self.has_msl == 1 && !matches!(self.kind, HP_FIX | HP_ALTITUDE))
            || (self.kind == HP_ALTITUDE && self.has_msl == 0)
            || self.has_vertical_error > self.has_msl
            || self.has_pressure_error > u32::from(self.kind == HP_PRESSURE)
        {
            return None;
        }
        let meta = Metadata {
            source: Source::try_from(self.source).ok()?,
            vertical_error_m: (self.has_vertical_error == 1).then_some(self.vertical_error_m),
            pressure_error_pa: (self.has_pressure_error == 1).then_some(self.pressure_error_pa),
        };
        let input = match self.kind {
            HP_ALTITUDE => event(Sample::Altitude { msl_m: self.msl_m }),
            HP_CLIMB => event(Sample::Climb {
                up_m: self.up_m,
                error_m: self.error_m,
            }),
            HP_VERTICAL_CONFLICT => event(Sample::VerticalConflict),
            HP_CANDIDATE => event(Sample::Candidate {
                area_id: self.area_id,
            }),
            _ => HpEvent {
                kind: self.kind,
                has_msl: self.has_msl,
                measured_ms: self.measured_ms,
                received_ms: self.received_ms,
                latitude_deg: self.latitude_deg,
                longitude_deg: self.longitude_deg,
                horizontal_error_m: self.horizontal_error_m,
                msl_m: self.msl_m,
                east_m: self.east_m,
                north_m: self.north_m,
                error_m: self.error_m,
                pressure_pa: self.pressure_pa,
            }
            .decode()?,
        };
        Some((input, meta))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HpV2Decision {
    pub state: u32,
    pub reason: u32,
    pub has_position: u32,
    pub has_msl: u32,
    pub has_relative: u32,
    pub has_relative_height: u32,
    pub measured_ms: u64,
    pub fix_ms: u64,
    pub relative_ms: u64,
    pub relative_height_ms: u64,
    pub pressure_reference_ms: u64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub horizontal_error_m: f64,
    pub msl_m: f64,
    pub east_m: f64,
    pub north_m: f64,
    pub error_m: f64,
    pub relative_height_m: f64,
    pub mode: u32,
    pub has_source: u32,
    pub source: u32,
    pub has_local: u32,
    pub has_area_id: u32,
    pub area_id: u32,
    pub synchronized: u32,
    pub vertical_state: u32,
    pub vertical_reason: u32,
    pub has_vertical_msl: u32,
    pub has_vertical_up: u32,
    pub has_vertical_error: u32,
    pub has_vertical_measured_ms: u32,
    pub has_vertical_reference_ms: u32,
    pub has_vertical_source: u32,
    pub vertical_source: u32,
    pub local_measured_ms: u64,
    pub local_reference_ms: u64,
    pub local_east_m: f64,
    pub local_north_m: f64,
    pub local_error_m: f64,
    pub vertical_measured_ms: u64,
    pub vertical_reference_ms: u64,
    pub vertical_msl_m: f64,
    pub vertical_up_m: f64,
    pub vertical_error_m: f64,
}

impl HpV2Decision {
    fn encode(d: Decision, mode: Mode) -> Self {
        let base = HpDecision::from(d);
        let z = d.vertical;
        let mut out = Self {
            state: base.state,
            reason: base.reason,
            has_position: base.has_position,
            has_msl: base.has_msl,
            has_relative: base.has_relative,
            has_relative_height: base.has_relative_height,
            measured_ms: base.measured_ms,
            fix_ms: base.fix_ms,
            relative_ms: base.relative_ms,
            relative_height_ms: base.relative_height_ms,
            pressure_reference_ms: base.pressure_reference_ms,
            latitude_deg: base.latitude_deg,
            longitude_deg: base.longitude_deg,
            horizontal_error_m: base.horizontal_error_m,
            msl_m: base.msl_m,
            east_m: base.east_m,
            north_m: base.north_m,
            error_m: base.error_m,
            relative_height_m: base.relative_height_m,
            mode: mode.code(),
            has_source: d.source.is_some().into(),
            source: d.source.map_or(0, Source::code),
            has_area_id: d.area_id.is_some().into(),
            area_id: d.area_id.unwrap_or_default(),
            synchronized: d.synchronized.into(),
            vertical_state: z.state.code(),
            vertical_reason: z.reason.code(),
            has_vertical_msl: z.msl_m.is_some().into(),
            has_vertical_up: z.up_m.is_some().into(),
            has_vertical_error: z.error_m.is_some().into(),
            has_vertical_measured_ms: z.measured_ms.is_some().into(),
            has_vertical_reference_ms: z.reference_ms.is_some().into(),
            has_vertical_source: z.source.is_some().into(),
            vertical_source: z.source.map_or(0, Source::code),
            vertical_measured_ms: z.measured_ms.unwrap_or_default(),
            vertical_reference_ms: z.reference_ms.unwrap_or_default(),
            vertical_msl_m: z.msl_m.unwrap_or_default(),
            vertical_up_m: z.up_m.unwrap_or_default(),
            vertical_error_m: z.error_m.unwrap_or_default(),
            ..Self::default()
        };
        if let Some(local) = d.local {
            out.has_local = 1;
            out.local_measured_ms = local.measured_ms;
            out.local_reference_ms = local.reference_ms;
            out.local_east_m = local.east_m;
            out.local_north_m = local.north_m;
            out.local_error_m = local.error_m;
        }
        out
    }
}

/// Converts a straight, bounded displacement to a complete v2 motion event.
///
/// # Safety
/// A non-null out must be aligned and writable for one v2 event.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_travel_event(
    measured_ms: u64,
    received_ms: u64,
    distance_m: f64,
    heading_deg: f64,
    distance_error_m: f64,
    heading_error_deg: f64,
    out: *mut HpV2Event,
) -> u32 {
    if out.is_null() {
        return HP_NULL;
    }
    // SAFETY: The output is writable even on conversion failure.
    unsafe { out.write(HpV2Event::default()) };
    boundary(|| {
        let Some(Sample::Motion {
            east_m,
            north_m,
            error_m,
        }) = hybrid_positioning::travel(
            distance_m,
            heading_deg,
            distance_error_m,
            heading_error_deg,
        )
        else {
            return super::HP_INVALID_EVENT;
        };
        // SAFETY: The output is writable and disjoint from scalar inputs.
        unsafe {
            out.write(HpV2Event {
                measured_ms,
                received_ms,
                east_m,
                north_m,
                error_m,
                kind: super::HP_MOTION,
                source: Source::Inertial.code(),
                ..HpV2Event::default()
            });
        }
        HP_OK
    })
}

/// Writes the complete v2 defaults, including reserved fields.
///
/// # Safety
/// A non-null out must be aligned and writable for one v2 configuration.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_default_config(out: *mut HpV2Config) -> u32 {
    if out.is_null() {
        return HP_NULL;
    }
    boundary(|| {
        // SAFETY: Output storage is writable, possibly uninitialized.
        unsafe { out.write(HpV2Config::default()) };
        HP_OK
    })
}

/// Starts a new XYZ session with the supplied policy, or defaults for null.
///
/// # Safety
/// Non-null pointers must be aligned and disjoint. Config must be initialized
/// and readable, and out must be writable throughout the call.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_create(config: *const HpV2Config, out: *mut *mut HpEngine) -> u32 {
    // SAFETY: Forward the caller's pointer guarantees to the shared boundary.
    unsafe { create(config, out, |c| c.copied().unwrap_or_default().build(None)) }
}

/// Create a session that requires two consistent fixes after loss of continuity.
///
/// # Safety
/// Same pointer requirements as [hp_v2_create].
#[no_mangle]
pub unsafe extern "C" fn hp_v2_create_guarded(
    config: *const HpV2Config,
    max_speed_mps: f64,
    max_interval_ms: u64,
    out: *mut *mut HpEngine,
) -> u32 {
    let guard = Confirmation {
        max_speed_mps,
        max_interval_ms,
    };
    // SAFETY: The caller supplies the same pointer guarantees as hp_v2_create.
    unsafe {
        create(config, out, |c| {
            c.copied().unwrap_or_default().build(Some(guard))
        })
    }
}

/// Applies one v2 event. Check the status before reading either axis.
///
/// # Safety
/// Supply a live, exclusively held library handle. Non-null pointers must be
/// aligned and disjoint, event initialized and readable, and out writable.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_push(
    engine: *mut HpEngine,
    event: *const HpV2Event,
    out: *mut HpV2Decision,
) -> u32 {
    // SAFETY: The caller satisfies the shared push contract.
    unsafe {
        push(engine, event, out, |engine, mode, event| {
            let mode = mode?;
            let (input, meta) = event.decode()?;
            Some(HpV2Decision::encode(engine.push_with(input, meta), mode))
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HpV2Xyz {
    pub has_xyz: u32,
    pub reserved: u32,
    pub x_m: f64,
    pub y_m: f64,
    pub z_m: f64,
    pub reference_ms: u64,
    pub horizontal_ms: u64,
    pub vertical_ms: u64,
}

/// Extracts the same optional local tuple as Decision::xyz without retaining a handle.
///
/// # Safety
/// Non-null pointers must be aligned and disjoint. Supply a readable v2 decision
/// produced by a successful push and writable output storage.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_get_xyz(decision: *const HpV2Decision, out: *mut HpV2Xyz) -> u32 {
    if out.is_null() {
        return HP_NULL;
    }
    // SAFETY: The output is writable even when decision is null.
    unsafe { out.write(HpV2Xyz::default()) };
    // SAFETY: The caller supplies a readable decision or null.
    let Some(d) = (unsafe { decision.as_ref() }) else {
        return HP_NULL;
    };
    if d.has_local == 1
        && d.synchronized == 1
        && d.has_vertical_reference_ms == 1
        && d.local_reference_ms == d.vertical_reference_ms
        && d.has_vertical_measured_ms == 1
        && d.has_vertical_up == 1
    {
        let xyz = HpV2Xyz {
            has_xyz: 1,
            reserved: 0,
            x_m: d.local_east_m,
            y_m: d.local_north_m,
            z_m: d.vertical_up_m,
            reference_ms: d.local_reference_ms,
            horizontal_ms: d.local_measured_ms,
            vertical_ms: d.vertical_measured_ms,
        };
        // SAFETY: The output is disjoint from the decision.
        unsafe { out.write(xyz) };
    }
    HP_OK
}

/// Consumes a live library handle once. Null is allowed.
///
/// # Safety
/// A non-null handle must be exclusively owned, created by this library
/// and never used again after this call.
#[no_mangle]
pub unsafe extern "C" fn hp_v2_destroy(engine: *mut HpEngine) -> u32 {
    // SAFETY: Both versions transfer the same opaque allocation.
    unsafe { hp_v1_destroy(engine) }
}
