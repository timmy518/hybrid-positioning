//! Version 1 of the C interface declared in include/hybrid_positioning.h.
#![deny(unsafe_op_in_unsafe_fn)]

use hybrid_positioning::{Config, Decision, Engine, Event, Sample};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

pub const HP_OK: u32 = 0;
pub const HP_NULL: u32 = 1;
pub const HP_INVALID_CONFIG: u32 = 2;
pub const HP_INVALID_EVENT: u32 = 3;
pub const HP_INTERNAL: u32 = 4;

pub const HP_FIX: u32 = 1;
pub const HP_MOTION: u32 = 2;
pub const HP_PRESSURE: u32 = 3;
pub const HP_TICK: u32 = 4;
pub const HP_RESET: u32 = 5;
pub const HP_REVOKE: u32 = 6;
pub const HP_GRANT: u32 = 7;
pub const HP_CONFLICT: u32 = 8;

/// Only a pointer to this private representation crosses the ABI.
pub struct HpEngine(Option<Engine>);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct HpConfig {
    pub max_age_ms: u64,
    pub max_gap_ms: u64,
    pub max_error_m: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HpEvent {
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
}

impl HpEvent {
    fn decode(self) -> Option<Event> {
        let sample = match self.kind {
            // Unused fields must never prevent withdrawal of permission.
            HP_REVOKE => Sample::Revoke,
            _ if self.has_msl > 1 || (self.has_msl == 1 && self.kind != HP_FIX) => return None,
            HP_FIX => Sample::Fix {
                latitude_deg: self.latitude_deg,
                longitude_deg: self.longitude_deg,
                horizontal_error_m: self.horizontal_error_m,
                msl_m: (self.has_msl == 1).then_some(self.msl_m),
            },
            HP_MOTION => Sample::Motion {
                east_m: self.east_m,
                north_m: self.north_m,
                error_m: self.error_m,
            },
            HP_PRESSURE => Sample::Pressure {
                pressure_pa: self.pressure_pa,
            },
            HP_TICK => Sample::Tick,
            HP_RESET => Sample::Reset,
            HP_GRANT => Sample::Grant,
            HP_CONFLICT => Sample::Conflict,
            _ => return None,
        };
        Some(Event {
            measured_ms: self.measured_ms,
            received_ms: self.received_ms,
            sample,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HpDecision {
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
}

impl From<Decision> for HpDecision {
    fn from(value: Decision) -> Self {
        let mut out = Self {
            state: value.state.code(),
            reason: value.reason.code(),
            ..Self::default()
        };
        if let Some(position) = value.position {
            out.has_position = 1;
            out.measured_ms = position.measured_ms;
            out.fix_ms = position.fix_ms;
            out.latitude_deg = position.latitude_deg;
            out.longitude_deg = position.longitude_deg;
            out.horizontal_error_m = position.horizontal_error_m;
            if let Some(msl) = position.msl_m {
                out.has_msl = 1;
                out.msl_m = msl;
            }
        }
        if let Some(relative) = value.relative {
            out.has_relative = 1;
            out.relative_ms = relative.measured_ms;
            out.east_m = relative.east_m;
            out.north_m = relative.north_m;
            out.error_m = relative.error_m;
        }
        if let Some(height) = value.relative_height {
            out.has_relative_height = 1;
            out.relative_height_m = height.change_m;
            out.relative_height_ms = height.measured_ms;
            out.pressure_reference_ms = height.reference_ms;
        }
        out
    }
}

fn boundary(call: impl FnOnce() -> u32) -> u32 {
    match catch_unwind(AssertUnwindSafe(call)) {
        Ok(status) => status,
        Err(payload) => {
            // An arbitrary panic payload could panic again in its destructor.
            std::mem::forget(payload);
            HP_INTERNAL
        }
    }
}

#[no_mangle]
pub extern "C" fn hp_abi_version() -> u32 {
    1
}

/// Creates an enabled engine. Null config selects the engine defaults.
///
/// # Safety
/// Non-null pointers must be aligned and disjoint. Config must be readable
/// and initialized, and out must be writable for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn hp_v1_create(config: *const HpConfig, out: *mut *mut HpEngine) -> u32 {
    if out.is_null() {
        return HP_NULL;
    }
    // SAFETY: The caller supplies writable output storage, possibly uninitialized.
    unsafe { out.write(ptr::null_mut()) };
    boundary(|| {
        // SAFETY: A non-null config points to initialized caller-owned data.
        let config = match unsafe { config.as_ref() } {
            None => Config::default(),
            Some(c) => Config {
                max_age_ms: c.max_age_ms,
                max_gap_ms: c.max_gap_ms,
                max_error_m: c.max_error_m,
            },
        };
        let Ok(engine) = Engine::new(config) else {
            return HP_INVALID_CONFIG;
        };
        let handle = Box::into_raw(Box::new(HpEngine(Some(engine))));
        // SAFETY: Transfer ownership through the same validated output slot.
        unsafe { out.write(handle) };
        HP_OK
    })
}

/// Processes one event. A successful call may still return a rejection decision.
///
/// # Safety
/// Non-null pointers must be aligned and disjoint. The handle must be live,
/// created by this library and exclusively held. The event must be fully
/// initialized and readable, and out must be writable throughout the call.
#[no_mangle]
pub unsafe extern "C" fn hp_v1_push(
    engine: *mut HpEngine,
    event: *const HpEvent,
    out: *mut HpDecision,
) -> u32 {
    if out.is_null() {
        return HP_NULL;
    }
    // SAFETY: The output slot is writable and separate from the inputs.
    unsafe { out.write(HpDecision::default()) };
    if engine.is_null() || event.is_null() {
        return HP_NULL;
    }
    boundary(|| {
        // SAFETY: The event is initialized and readable by contract.
        let Some(event) = unsafe { event.read() }.decode() else {
            return HP_INVALID_EVENT;
        };
        // SAFETY: The caller grants exclusive use of this live handle.
        let slot = unsafe { &mut (*engine).0 };
        // Leave the handle empty if push unwinds. Never reuse partial state.
        let Some(mut engine) = slot.take() else {
            return HP_INTERNAL;
        };
        let decision = HpDecision::from(engine.push(event));
        *slot = Some(engine);
        // SAFETY: Publish a complete decision into the caller's output slot.
        unsafe { out.write(decision) };
        HP_OK
    })
}

/// Releases the engine. Null is allowed.
///
/// # Safety
/// A non-null pointer must come from a successful hp_v1_create in this library,
/// have no concurrent users and never be used again, even on error.
#[no_mangle]
pub unsafe extern "C" fn hp_v1_destroy(engine: *mut HpEngine) -> u32 {
    boundary(|| {
        if !engine.is_null() {
            // SAFETY: Reclaim the unique allocation transferred by hp_v1_create.
            unsafe { drop(Box::from_raw(engine)) };
        }
        HP_OK
    })
}
