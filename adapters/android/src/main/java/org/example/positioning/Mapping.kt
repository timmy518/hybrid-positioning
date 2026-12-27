package org.example.positioning

private const val NS_PER_MS = 1_000_000L

// Only this subset of hybrid_positioning.h is used by the sample.
internal enum class Kind(val code: Int) {
    FIX(1), MOTION(2), PRESSURE(3), TICK(4), RESET(5), REVOKE(6)
}

internal data class Event(
    val kind: Kind,
    val measuredMs: Long,
    val receivedMs: Long = measuredMs,
    val gps: Boolean = false,
    val latitude: Double = 0.0,
    val longitude: Double = 0.0,
    val errorM: Double = 0.0,
    val mslM: Double? = null,
    val verticalErrorM: Double? = null,
    val pressurePa: Double = 0.0,
    val pressureErrorPa: Double? = null,
    val eastM: Double = 0.0,
    val northM: Double = 0.0,
    val stride: Stride? = null
)

// Straight-path calibration. A phone's orientation alone does not identify
// the direction of travel. Require an explicit true bearing and both bounds.
internal data class Stride(
    val meters: Double,
    val heading: Double,
    val metersError: Double,
    val headingError: Double
)

private fun String.number() = trim().replace(',', '.').toDoubleOrNull()?.takeIf { it.isFinite() }

internal fun calibration(values: List<String>): Stride? {
    if (values.size != 4) return null
    val (length, heading, error, angleError) = values.map { it.number() ?: return null }
    if (length <= 0 || length > 3.0 || heading < 0 || heading >= 360 ||
        error < 0 || error > 3.0 || angleError !in 0.0..180.0) return null
    return Stride(length, heading, error, angleError)
}

// Discard pre-activation, out-of-order and batched duplicate callbacks. A
// late or invalid step breaks continuity. The host must end the walk.
internal class StraightWalk(private val startNs: Long, private val stride: Stride) {
    private var lastMs = startNs / NS_PER_MS
    fun step(t: Long, received: Long, detectorValue: Float): Event? {
        if (t <= startNs || t > received || received - t > 5_000_000_000L ||
            detectorValue != 1f || t / NS_PER_MS <= lastMs) return null
        lastMs = t / NS_PER_MS
        return Event(Kind.MOTION, lastMs, received / NS_PER_MS, stride = stride)
    }
}

private fun validFix(lat: Double, lon: Double, error: Double) =
    lat in -90.0..90.0 && lon in -180.0..180.0 && error.isFinite() && error >= 0.0

// The button attests to the current position. No implicit origin or default error.
internal fun verifiedAnchor(
    nowMs: Long, latitude: String, longitude: String, horizontalError: String,
    msl: String, verticalError: String
): Event? {
    val lat = latitude.number() ?: return null
    val lon = longitude.number() ?: return null
    val error = horizontalError.number() ?: return null
    if (!validFix(lat, lon, error)) return null
    val altitude = if (msl.isBlank()) null else msl.number() ?: return null
    val zError = if (verticalError.isBlank()) null else verticalError.number() ?: return null
    if (zError != null && (altitude == null || zError < 0)) return null
    return Event(Kind.FIX, nowMs, latitude = lat, longitude = lon, errorM = error,
        mslM = altitude, verticalErrorM = zError)
}

// Reject callbacks from before consent, including cached fixes. Preserve delivery
// order and delay for the engine's own freshness and ordering policy.
internal class SessionClock(private val startNs: Long) {
    fun pressure(measuredNs: Long, receivedNs: Long, hPa: Float): Event? {
        if (measuredNs <= startNs || measuredNs > receivedNs || hPa !in 300f..1100f) return null
        return Event(Kind.PRESSURE, measuredNs / NS_PER_MS, receivedNs / NS_PER_MS,
            pressurePa = hPa.toDouble() * 100.0)
    }

    fun gps(
        measuredNs: Long, receivedNs: Long, latitude: Double, longitude: Double,
        accuracyM: Float?, msl: Double? = null, mslAccuracy: Float? = null
    ): Event? {
        if (measuredNs <= startNs || measuredNs > receivedNs || accuracyM == null) return null
        if (!validFix(latitude, longitude, accuracyM.toDouble())) return null
        val height = msl?.takeIf { it.isFinite() }
        val zError = mslAccuracy?.takeIf { height != null && it.isFinite() && it >= 0f }
        return Event(Kind.FIX, measuredNs / NS_PER_MS, receivedNs / NS_PER_MS, gps = true,
            latitude = latitude, longitude = longitude, errorM = accuracyM.toDouble(),
            mslM = height, verticalErrorM = zError?.toDouble())
    }
}

internal fun syntheticWalk() = listOf(
    Event(Kind.FIX, 1000, latitude = 37.0, longitude = 127.0, errorM = 4.0,
        mslM = 50.0, verticalErrorM = 1.5),
    Event(Kind.PRESSURE, 1000, pressurePa = 100000.0, pressureErrorPa = 2.0),
    Event(Kind.MOTION, 2000, eastM = 3.0, northM = 4.0, errorM = 0.5),
    Event(Kind.PRESSURE, 2000, pressurePa = 99964.0, pressureErrorPa = 2.0)
)
