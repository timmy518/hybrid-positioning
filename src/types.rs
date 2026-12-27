use std::fmt;

/// Policy limits for a single device. All limits are inclusive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// Delivery delay allowed for a measurement, and maximum age of a displayed sample.
    pub max_age_ms: u64,
    /// Maximum interval from a verified fix for projecting subsequent motion.
    /// Zero disables gap bridging.
    pub max_gap_ms: u64,
    /// Maximum allowed horizontal error for an absolute or estimated position, in meters.
    pub max_error_m: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_age_ms: 5_000,
            max_gap_ms: 30_000,
            max_error_m: 50.0,
        }
    }
}

/// The requested maximum horizontal error is non-finite or not positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigError;

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("max_error_m must be finite and positive")
    }
}

impl std::error::Error for ConfigError {}

/// A timestamped observation or control action. Use one monotonic time base in a session.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Event {
    /// Time of the observation, in milliseconds.
    pub measured_ms: u64,
    /// Time at which the caller received the observation, in milliseconds.
    pub received_ms: u64,
    /// The observed value or control action.
    pub sample: Sample,
}

/// Normalized input. The caller verifies provenance, permissions and units.
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Sample {
    /// A verified independent fix, with explicit horizontal accuracy.
    Fix {
        /// WGS84 latitude, in degrees from -90 through 90.
        latitude_deg: f64,
        /// WGS84 longitude, in degrees from -180 through 180.
        longitude_deg: f64,
        /// Nonnegative horizontal error in meters. Supply a common confidence convention.
        horizontal_error_m: f64,
        /// Optional height above mean sea level in meters, already datum-corrected.
        msl_m: Option<f64>,
    },
    /// Displacement since the previous accepted horizontal observation.
    /// The caller must supply a complete increment, including any time between updates.
    Motion {
        /// Signed eastward displacement in meters.
        east_m: f64,
        /// Signed northward displacement in meters.
        north_m: f64,
        /// Nonnegative incremental error bound in meters.
        error_m: f64,
    },
    /// Barometric observation for relative height only.
    Pressure {
        /// Atmospheric pressure in pascals. Multiply readings in hPa by 100.
        pressure_pa: f64,
    },
    /// Advance time without a sensor update.
    Tick,
    /// Discard the previous segment, for example after long-distance travel.
    Reset,
    /// Withdraw permission immediately, discarding all position and pressure state.
    Revoke,
    /// Restore permission, without restoring previously held observations.
    Grant,
    /// Signal conflicting horizontal evidence. Require a new verified fix.
    Conflict,
}

/// An absolute or projected horizontal estimate. Check its state before use.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Position {
    /// WGS84 latitude in degrees.
    pub latitude_deg: f64,
    /// WGS84 longitude in degrees.
    pub longitude_deg: f64,
    /// Input horizontal error plus propagated movement errors, in meters.
    pub horizontal_error_m: f64,
    /// Mean sea level height, available only at an explicit fix.
    pub msl_m: Option<f64>,
    /// Measurement time of the last accepted horizontal update, in milliseconds.
    pub measured_ms: u64,
    /// Measurement time of the verified fix behind this position, in milliseconds.
    pub fix_ms: u64,
}

/// Accumulated displacement in a local east/north frame. No global origin is implied.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Displacement {
    /// Net eastward displacement in meters.
    pub east_m: f64,
    /// Net northward displacement in meters.
    pub north_m: f64,
    /// Sum of supplied displacement error bounds, in meters.
    pub error_m: f64,
    /// Measurement time of the most recent accepted increment.
    pub measured_ms: u64,
}

/// A barometric height change, with the time of each contributing endpoint.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RelativeHeight {
    /// Estimated meters above the reference. A descent is negative.
    pub change_m: f64,
    /// Measurement time at which the segment's height was set to zero.
    pub reference_ms: u64,
    /// Measurement time of the most recent accepted pressure reading.
    pub measured_ms: u64,
}

/// A snapshot immediately after processing an input. A rejected input can leave a
/// previous, still-valid estimate visible with its original measurement timestamp.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Decision {
    /// Current horizontal state.
    pub state: State,
    /// Outcome of this input or expiration. This is separate from the state.
    pub reason: Reason,
    /// Only populated for confirmed and estimated states.
    pub position: Option<Position>,
    /// Displacement when only local motion is available.
    pub relative: Option<Displacement>,
    /// Height change relative to the first pressure reading of the segment.
    pub relative_height: Option<RelativeHeight>,
}

// One mapping supplies both the C numbers and the replay names. Never renumber a value.
macro_rules! tags {
    ($(#[$meta:meta])* $name:ident { $($(#[$item:meta])* $value:ident = $n:literal => $wire:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Copy, Clone, Eq, PartialEq)]
        #[repr(u32)]
        pub enum $name { $( $(#[$item])* $value = $n, )+ }
        impl $name {
            /// Numeric tag used by the C interface.
            pub const fn code(self) -> u32 { self as u32 }
            /// Stable name used by line-oriented replay output.
            pub const fn as_str(self) -> &'static str {
                match self { $( Self::$value => $wire, )+ }
            }
        }
    };
}

tags! {
    /// Horizontal output classification. Relative height is independent.
    State {
        /// No current horizontal evidence.
        Unknown = 0 => "unknown",
        /// A current verified observation.
        Confirmed = 1 => "confirmed",
        /// Motion projected from a recent verified fix.
        Estimated = 2 => "estimated",
        /// Motion without a usable absolute anchor.
        Relative = 3 => "relative",
        /// Conflicting horizontal signals.
        Held = 4 => "held",
        /// Processing permission was withdrawn.
        Disabled = 5 => "disabled",
    }
}

tags! {
    /// Machine-readable outcome of the most recent event.
    Reason {
        /// The input lacks a usable absolute anchor.
        NoAnchor = 0 => "no_anchor",
        /// A verified fix was accepted.
        Fix = 1 => "fix",
        /// Motion was projected.
        Motion = 2 => "motion",
        /// A pressure reading was accepted.
        Pressure = 3 => "pressure",
        /// The clock advanced.
        Tick = 4 => "tick",
        /// A new travel segment started.
        Reset = 5 => "reset",
        /// All stored observations were discarded on withdrawal.
        Revoked = 6 => "revoked",
        /// Processing was authorized.
        Granted = 7 => "granted",
        /// Horizontal evidence conflicts.
        Conflict = 8 => "conflict",
        /// A sample arrived too late or the last displayed sample expired.
        Stale = 9 => "stale",
        /// The input would turn receipt or measurement time backwards.
        OutOfOrder = 10 => "out_of_order",
        /// The observation has invalid values or cannot be represented.
        Invalid = 11 => "invalid",
        /// The deadline to bridge from the last fix passed.
        GapExceeded = 12 => "gap_exceeded",
        /// The horizontal error budget was exceeded.
        ErrorExceeded = 13 => "error_exceeded",
        /// New observations are blocked until permission is granted.
        Disabled = 14 => "disabled",
        /// Measurement time exceeds receipt time.
        Future = 15 => "future",
        /// The stream already accepted an observation at this measurement time.
        Duplicate = 16 => "duplicate",
        /// The observation is from before a session boundary.
        BeforeReset = 17 => "before_reset",
    }
}
