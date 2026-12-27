package io.github.timmy518.hybridpositioning

import java.io.Closeable

// One owner per stream. No native handle is shared with the Activity or listeners.
class Engine(private val comparison: Boolean = false) : Closeable {
    companion object {
        init {
            System.loadLibrary("hp_ffi")
            System.loadLibrary("hp_android")
        }
    }

    private external fun create(comparison: Boolean): Long
    private external fun destroy(handle: Long): Boolean
    private external fun step(
        handle: Long, kind: Int, measured: Long, received: Long, gps: Boolean,
        latitude: Double, longitude: Double, error: Double, msl: Double,
        verticalError: Double, pressure: Double, pressureError: Double, east: Double, north: Double,
        distance: Double, heading: Double, distanceError: Double, headingError: Double
    ): DoubleArray?

    private var handle = create(comparison).also { check(it != 0L) }

    @Synchronized
    fun push(e: Event): Snapshot {
        check(handle != 0L)
        when (e.kind) {
            Kind.FIX -> require(e.gps == comparison)
            Kind.PRESSURE, Kind.MOTION -> require(!comparison)
            else -> Unit
        }
        // Reset and revoke must still clear previous state with malformed clocks.
        val fields = step(
            handle, e.kind.code, e.measuredMs.coerceIn(0L, MAX_MS),
            e.receivedMs.coerceIn(0L, MAX_MS), e.gps,
            e.latitude, e.longitude, e.errorM, e.mslM ?: Double.NaN,
            e.verticalErrorM ?: Double.NaN, e.pressurePa, e.pressureErrorPa ?: Double.NaN,
            e.eastM, e.northM, e.stride?.meters ?: Double.NaN, e.stride?.heading ?: Double.NaN,
            e.stride?.metersError ?: Double.NaN, e.stride?.headingError ?: Double.NaN
        )
        if (fields == null) {
            close()
            error("Native push failed")
        }
        return Snapshot(fields)
    }

    @Synchronized
    override fun close() {
        val owned = handle
        handle = 0L
        if (owned != 0L) check(destroy(owned))
    }
}
