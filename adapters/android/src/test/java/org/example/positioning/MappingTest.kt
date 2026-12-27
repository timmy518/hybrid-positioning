package org.example.positioning

import io.github.timmy518.hybridpositioning.Event
import io.github.timmy518.hybridpositioning.Kind
import io.github.timmy518.hybridpositioning.Stride

import org.junit.Assert.*
import org.junit.Test

class MappingTest {
    private val clock = SessionClock(1_000_000_000L)

    @Test fun convertsPressureAndPreservesDelayedReceipt() {
        val e = clock.pressure(1_123_999_999L, 8_000_000_000L, 999.5f)!!
        assertEquals(Kind.PRESSURE, e.kind)
        assertEquals(99950.0, e.pressurePa, 0.0)
        assertEquals(1123L, e.measuredMs)
        assertEquals(8000L, e.receivedMs)
        assertFalse(e.gps)
        assertNotNull(clock.pressure(2_000_000_000, 2_000_000_000, 300f))
        assertNotNull(clock.pressure(2_000_000_000, 2_000_000_000, 1100f))
    }

    @Test fun excludesInvalidPressureAndOutOfSessionClocksBeforeRounding() {
        for (value in listOf(Float.NaN, Float.POSITIVE_INFINITY, 299f, 1101f)) {
            assertNull(clock.pressure(2_000_000_000L, 2_000_000_000L, value))
        }
        assertNull(clock.pressure(1_000_000_000L, 2_000_000_000L, 1000f))
        assertNull(clock.pressure(2_000_000_001L, 2_000_000_000L, 1000f))
    }

    @Test fun gpsRequiresNewTimedFixAndAccuracyAndNeverAssumesMsl() {
        fun gps(t: Long, accuracy: Float?) =
            clock.gps(t, 2_900_000_000L, 37.0, 127.0, accuracy)
        val e = gps(2_000_000_000L, 4.5f)!!
        assertTrue(e.gps)
        assertEquals(Kind.FIX, e.kind)
        assertNull(e.mslM)
        assertEquals(4.5, e.errorM, 0.0)
        assertEquals(2000L, e.measuredMs)
        assertEquals(2900L, e.receivedMs)
        assertNull(gps(900_000_000L, 3f))
        assertNull(gps(3_000_000_000L, 3f))
        assertNull(gps(2_000_000_000L, null))
        assertNull(gps(2_000_000_000L, -1f))
        assertNull(gps(2_000_000_000L, Float.NaN))
    }

    @Test fun anchorDistinguishesZeroFromMissingAndRejectsInvalidPairs() {
        val xy = verifiedAnchor(1000, "0", "0", "2,5", "", "")!!
        assertFalse(xy.gps)
        assertEquals(2.5, xy.errorM, 0.0)
        assertNull(xy.mslM)
        val xyz = verifiedAnchor(1000, "-90", "180", "0", "0", "1")!!
        assertEquals(0.0, xyz.mslM!!, 0.0)
        assertEquals(1.0, xyz.verticalErrorM!!, 0.0)
        assertNull(verifiedAnchor(1000, "91", "0", "2", "", ""))
        assertNull(verifiedAnchor(1000, "1", "-181", "2", "", ""))
        assertNull(verifiedAnchor(1000, "1", "1", "-1", "", ""))
        assertNull(verifiedAnchor(1000, "1", "1", "", "", ""))
        assertNull(verifiedAnchor(1000, "1", "1", "1", "NaN", ""))
        assertNull(verifiedAnchor(1000, "1", "1", "1", "", "2"))
        assertNull(verifiedAnchor(1000, "1", "1", "1", "-2", "-1"))
    }

    @Test fun gpsAcceptsExplicitMslOnlyAndKeepsMissingErrorUnknown() {
        fun fix(h: Double?, error: Float?) =
            clock.gps(2_000_000_000, 2_100_000_000, 37.0, 127.0, 4f, h, error)!!
        assertNull(fix(null, 1f).verticalErrorM)
        assertNull(fix(Double.NaN, 1f).mslM)
        assertNull(fix(0.0, -1f).verticalErrorM)
        assertEquals(-5.0, fix(-5.0, 0.5f).mslM!!, 0.0)
        assertEquals(0.5, fix(-5.0, 0.5f).verticalErrorM!!, 0.0)
    }

    @Test fun straightWalkingRequiresACompleteCalibrationAndFreshSteps() {
        val fields = listOf("0.75", "90", "0.1", "10")
        val stride = calibration(fields)!!
        assertEquals(0.75, stride.meters, 0.0)
        for ((index, bad) in listOf("0", "360", "-1", "181").withIndex()) {
            assertNull(calibration(fields.toMutableList().also { it[index] = bad }))
            assertNull(calibration(fields.toMutableList().also { it[index] = "" }))
        }
        val walk = StraightWalk(1_000_000_000L, stride)
        assertNull(walk.step(900_000_000, 2_000_000_000, 1f))
        assertNull(walk.step(2_000_000_000, 1_999_999_999, 1f))
        assertNull(walk.step(2_000_000_000, 2_000_000_000, 0f))
        val step = walk.step(2_000_000_000, 2_000_000_100, 1f)!!
        assertEquals(Kind.MOTION, step.kind)
        assertEquals(stride, step.stride)
        assertNull(walk.step(2_000_000_050, 2_000_000_200, 1f))
        assertNull(walk.step(3_000_000_000, 9_000_000_000, 1f))
    }

    @Test fun missingCoordinateFieldsNeverBecomeZero() {
        assertThrows(IllegalArgumentException::class.java) { Event(Kind.FIX, 1) }
        assertThrows(IllegalArgumentException::class.java) { Event(Kind.PRESSURE, 1) }
        assertThrows(IllegalArgumentException::class.java) { Event(Kind.MOTION, 1) }
        assertThrows(IllegalArgumentException::class.java) {
            Event(Kind.FIX, 1, latitude = 1.0, longitude = 2.0, errorM = 1.0, verticalErrorM = 1.0)
        }
        assertThrows(IllegalArgumentException::class.java) { Stride(Double.NaN, 0.0, 0.0, 0.0) }
        val zero = Event(Kind.FIX, 0, latitude = 0.0, longitude = 0.0, errorM = 0.0)
        assertEquals("Event(FIX)", zero.toString())
        assertEquals(0.0, zero.latitude, 0.0)
    }
}
