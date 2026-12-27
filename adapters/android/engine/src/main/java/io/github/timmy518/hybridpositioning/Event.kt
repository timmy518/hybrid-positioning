package io.github.timmy518.hybridpositioning

/** Android subset of the v2 event types. Use a new Engine after withdrawal. */
enum class Kind(internal val code: Int) {
    FIX(1), MOTION(2), PRESSURE(3), TICK(4), RESET(5), REVOKE(6)
}

/**
 * One observation on the host's monotonic millisecond clock. Provide both
 * timestamps for delayed samples. The engine decides freshness and ordering.
 * Missing required fields fail construction. A measured zero is valid.
 */
data class Event(
    val kind: Kind,
    val measuredMs: Long,
    val receivedMs: Long = measuredMs,
    val gps: Boolean = false,
    val latitude: Double = Double.NaN,
    val longitude: Double = Double.NaN,
    val errorM: Double = Double.NaN,
    val mslM: Double? = null,
    val verticalErrorM: Double? = null,
    val pressurePa: Double = Double.NaN,
    val pressureErrorPa: Double? = null,
    val eastM: Double = Double.NaN,
    val northM: Double = Double.NaN,
    val stride: Stride? = null
) {
    init {
        if (kind != Kind.REVOKE && kind != Kind.RESET) {
            // The compact JNI result carries integer milliseconds in doubles.
            require(measuredMs in 0..MAX_MS && receivedMs in 0..MAX_MS)
            require(!gps || kind == Kind.FIX)
            require(mslM == null || (kind == Kind.FIX && mslM.isFinite()))
            require(verticalErrorM == null ||
                (mslM != null && verticalErrorM.isFinite() && verticalErrorM >= 0))
            require(pressureErrorPa == null ||
                (kind == Kind.PRESSURE && pressureErrorPa.isFinite() && pressureErrorPa >= 0))
            require(stride == null || kind == Kind.MOTION)
            if (kind != Kind.FIX) require(latitude.isNaN() && longitude.isNaN())
            if (kind != Kind.PRESSURE) require(pressurePa.isNaN())
            if (kind != Kind.MOTION || stride != null) require(eastM.isNaN() && northM.isNaN())
            if (kind != Kind.FIX && (kind != Kind.MOTION || stride != null)) require(errorM.isNaN())
            when (kind) {
                Kind.FIX -> require(latitude.isFinite() && longitude.isFinite() && errorM.isFinite())
                Kind.MOTION -> require(stride != null ||
                    (eastM.isFinite() && northM.isFinite() && errorM.isFinite()))
                Kind.PRESSURE -> require(pressurePa.isFinite())
                else -> Unit
            }
        }
    }

    override fun toString() = "Event($kind)"
}

internal const val MAX_MS = 9_007_199_254_740_991L

/** One completed step on a known straight path, measured clockwise from true north. */
data class Stride(
    val meters: Double,
    val heading: Double,
    val metersError: Double,
    val headingError: Double
) {
    init {
        require(meters > 0.0 && meters <= 3.0 && heading >= 0.0 && heading < 360.0)
        require(metersError in 0.0..3.0 && headingError in 0.0..180.0)
    }
}
