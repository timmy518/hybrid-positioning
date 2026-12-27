use hp_ffi::*;
use hybrid_positioning::{Reason, State};
use std::ptr;

#[test]
fn host_layout_matches_the_v1_header() {
    use std::mem::{offset_of, size_of};
    assert_eq!(size_of::<HpConfig>(), 24);
    assert_eq!(size_of::<HpEvent>(), 88);
    assert_eq!(size_of::<HpDecision>(), 128);
    assert_eq!(offset_of!(HpEvent, measured_ms), 8);
    assert_eq!(offset_of!(HpEvent, pressure_pa), 80);
    assert_eq!(offset_of!(HpDecision, measured_ms), 24);
    assert_eq!(offset_of!(HpDecision, latitude_deg), 64);
    assert_eq!(offset_of!(HpDecision, relative_height_m), 120);
}

struct Session(*mut HpEngine);

impl Session {
    fn new(config: Option<&HpConfig>) -> Self {
        let mut handle = ptr::null_mut();
        let config = config.map_or(ptr::null(), ptr::from_ref);
        // SAFETY: The config, if supplied, and output slot are valid and disjoint.
        let status = unsafe { hp_v1_create(config, &mut handle) };
        assert_eq!(status, HP_OK);
        assert!(!handle.is_null());
        Self(handle)
    }

    fn push(&mut self, event: HpEvent, out: &mut HpDecision) {
        // SAFETY: Exclusive handle access with disjoint input and output.
        assert_eq!(unsafe { hp_v1_push(self.0, &event, out) }, HP_OK);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: Session owns the only live handle and drops it exactly once.
        assert_eq!(unsafe { hp_v1_destroy(self.0) }, HP_OK);
    }
}

fn event(kind: u32, time: u64) -> HpEvent {
    HpEvent {
        kind,
        measured_ms: time,
        received_ms: time,
        ..HpEvent::default()
    }
}

fn fix(time: u64) -> HpEvent {
    HpEvent {
        horizontal_error_m: 4.0,
        has_msl: 1,
        msl_m: 7.0,
        ..event(HP_FIX, time)
    }
}

fn empty(state: State, reason: Reason) -> HpDecision {
    HpDecision {
        state: state.code(),
        reason: reason.code(),
        ..HpDecision::default()
    }
}

#[test]
fn version_nulls_and_invalid_config() {
    assert_eq!(hp_abi_version(), 1);
    let mut session = Session::new(None);
    let invalid = HpConfig {
        max_age_ms: 5000,
        max_gap_ms: 30000,
        max_error_m: f64::NAN,
    };
    let mut slot = session.0;
    let mut out = HpDecision::default();
    session.push(fix(1), &mut out);

    // SAFETY: Every non-null pointer refers to live, disjoint storage.
    unsafe {
        assert_eq!(hp_v1_create(ptr::null(), ptr::null_mut()), HP_NULL);
        assert_eq!(hp_v1_create(&invalid, &mut slot), HP_INVALID_CONFIG);
        assert!(slot.is_null());
        assert_eq!(hp_v1_destroy(ptr::null_mut()), HP_OK);
        assert_eq!(hp_v1_push(ptr::null_mut(), &fix(2), &mut out), HP_NULL);
        assert_eq!(out, HpDecision::default());
        assert_eq!(hp_v1_push(session.0, ptr::null(), &mut out), HP_NULL);
        assert_eq!(
            hp_v1_push(session.0, &event(HP_RESET, 2), ptr::null_mut()),
            HP_NULL
        );
    }
    session.push(event(HP_TICK, 3), &mut out);
    assert_eq!(out.has_position, 1);
    assert_eq!(out.measured_ms, 1);
}

#[test]
fn malformed_events_clear_output_without_advancing_the_engine() {
    let mut session = Session::new(None);
    let mut out = HpDecision::default();
    session.push(fix(10), &mut out);
    let valid = out;
    for bad in [
        event(u32::MAX, 30),
        HpEvent {
            has_msl: 2,
            ..fix(30)
        },
        HpEvent {
            has_msl: 1,
            ..event(HP_MOTION, 30)
        },
    ] {
        out = valid;
        // SAFETY: Only the tag or flag is malformed. All pointers are valid.
        let status = unsafe { hp_v1_push(session.0, &bad, &mut out) };
        assert_eq!(status, HP_INVALID_EVENT);
        assert_eq!(out, HpDecision::default());
    }
    session.push(event(HP_TICK, 20), &mut out);
    assert_eq!(out.reason, Reason::Tick.code());
    assert_eq!(out.measured_ms, 10);
}

#[test]
fn numeric_rejections_are_decisions_and_custom_limits_apply() {
    let mut session = Session::new(Some(&HpConfig {
        max_age_ms: 5000,
        max_gap_ms: 30000,
        max_error_m: 2.0,
    }));
    let mut out = HpDecision::default();
    session.push(
        HpEvent {
            latitude_deg: f64::NAN,
            ..fix(1)
        },
        &mut out,
    );
    assert_eq!(out.reason, Reason::Invalid.code());
    session.push(fix(2), &mut out);
    assert_eq!(out.reason, Reason::ErrorExceeded.code());
    assert_eq!(out.has_position, 0);
}

#[test]
fn suppression_clears_reused_storage_and_grant_does_not_restore_data() {
    let mut session = Session::new(None);
    let mut out = HpDecision::default();
    session.push(fix(10), &mut out);
    assert_eq!((out.has_position, out.has_msl, out.msl_m), (1, 1, 7.0));
    session.push(event(HP_CONFLICT, 20), &mut out);
    assert_eq!(out, empty(State::Held, Reason::Conflict));
    session.push(fix(30), &mut out);
    assert_eq!(out.state, State::Confirmed.code());
    session.push(
        HpEvent {
            pressure_pa: 101325.0,
            ..event(HP_PRESSURE, 40)
        },
        &mut out,
    );
    assert_eq!((out.has_relative_height, out.relative_height_m), (1, 0.0));
    // Withdrawal takes precedence over an invalid flag, reversed receipt time
    // and a measurement timestamp in the future.
    session.push(
        HpEvent {
            has_msl: u32::MAX,
            received_ms: 1,
            ..event(HP_REVOKE, 50)
        },
        &mut out,
    );
    assert_eq!(out, empty(State::Disabled, Reason::Revoked));
    session.push(fix(60), &mut out);
    assert_eq!(out, empty(State::Disabled, Reason::Disabled));
    session.push(event(HP_GRANT, 70), &mut out);
    assert_eq!(out, empty(State::Unknown, Reason::Granted));
    session.push(
        HpEvent {
            east_m: 2.0,
            north_m: -1.0,
            error_m: 0.5,
            ..event(HP_MOTION, 80)
        },
        &mut out,
    );
    assert_eq!(out.state, State::Relative.code());
    assert_eq!(
        (out.has_position, out.has_relative, out.has_relative_height),
        (0, 1, 0)
    );
    assert_eq!((out.east_m, out.north_m, out.error_m), (2.0, -1.0, 0.5));
    session.push(event(HP_RESET, 90), &mut out);
    assert_eq!(out, empty(State::Unknown, Reason::Reset));
}

#[test]
fn v1_keeps_only_the_original_fix_height_and_rejects_v2_kinds() {
    let mut session = Session::new(None);
    let mut out = HpDecision::default();
    session.push(fix(1000), &mut out);
    for (time, pressure_pa) in [(1000, 100000.0), (1100, 99964.0)] {
        session.push(
            HpEvent {
                pressure_pa,
                ..event(HP_PRESSURE, time)
            },
            &mut out,
        );
        assert_eq!((out.has_msl, out.msl_m), (1, 7.0));
    }
    assert!(out.relative_height_m > 3.0);
    session.push(event(HP_MOTION, 1100), &mut out);
    assert_eq!((out.has_msl, out.msl_m), (0, 0.0));
    assert_eq!(out.has_relative_height, 1);
    for kind in [HP_ALTITUDE, HP_CLIMB, HP_CANDIDATE, HP_VERTICAL_CONFLICT] {
        // SAFETY: A v1 buffer with a disallowed tag and a unique, live handle.
        let status = unsafe { hp_v1_push(session.0, &event(kind, 1200), &mut out) };
        assert_eq!(status, HP_INVALID_EVENT);
        assert_eq!(out, HpDecision::default());
    }
}

#[test]
fn v1_pressure_ordering_errors_precede_numeric_rejection() {
    let mut session = Session::new(None);
    let mut out = HpDecision::default();
    session.push(
        HpEvent {
            pressure_pa: 100000.0,
            ..event(HP_PRESSURE, 10)
        },
        &mut out,
    );
    for (time, reason) in [
        (9, Reason::OutOfOrder),
        (10, Reason::Duplicate),
        (11, Reason::Invalid),
    ] {
        session.push(
            HpEvent {
                received_ms: 11,
                pressure_pa: 0.0,
                ..event(HP_PRESSURE, time)
            },
            &mut out,
        );
        assert_eq!(out.reason, reason.code());
        assert_eq!(out.relative_height_ms, 10);
    }
}
