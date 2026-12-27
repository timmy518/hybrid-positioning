//! A browser gets one independent, bounded stream per WebAssembly instance.
//! No imports, raw host pointers or filesystem calls. See docs/viewer.md.
#![cfg(target_arch = "wasm32")]

use hp_replay::{Stream, MAX_LINE_BYTES};
use hybrid_positioning::{Config, Confirmation, Mode, Policy};
use std::cell::RefCell;

struct Session {
    buffer: Box<[u8]>,
    stream: Option<Stream>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::new(Session {
        buffer: vec![0; MAX_LINE_BYTES].into_boxed_slice(),
        stream: None,
    });
}

// The host writes one line here and reads the returned number of bytes back
// from the same location. The box never moves or resizes during the session.
#[no_mangle]
pub extern "C" fn hp_buffer() -> *mut u8 {
    SESSION.with(|cell| cell.borrow_mut().buffer.as_mut_ptr())
}

#[no_mangle]
pub extern "C" fn hp_begin(mode: u32, speed_mps: f64) -> u32 {
    SESSION.with(|cell| {
        let mut session = cell.borrow_mut();
        session.stream = None;
        session.buffer.fill(0);
        let Ok(mode) = Mode::try_from(mode) else {
            return 0;
        };
        let policy = Policy {
            mode,
            ..Policy::default()
        };
        let check = (speed_mps != 0.0).then_some(Confirmation {
            max_speed_mps: speed_mps,
            max_interval_ms: 5000,
        });
        session.stream = Stream::new(Config::default(), policy, None, check).ok();
        u32::from(session.stream.is_some())
    })
}

#[no_mangle]
pub extern "C" fn hp_line(len: usize) -> usize {
    SESSION.with(|cell| {
        let mut session = cell.borrow_mut();
        let Session { buffer, stream } = &mut *session;
        let result = buffer
            .get(..len)
            .and_then(|input| stream.as_mut()?.push_line(input).ok())
            .filter(|s| s.len() <= buffer.len());
        if let Some(output) = result {
            buffer[..output.len()].copy_from_slice(output.as_bytes());
            if output.len() < len {
                buffer[output.len()..len].fill(0);
            }
            output.len()
        } else {
            *stream = None;
            buffer.fill(0);
            0
        }
    })
}

#[no_mangle]
pub extern "C" fn hp_end() {
    SESSION.with(|cell| {
        let mut session = cell.borrow_mut();
        session.stream = None;
        session.buffer.fill(0);
    });
}
