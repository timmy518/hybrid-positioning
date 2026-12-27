use hp_ffi::*;
use hybrid_positioning::{Mode, Reason, Source, State};
use std::mem::{offset_of, size_of, MaybeUninit};
use std::ptr;

struct Session(*mut HpEngine);

impl Session {
    fn new(config: Option<&HpV2Config>) -> Self {
        let mut handle = ptr::null_mut();
        let config = config.map_or(ptr::null(), ptr::from_ref);
        // SAFETY: Disjoint config (or null) and writable output.
        assert_eq!(unsafe { hp_v2_create(config, &mut handle) }, HP_OK);
        assert!(!handle.is_null());
        Self(handle)
    }

    fn push(&mut self, event: HpV2Event) -> HpV2Decision {
        let mut out = HpV2Decision::default();
        // SAFETY: Exclusive session with disjoint input and output.
        assert_eq!(unsafe { hp_v2_push(self.0, &event, &mut out) }, HP_OK);
        out
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: Only Session owns this allocation.
        assert_eq!(unsafe { hp_v2_destroy(self.0) }, HP_OK);
    }
}

fn event(kind: u32, time: u64) -> HpV2Event {
    HpV2Event {
        kind,
        measured_ms: time,
        received_ms: time,
        ..HpV2Event::default()
    }
}

fn fix(time: u64) -> HpV2Event {
    HpV2Event {
        has_msl: 1,
        has_vertical_error: 1,
        msl_m: 5.0,
        vertical_error_m: 1.5,
        horizontal_error_m: 2.0,
        ..event(HP_FIX, time)
    }
}

#[test]
fn layout_and_defaults_match_the_header() {
    assert_eq!(hp_abi_version(), 1);
    assert_eq!(size_of::<HpV2Config>(), 64);
    assert_eq!(size_of::<HpV2Event>(), 128);
    assert_eq!(size_of::<HpV2Decision>(), 272);
    assert_eq!(size_of::<HpV2Xyz>(), 56);
    assert_eq!(offset_of!(HpV2Config, mode), 56);
    assert_eq!(offset_of!(HpV2Event, source), 88);
    assert_eq!(offset_of!(HpV2Event, up_m), 120);
    assert_eq!(offset_of!(HpV2Decision, mode), 128);
    assert_eq!(offset_of!(HpV2Decision, local_measured_ms), 192);
    assert_eq!(offset_of!(HpV2Decision, vertical_error_m), 264);
    let mut out = MaybeUninit::uninit();
    // SAFETY: The entire config is written before it is read.
    let defaults = unsafe {
        assert_eq!(hp_v2_default_config(out.as_mut_ptr()), HP_OK);
        out.assume_init()
    };
    assert_eq!(
        defaults,
        HpV2Config {
            max_age_ms: 5000,
            max_gap_ms: 30000,
            max_error_m: 50.0,
            max_vertical_age_ms: 5000,
            max_vertical_gap_ms: 30000,
            max_vertical_error_m: 25.0,
            sync_ms: 250,
            mode: 0,
            reserved: 0,
        }
    );
    assert_eq!(
        Session::new(None).push(fix(1)),
        Session::new(Some(&defaults)).push(fix(1))
    );
}

#[test]
fn required_pointers_take_precedence_and_bad_configs_clear_the_handle() {
    let mut session = Session::new(None);
    let mut out = session.push(fix(1));
    let revoke = event(HP_REVOKE, 2);
    // SAFETY: All non-null arguments are valid and disjoint for each call.
    unsafe {
        assert_eq!(hp_v2_default_config(ptr::null_mut()), HP_NULL);
        assert_eq!(hp_v2_destroy(ptr::null_mut()), HP_OK);
        assert_eq!(
            hp_v2_push(ptr::null_mut(), &HpV2Event::default(), &mut out),
            HP_NULL
        );
        assert_eq!(out, HpV2Decision::default());
        assert_eq!(hp_v2_push(session.0, &revoke, ptr::null_mut()), HP_NULL);
        assert_eq!(hp_v2_push(session.0, ptr::null(), &mut out), HP_NULL);
        let c = HpV2Config::default();
        for config in [
            HpV2Config { mode: 3, ..c },
            HpV2Config { reserved: 1, ..c },
            HpV2Config {
                max_error_m: 0.0,
                ..c
            },
            HpV2Config {
                max_vertical_error_m: f64::NAN,
                ..c
            },
            HpV2Config {
                max_vertical_error_m: -1.0,
                ..c
            },
        ] {
            let mut slot = session.0;
            assert_eq!(hp_v2_create(&config, ptr::null_mut()), HP_NULL);
            assert_eq!(hp_v2_create(&config, &mut slot), HP_INVALID_CONFIG);
            assert!(slot.is_null());
        }
    }
    assert_eq!(session.push(event(HP_TICK, 3)).has_position, 1);
}

#[test]
fn bad_tags_and_inconsistent_flags_do_not_advance_the_clock() {
    let mut session = Session::new(None);
    let previous = session.push(fix(1));
    for input in [
        HpV2Event::default(),
        event(u32::MAX, 100),
        HpV2Event {
            source: u32::MAX,
            ..fix(100)
        },
        HpV2Event {
            has_msl: 2,
            ..fix(100)
        },
        HpV2Event {
            has_vertical_error: 2,
            ..fix(100)
        },
        HpV2Event {
            has_msl: 0,
            ..fix(100)
        },
        HpV2Event {
            has_pressure_error: 1,
            ..fix(100)
        },
        HpV2Event {
            has_pressure_error: 2,
            ..event(HP_PRESSURE, 100)
        },
        HpV2Event {
            has_msl: 1,
            ..event(HP_CLIMB, 100)
        },
        event(HP_ALTITUDE, 100),
    ] {
        let mut out = previous;
        // SAFETY: Valid buffers and a live engine. Only event contents are malformed.
        assert_eq!(
            unsafe { hp_v2_push(session.0, &input, &mut out) },
            HP_INVALID_EVENT
        );
        assert_eq!(out, HpV2Decision::default());
    }
    let out = session.push(event(HP_TICK, 2));
    assert_eq!((out.reason, out.has_position), (Reason::Tick.code(), 1));
    let out = session.push(HpV2Event {
        latitude_deg: f64::NAN,
        ..fix(3)
    });
    assert_eq!(out.reason, Reason::Invalid.code());
}

#[test]
fn revoke_overrides_bad_metadata_and_times_and_clears_both_axes() {
    let mut session = Session::new(None);
    let mut out = session.push(fix(100));
    assert_eq!((out.has_local, out.has_vertical_msl), (1, 1));
    let revoke = HpV2Event {
        source: u32::MAX,
        has_msl: 2,
        has_vertical_error: 3,
        has_pressure_error: 4,
        received_ms: 1,
        ..event(HP_REVOKE, u64::MAX)
    };
    // SAFETY: Reusing the previous result as writable output, disjoint from the input.
    assert_eq!(unsafe { hp_v2_push(session.0, &revoke, &mut out) }, HP_OK);
    assert_eq!(out.state, State::Disabled.code());
    assert_eq!(out.reason, Reason::Revoked.code());
    assert_eq!(out.vertical_state, State::Disabled.code());
    assert_eq!(
        out,
        HpV2Decision {
            state: out.state,
            reason: out.reason,
            vertical_state: out.vertical_state,
            vertical_reason: out.vertical_reason,
            ..HpV2Decision::default()
        }
    );
    let grant = session.push(event(HP_GRANT, 101));
    assert_eq!(
        (grant.has_position, grant.has_vertical_msl, grant.has_local),
        (0, 0, 0)
    );
}

#[test]
fn comparison_sources_are_isolated_by_mode() {
    for (mode, allowed) in [
        (Mode::Independent, Source::Satellite),
        (Mode::DeviceGnss, Source::DeviceGnss),
        (Mode::System, Source::System),
    ] {
        let mut session = Session::new(Some(&HpV2Config {
            mode: mode.code(),
            ..HpV2Config::default()
        }));
        let excluded = if mode == Mode::System {
            Source::DeviceGnss
        } else {
            Source::System
        };
        let rejected = session.push(HpV2Event {
            source: excluded.code(),
            ..fix(10)
        });
        assert_eq!(rejected.reason, Reason::SourceExcluded.code());
        assert_eq!((rejected.has_position, rejected.has_vertical_msl), (0, 0));
        let accepted = session.push(HpV2Event {
            source: allowed.code(),
            ..fix(11)
        });
        assert_eq!(accepted.mode, mode.code());
        assert_eq!((accepted.has_source, accepted.source), (1, allowed.code()));
        assert_eq!(
            (accepted.has_vertical_source, accepted.vertical_source),
            (1, allowed.code())
        );
    }
}

#[test]
fn timestamps_and_present_zeros_survive_without_an_absolute_position() {
    let mut session = Session::new(None);
    let d = session.push(HpV2Event {
        has_msl: 1,
        has_vertical_error: 1,
        ..event(HP_ALTITUDE, 0)
    });
    assert_eq!((d.has_position, d.has_msl, d.has_vertical_msl), (0, 0, 1));
    assert_eq!((d.has_vertical_error, d.vertical_error_m), (1, 0.0));
    assert_eq!((d.has_vertical_measured_ms, d.vertical_measured_ms), (1, 0));
    assert_eq!(
        (d.has_vertical_reference_ms, d.vertical_reference_ms),
        (1, 0)
    );
    assert_eq!((d.has_vertical_source, d.vertical_source), (1, 0));
    let d = session.push(HpV2Event {
        up_m: -2.0,
        error_m: 0.25,
        ..event(HP_CLIMB, 1)
    });
    assert_eq!((d.has_vertical_up, d.vertical_up_m), (1, -2.0));
    assert_eq!((d.vertical_msl_m, d.vertical_error_m), (-2.0, 0.25));
    let d = session.push(HpV2Event {
        area_id: u32::MAX,
        source: Source::Radio.code(),
        ..event(HP_CANDIDATE, 2)
    });
    assert_eq!(d.state, State::Candidate.code());
    assert_eq!((d.has_position, d.has_area_id, d.area_id), (0, 1, u32::MAX));
    let d = session.push(event(HP_VERTICAL_CONFLICT, 3));
    assert_eq!(
        (d.vertical_state, d.has_vertical_msl, d.has_area_id),
        (State::Held.code(), 0, 1)
    );
}

#[test]
fn time_alignment_and_expiration_are_independent() {
    let mut session = Session::new(Some(&HpV2Config {
        sync_ms: 1,
        max_vertical_age_ms: 3,
        ..HpV2Config::default()
    }));
    session.push(fix(10));
    let d = session.push(event(HP_MOTION, 11));
    assert_eq!((d.has_msl, d.synchronized), (1, 1));
    let d = session.push(event(HP_MOTION, 12));
    assert_eq!((d.has_msl, d.synchronized, d.has_vertical_msl), (0, 0, 1));
    assert_eq!((d.local_reference_ms, d.local_measured_ms), (10, 12));
    let d = session.push(event(HP_TICK, 14));
    assert_eq!(
        (d.has_position, d.has_vertical_msl, d.has_vertical_source),
        (1, 0, 0)
    );
}

#[test]
fn xyz_requires_a_common_origin_even_with_synchronized_readings() {
    let mut session = Session::new(None);
    let first = session.push(fix(100));
    let second = session.push(HpV2Event {
        has_msl: 1,
        msl_m: 6.0,
        ..event(HP_ALTITUDE, 101)
    });
    assert_eq!((second.synchronized, second.has_msl), (1, 1));
    assert_ne!(second.local_reference_ms, second.vertical_reference_ms);
    let mut point = HpV2Xyz::default();
    // SAFETY: Each non-null pointer refers to valid, disjoint storage.
    unsafe {
        assert_eq!(hp_v2_get_xyz(&first, &mut point), HP_OK);
        assert_eq!((point.has_xyz, point.reference_ms), (1, 100));
        assert_eq!(hp_v2_get_xyz(&second, &mut point), HP_OK);
        assert_eq!(point, HpV2Xyz::default());
        assert_eq!(hp_v2_get_xyz(&first, ptr::null_mut()), HP_NULL);
        assert_eq!(hp_v2_get_xyz(&first, &mut point), HP_OK);
        assert_eq!(hp_v2_get_xyz(ptr::null(), &mut point), HP_NULL);
        assert_eq!(point, HpV2Xyz::default());
    }
}

#[test]
fn version_mismatches_leave_the_handle_usable_by_its_owner() {
    let mut session = Session::new(None);
    let mut legacy = ptr::null_mut();
    let mut old = HpDecision::default();
    let mut current = session.push(fix(10));
    let tick = HpEvent {
        kind: HP_TICK,
        measured_ms: 100,
        received_ms: 100,
        ..HpEvent::default()
    };
    // SAFETY: Each call has correctly typed buffers and a live handle from this library.
    unsafe {
        assert_eq!(hp_v1_create(ptr::null(), &mut legacy), HP_OK);
        assert_eq!(hp_v1_push(session.0, &tick, &mut old), HP_INVALID_EVENT);
        assert_eq!(
            hp_v2_push(legacy, &fix(200), &mut current),
            HP_INVALID_EVENT
        );
        assert_eq!(current, HpV2Decision::default());
        assert_eq!(hp_v1_push(legacy, &tick, &mut old), HP_OK);
        assert_eq!(old.reason, Reason::Tick.code());
        assert_eq!(hp_v1_destroy(legacy), HP_OK);
    }
    assert_eq!(session.push(event(HP_TICK, 11)).reason, Reason::Tick.code());
}

#[test]
fn error_flags_and_vertical_limits_do_not_change_horizontal_validity() {
    let mut session = Session::new(Some(&HpV2Config {
        max_vertical_error_m: 1.0,
        max_vertical_gap_ms: 20,
        ..HpV2Config::default()
    }));
    let d = session.push(fix(10));
    assert_eq!((d.has_position, d.has_vertical_msl), (1, 0));
    assert_eq!(d.vertical_reason, Reason::ErrorExceeded.code());
    let d = session.push(HpV2Event {
        has_vertical_error: 0,
        vertical_error_m: f64::NAN,
        ..fix(11)
    });
    assert_eq!((d.has_vertical_msl, d.has_vertical_error), (1, 0));
    let pressure = HpV2Event {
        pressure_pa: 100000.0,
        pressure_error_pa: -1.0,
        ..event(HP_PRESSURE, 11)
    };
    assert_eq!(session.push(pressure).has_relative_height, 1);
    let invalid = session.push(HpV2Event {
        has_pressure_error: 1,
        measured_ms: 12,
        received_ms: 12,
        ..pressure
    });
    assert_eq!(invalid.reason, Reason::Invalid.code());
    assert_eq!(invalid.relative_height_ms, 11);
    let d = session.push(HpV2Event {
        measured_ms: 32,
        received_ms: 32,
        pressure_pa: 99964.0,
        ..pressure
    });
    assert_eq!(
        (d.has_position, d.has_vertical_msl, d.has_vertical_up),
        (1, 0, 1)
    );
    assert_eq!(d.vertical_reason, Reason::GapExceeded.code());
}
