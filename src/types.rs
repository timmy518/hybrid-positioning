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

/// An error limit or confirmation setting is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigError;

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("error limits must be finite and positive and confirmation requires a valid speed and interval")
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
    /// Independent mean sea level observation. Never pass ellipsoidal height here.
    Altitude {
        /// Height above mean sea level in meters.
        msl_m: f64,
    },
    /// Complete signed vertical displacement since the last accepted height.
    Climb {
        /// Meters, positive up.
        up_m: f64,
        /// Nonnegative incremental vertical error in meters.
        error_m: f64,
    },
    /// Hold vertical output until a new trusted height or reset.
    VerticalConflict,
    /// Replace the horizontal estimate with an approximate area, without coordinates.
    Candidate {
        /// Application-defined area identifier valid only within the current session.
        area_id: u32,
    },
    /// Pressure for relative height and propagation of a synchronized MSL anchor.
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
    /// Mean sea level height when both axes are fresh and time-aligned.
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
    /// Most recent accepted horizontal source when a result is visible.
    pub source: Option<Source>,
    /// East and north components even when absolute coordinates are available.
    pub local: Option<LocalPosition>,
    /// Independent vertical snapshot and its evidence.
    pub vertical: Vertical,
    /// Approximate area only in the candidate state.
    pub area_id: Option<u32>,
    /// Whether the displayed horizontal and vertical timestamps agree within policy.
    /// For relative XYZ also check that the two reference timestamps agree.
    pub synchronized: bool,
}

/// A co-timed local east/north/up displacement in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xyz {
    /// East relative to the local origin.
    pub x_m: f64,
    /// North relative to the local origin.
    pub y_m: f64,
    /// Up relative to the local origin.
    pub z_m: f64,
    /// Both axes use this common origin time.
    pub reference_ms: u64,
    /// Time of the horizontal observation.
    pub horizontal_ms: u64,
    /// Time of the vertical observation.
    pub vertical_ms: u64,
}

impl Decision {
    /// Join the latest components only when their clocks and origins agree.
    /// The host must supply motion increments in the same physical frame.
    pub fn xyz(&self) -> Option<Xyz> {
        let xy = self.local?;
        if !self.synchronized || xy.reference_ms != self.vertical.reference_ms? {
            return None;
        }
        Some(Xyz {
            x_m: xy.east_m,
            y_m: xy.north_m,
            z_m: self.vertical.up_m?,
            reference_ms: xy.reference_ms,
            horizontal_ms: xy.measured_ms,
            vertical_ms: self.vertical.measured_ms?,
        })
    }
}

// One mapping supplies both the C numbers and the replay names. Never renumber a value.
macro_rules! tags {
    ($(#[$meta:meta])* $name:ident { $($(#[$item:meta])* $value:ident = $n:literal => $wire:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Copy, Clone, Eq, PartialEq)]
        #[repr(u32)]
        pub enum $name { $( $(#[$item])* $value = $n, )+ }
        impl TryFrom<u32> for $name {
            type Error = ();
            fn try_from(n: u32) -> Result<Self, ()> {
                match n { $( $n => Ok(Self::$value), )+ _ => Err(()) }
            }
        }
        impl std::str::FromStr for $name {
            type Err = ();
            fn from_str(s: &str) -> Result<Self, ()> {
                match s { $( $wire => Ok(Self::$value), )+ _ => Err(()) }
            }
        }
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
        /// Area evidence only, without a publishable coordinate.
        Candidate = 6 => "candidate",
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
        /// A verified mean sea level observation was accepted.
        Altitude = 18 => "altitude",
        /// A signed height increment was accepted.
        Climb = 19 => "climb",
        /// This source is outside the selected comparison mode.
        SourceExcluded = 20 => "source_excluded",
        /// The evidence names an area only.
        Candidate = 21 => "candidate",
        /// Vertical evidence conflicts.
        VerticalConflict = 22 => "vertical_conflict",
        /// Waiting for another consistent fix from this source.
        AwaitingFix = 23 => "awaiting_fix",
    }
}

tags! {
    /// Allowed source of absolute anchors in a session.
    Mode {
        /// Only verified independent evidence including local satellite and radio solutions.
        Independent = 0 => "independent",
        /// Compare a device receiver in isolation.
        DeviceGnss = 1 => "device_gnss",
        /// Compare operating system estimates in isolation.
        System = 2 => "system",
    }
}

tags! {
    /// Origin of one observation. The host is responsible for attribution.
    Source {
        /// An independently verified, host-supplied reference.
        Verified = 0 => "verified",
        /// A position solved independently from satellite observations.
        Satellite = 1 => "satellite",
        /// Surveyed radio installation or validated site match.
        Radio = 2 => "radio",
        /// Device satellite provider, comparison only.
        DeviceGnss = 3 => "device_gnss",
        /// System or fused location, comparison only.
        System = 4 => "system",
        /// An externally resolved displacement.
        Inertial = 5 => "inertial",
        /// A barometric observation.
        Barometer = 6 => "barometer",
    }
}

/// Session policy for vertical and cross-axis decisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// Maximum vertical delivery delay and display age.
    pub max_vertical_age_ms: u64,
    /// Maximum time since the last trusted absolute height for propagation.
    pub max_vertical_gap_ms: u64,
    /// Limit on the supplied or propagated vertical bound, in meters.
    pub max_vertical_error_m: f64,
    /// Maximum timestamp skew for pairing a pressure reference or combining axes.
    pub sync_ms: u64,
    /// Select an independent session or one comparison provider.
    pub mode: Mode,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            max_vertical_age_ms: 5_000,
            max_vertical_gap_ms: 30_000,
            max_vertical_error_m: 25.0,
            sync_ms: 250,
            mode: Mode::Independent,
        }
    }
}

/// Optional metadata. An absent error stays unknown, including during propagation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metadata {
    /// Verified selects the natural default for motion and pressure samples.
    pub source: Source,
    /// Vertical error bound for an absolute observation, in meters.
    pub vertical_error_m: Option<f64>,
    /// Error bound of this pressure observation, in pascals.
    pub pressure_error_pa: Option<f64>,
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            source: Source::Verified,
            vertical_error_m: None,
            pressure_error_pa: None,
        }
    }
}

/// Cumulative displacement in the segment's horizontal frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalPosition {
    /// Meters east of the reference.
    pub east_m: f64,
    /// Meters north of the reference.
    pub north_m: f64,
    /// Sum of incremental bounds, excluding global anchor error.
    pub error_m: f64,
    /// Start of this local segment.
    pub reference_ms: u64,
    /// Last accepted increment or origin timestamp.
    pub measured_ms: u64,
}

/// A time-stamped vertical estimate. The reference may differ from the horizontal one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertical {
    /// Independent classification for the up axis.
    pub state: State,
    /// Last vertical outcome or current expiration.
    pub reason: Reason,
    /// Absolute height above mean sea level in meters, if anchored.
    pub msl_m: Option<f64>,
    /// Signed meters above the vertical reference, if present.
    pub up_m: Option<f64>,
    /// Supplied or propagated vertical error bound, if known.
    pub error_m: Option<f64>,
    /// Measurement time of the latest visible height.
    pub measured_ms: Option<u64>,
    /// Timestamp of the vertical origin.
    pub reference_ms: Option<u64>,
    /// Source of the latest visible vertical update.
    pub source: Option<Source>,
}
