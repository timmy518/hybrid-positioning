//! Offline, per-device positioning with explicit time, provenance and loss of evidence.
//!
//! Feed one session with monotonic millisecond timestamps in delivery order.
//! A fix comes from a source permitted by the selected [Mode]. The caller
//! verifies its provenance and supplies complete motion increments in meters.
//! [Decision::xyz] joins east, north and up only when their measurement times
//! and reference frames agree. [Vertical] remains available separately. The library
//! never reads the clock, queries a network or accesses a device sensor.
//!
//! ```
//! use hybrid_positioning::{Engine, Event, Sample, State};
//!
//! let mut engine = Engine::default();
//! let observed = engine.push(Event {
//!     measured_ms: 10, received_ms: 12,
//!     sample: Sample::Fix {
//!         latitude_deg: 0.0, longitude_deg: 0.0,
//!         horizontal_error_m: 4.0, msl_m: None,
//!     },
//! });
//! assert_eq!(observed.state, State::Confirmed);
//! let gone = engine.push(Event { measured_ms: 20, received_ms: 20, sample: Sample::Revoke });
//! assert!(gone.position.is_none());
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod confirmation;
mod engine;
mod geo;
mod motion;
mod types;
mod vertical;

pub use confirmation::Confirmation;
pub use engine::Engine;
pub use geo::{offset_wgs84, relative_height_m};
pub use motion::{steps, travel};
pub use types::*;

/// Version of the positioning core that produced a decision.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
