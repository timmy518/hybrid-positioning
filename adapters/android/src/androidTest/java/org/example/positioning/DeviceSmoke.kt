package org.example.positioning

import io.github.timmy518.hybridpositioning.Engine
import io.github.timmy518.hybridpositioning.Event
import io.github.timmy518.hybridpositioning.Kind

import android.location.Location
import android.location.LocationManager
import android.os.Build
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import androidx.lifecycle.Lifecycle
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

// Run on a disposable emulator. No GPS or activity permission is required.
// The local mode uses the emulator barometer when one is available.
@RunWith(AndroidJUnit4::class)
class DeviceSmoke {
    private fun View.walk(): Sequence<View> = sequence {
        yield(this@walk)
        if (this@walk is ViewGroup) {
            for (i in 0 until childCount) yieldAll(getChildAt(i).walk())
        }
    }
    private fun MainActivity.texts() =
        window.decorView.walk().filterIsInstance<TextView>().filter { it.isShown }
    private fun MainActivity.press(id: Int) {
        val button = texts().filterIsInstance<Button>().single { it.text.toString() == getString(id) }
        assertTrue(button.performClick())
    }
    private fun MainActivity.enter(id: Int, s: String) {
        texts().filterIsInstance<EditText>().single { it.hint.toString() == getString(id) }.setText(s)
    }
    private fun MainActivity.hasText(s: String) = texts().any { it.text.contains(s) }

    @Test fun exampleClearsOnRevokeAndPause() {
        ActivityScenario.launch(MainActivity::class.java).use { screen ->
            screen.onActivity { a ->
                a.press(R.string.demo_button)
                assertTrue(a.hasText("3.00 m  /  4.00 m  /  3.04 m"))
                assertTrue(a.hasText("53.04 m"))
                a.press(R.string.revoke_button)
                assertFalse(a.hasText("53.04 m"))
                a.press(R.string.demo_button)
            }
            screen.moveToState(Lifecycle.State.CREATED)
            screen.moveToState(Lifecycle.State.RESUMED)
            screen.onActivity { a -> assertFalse(a.hasText("53.04 m")) }
        }
    }

    @Test fun providerNameIsInsufficientToIdentifyDeviceGps() {
        val position = Location(LocationManager.GPS_PROVIDER)
        assertFalse(position.isMarkedMock())
        if (Build.VERSION.SDK_INT >= 31) {
            position.isMock = true
            assertTrue(position.isMarkedMock())
            assertTrue(Location(position).isMarkedMock())
        }
    }

    @Test fun pressureAloneProvidesOnlyRelativeHeight() {
        ActivityScenario.launch(MainActivity::class.java).use { screen ->
            var listening = false
            screen.onActivity { a ->
                a.press(R.string.manual_button)
                listening = a.hasText(a.getString(R.string.pressure_on))
            }
            assumeTrue("Requires a working barometer", listening)
            val timeout = SystemClock.elapsedRealtime() + 5_000L
            var received = false
            while (!received && SystemClock.elapsedRealtime() < timeout) {
                SystemClock.sleep(100)
                screen.onActivity { a ->
                    received = a.hasText("Z   relative · barometer") || a.hasText("Z   상대 · 기압계")
                }
            }
            assertTrue("Expected an unanchored pressure sample", received)
            screen.onActivity { a ->
                assertTrue(a.hasText("MSL —") || a.hasText("해발 —"))
                assertTrue(a.hasText("XYZ   —"))
                assertTrue(a.hasText("WGS84   —, —"))
                a.press(R.string.revoke_button)
            }
            SystemClock.sleep(400)
            screen.onActivity { a ->
                assertTrue(a.hasText(a.getString(R.string.revoked)))
                assertFalse(a.hasText("WGS84"))
            }
        }
    }

    @Test fun independentAnchorAndStepWithoutGPS() {
        ActivityScenario.launch(MainActivity::class.java).use { screen ->
            screen.onActivity { a ->
                a.press(R.string.manual_button)
                a.enter(R.string.latitude, "37")
                a.enter(R.string.longitude, "127")
                a.enter(R.string.error_xy, "4")
                a.enter(R.string.msl, "50")
                a.enter(R.string.error_z, "1.5")
                a.press(R.string.anchor_button)
                assertTrue(a.hasText("37.000000°"))
                assertTrue(a.hasText("50.00 m"))
            }
            // Use a distinct measurement millisecond, even on a fast emulator.
            SystemClock.sleep(25)
            screen.onActivity { a ->
                a.enter(R.string.length, "0.75")
                a.enter(R.string.bearing, "90")
                a.enter(R.string.length_error, "0.05")
                a.enter(R.string.bearing_error, "5")
                a.press(R.string.manual_step)
                assertTrue(a.hasText("0.75 m"))
                assertTrue(a.hasText("127.000008°"))
                a.press(R.string.reset_button)
                assertFalse(a.hasText("127.000008°"))
                assertFalse(a.hasText("0.75 m"))
                a.press(R.string.manual_button)
                assertTrue(a.texts().filterIsInstance<EditText>().all { it.text.isEmpty() })
                assertFalse(a.hasText("37.000000°"))
            }
        }
    }

    @Test fun displaysIndependentAgesAndMissingValues() {
        val snap = Engine().use { engine ->
            engine.push(Event(Kind.FIX, 1000, latitude = 0.0, longitude = 0.0, errorM = 0.001))
            engine.push(Event(Kind.PRESSURE, 1800, pressurePa = 100000.0))
        }
        assertNull(snap.xyz)
        assertFalse(snap.synchronized)
        assertEquals("verified", snap.source)
        assertEquals("barometer", snap.verticalSource)
        val text = snap.display(2000)
        assertTrue(text.contains("age 1000 ms"))
        assertTrue(text.contains("age 200 ms"))
        assertTrue(text.contains("Up 0.00 m"))
        assertTrue(text.contains("1.000e-03 m"))
        assertTrue(text.contains("MSL —"))
        assertFalse(text.contains("NaN"))
    }
}
