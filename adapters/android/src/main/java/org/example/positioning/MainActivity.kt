package org.example.positioning

import io.github.timmy518.hybridpositioning.Engine
import io.github.timmy518.hybridpositioning.Event
import io.github.timmy518.hybridpositioning.Kind
import io.github.timmy518.hybridpositioning.Snapshot
import io.github.timmy518.hybridpositioning.Stride

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.app.Activity
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.location.LocationManager.GPS_PROVIDER
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock.elapsedRealtime
import android.os.SystemClock.elapsedRealtimeNanos
import android.text.InputType
import android.view.View
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.Manifest.permission.ACTIVITY_RECOGNITION
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.inputmethod.InputMethodManager

// A test provider can use the same provider name as a satellite receiver.
@Suppress("DEPRECATION")
internal fun Location.isMarkedMock(): Boolean =
    if (Build.VERSION.SDK_INT >= 31) isMock else isFromMockProvider

class MainActivity : Activity() {
    private enum class Mode { LOCAL, WALK, GPS }
    private val main = Handler(Looper.getMainLooper())
    private var active: Session? = null
    private var resumed = false
    private lateinit var page: ScrollView
    private lateinit var status: TextView
    private lateinit var result: TextView
    private lateinit var form: LinearLayout
    private lateinit var inputs: List<EditText>
    private lateinit var strideInputs: List<EditText>
    private lateinit var motionAction: Button
    private lateinit var walkHint: TextView
    private val ink = Color.rgb(18, 50, 58)
    private val teal = Color.rgb(0, 103, 94)
    private fun dp(n: Int) = (n * resources.displayMetrics.density).toInt()
    private fun rounded(fill: Int) = GradientDrawable().apply {
        setColor(fill)
        cornerRadius = dp(12).toFloat()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val panel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(24))
            importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        }
        fun label(parent: LinearLayout, stringId: Int, size: Float = 14f, strong: Boolean = false) =
            TextView(this).apply {
                if (stringId != 0) setText(stringId)
                textSize = size
                setTextColor(if (strong) ink else Color.rgb(63, 90, 98))
                if (strong) typeface = Typeface.DEFAULT_BOLD
                setPadding(dp(2), dp(5), dp(2), dp(7))
                setLineSpacing(dp(1).toFloat(), 1.04f)
                parent.addView(this)
            }

        fun action(title: Int, primary: Boolean = false, block: () -> Unit) = Button(this).apply {
            setText(title)
            textSize = 14f
            isAllCaps = false
            setTextColor(if (primary) Color.WHITE else teal)
            background = rounded(if (primary) teal else Color.WHITE)
            stateListAnimator = null
            foreground = android.graphics.drawable.RippleDrawable(
                android.content.res.ColorStateList.valueOf(0x28007268), null, rounded(Color.WHITE))
            setPadding(dp(9), dp(10), dp(9), dp(10))
            layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply {
                setMargins(dp(2), dp(3), dp(2), dp(3))
            }
            setOnClickListener { if (resumed) block() }
        }

        label(panel, R.string.app_name, 23f, true).apply {
            setCompoundDrawablesRelative(
                getDrawable(R.drawable.hp_icon)?.apply { setBounds(0,0,dp(32),dp(32)) }, null, null, null)
            compoundDrawablePadding = dp(10)
            gravity = Gravity.CENTER_VERTICAL
        }
        label(panel, R.string.subheading)
        panel.addView(action(R.string.demo_button, true) { demo() })
        panel.addView(action(R.string.manual_button) { start(Mode.LOCAL) })
        panel.addView(action(R.string.walk_button) { start(Mode.WALK) })
        panel.addView(action(R.string.gps_button) { start(Mode.GPS) })
        label(panel, R.string.info, 13f)
        val controls = LinearLayout(this)
        controls.addView(action(R.string.reset_button) { stop(R.string.reset_done, Kind.RESET) })
        controls.addView(action(R.string.revoke_button) { stop(R.string.revoked) })
        for (i in 0..1) {
            val lp = controls.getChildAt(i).layoutParams as LinearLayout.LayoutParams
            lp.width = 0
            lp.weight = 1f
        }
        panel.addView(controls)
        status = label(panel, R.string.stopped, 16f, true).apply {
            setTextColor(teal)
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        }
        result = label(panel, 0, 14f).apply {
            setTextColor(Color.WHITE)
            background = rounded(ink)
            setPadding(dp(14), dp(14), dp(14), dp(14))
            visibility = View.GONE
            isSaveEnabled = false
        }
        form = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
        }
        panel.addView(form)
        fun field(id: Int) = EditText(this).apply {
            setHint(id)
            setTextColor(ink)
            textSize = 16f
            inputType = InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_FLAG_DECIMAL or
                InputType.TYPE_NUMBER_FLAG_SIGNED
            imeOptions = EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            isSaveEnabled = false
            form.addView(this)
        }
        label(form, R.string.anchor_label, 18f, true)
        label(form, R.string.anchor_intro)
        inputs = listOf(R.string.latitude, R.string.longitude, R.string.error_xy,
            R.string.msl, R.string.error_z).map(::field)
        form.addView(action(R.string.anchor_button, true) { anchor() })
        label(form, R.string.step_field, 18f, true)
        label(form, R.string.walk_intro)
        strideInputs = listOf(R.string.length, R.string.bearing,
            R.string.length_error, R.string.bearing_error).map(::field)
        walkHint = label(form, R.string.no_repeat)
        motionAction = action(R.string.manual_step, true) { walk() }
        form.addView(motionAction)
        form.addView(action(R.string.close_form) { readings() })
        page = ScrollView(this).apply {
            fitsSystemWindows = true
            isSaveEnabled = false
            addView(panel)
        }
        setContentView(page)
    }

    override fun onResume() {
        super.onResume()
        resumed = true
    }

    override fun onPause() {
        resumed = false
        stop(R.string.paused)
        super.onPause()
    }

    private fun readings() {
        getSystemService(InputMethodManager::class.java)?.hideSoftInputFromWindow(page.windowToken, 0)
        page.clearFocus()
        page.post { page.smoothScrollTo(0, (status.top - dp(64)).coerceAtLeast(0)) }
    }

    private fun show(value: Snapshot, now: Long) {
        result.text = value.display(now, resources.configuration.locales[0].language == "ko")
        result.visibility = View.VISIBLE
    }

    private fun stop(message: Int, boundary: Kind = Kind.REVOKE) {
        val old = active
        active = null
        form.visibility = View.GONE
        (inputs + strideInputs).forEach { it.text.clear(); it.error = null }
        result.text = ""
        result.visibility = View.GONE
        status.setText(message)
        old?.finishSession(boundary)
        page.scrollTo(0,0)
    }

    private fun demo() {
        stop(R.string.demo_status)
        try {
            Engine().use { engine ->
                val walk = syntheticWalk()
                show(walk.map(engine::push).last(), walk.last().receivedMs)
            }
        } catch (_: IllegalStateException) {
            stop(R.string.engine_error)
        }
    }

    private fun precise() = checkSelfPermission(ACCESS_FINE_LOCATION) == PERMISSION_GRANTED
    private fun hasMotionPermission() = Build.VERSION.SDK_INT < 29 ||
        checkSelfPermission(ACTIVITY_RECOGNITION) == PERMISSION_GRANTED

    override fun onRequestPermissionsResult(
        requestCode: Int, permissions: Array<out String>, grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (active != null) return
        when (requestCode) {
            1 -> status.setText(if (precise()) R.string.gps_ok else R.string.gps_blocked)
            2 -> status.setText(if (hasMotionPermission()) R.string.steps_ok else R.string.steps_blocked)
        }
    }

    private fun start(mode: Mode) {
        stop(R.string.stopped)
        if (mode == Mode.GPS && !precise()) {
            requestPermissions(arrayOf(ACCESS_COARSE_LOCATION, ACCESS_FINE_LOCATION), 1)
            return
        }
        if (mode == Mode.WALK) {
            if (!packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_SENSOR_STEP_DETECTOR)) {
                stop(R.string.steps_blocked)
                return
            }
            if (Build.VERSION.SDK_INT >= 29 && !hasMotionPermission()) {
                requestPermissions(arrayOf(ACTIVITY_RECOGNITION), 2)
                return
            }
        }
        try {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            val session = Session(mode)
            active = session
            session.begin()
        } catch (_: RuntimeException) {
            stop(R.string.start_error)
        }
    }

    private fun anchor() {
        val session = active?.takeUnless { it.mode == Mode.GPS } ?: return
        val (lat, lon, error, height, zError) = inputs.map { it.text.toString() }
        val event = verifiedAnchor(elapsedRealtime(), lat, lon, error, height, zError)
        if (event == null) {
            inputs.first().error = getString(R.string.anchor_error)
            return
        }
        inputs.forEach { it.text.clear() }
        session.submit(event)
        readings()
    }

    private fun walk() {
        val session = active?.takeUnless { it.mode == Mode.GPS } ?: return
        val stride = calibration(strideInputs.map { it.text.toString() })
        if (stride == null) {
            strideInputs.first().error = getString(R.string.bad_calibration)
            return
        }
        if (session.mode == Mode.WALK) session.listen(stride)
        else session.submit(Event(Kind.MOTION, elapsedRealtime(), stride = stride))
        readings()
    }

    private inner class Session(val mode: Mode) : SensorEventListener, LocationListener, Runnable {
        private val startNs = elapsedRealtimeNanos()
        private val clock = SessionClock(startNs)
        private val engine = Engine(mode == Mode.GPS)
        private var sensors: SensorManager? = null
        private var locations: LocationManager? = null
        private var lastPressureNs = 0L
        private var walkStart = 0L
        private var walk: StraightWalk? = null

        fun begin() {
            if (mode == Mode.GPS) {
                val manager = getSystemService(LocationManager::class.java)
                if (manager == null || !manager.isProviderEnabled(GPS_PROVIDER) ||
                    checkSelfPermission(ACCESS_FINE_LOCATION) != PERMISSION_GRANTED) {
                    stop(R.string.gps_disabled)
                    return
                }
                locations = manager
                manager.requestLocationUpdates(GPS_PROVIDER, 2000L, 0f, this, main.looper)
                status.setText(R.string.gps_active)
            } else {
                val manager = getSystemService(SensorManager::class.java)
                val barometer = manager?.getDefaultSensor(Sensor.TYPE_PRESSURE, false)
                sensors = manager
                val listening = barometer != null && manager.registerListener(this, barometer, 250_000, main)
                status.setText(if (listening) R.string.pressure_on else R.string.pressure_off)
                motionAction.setText(if (mode == Mode.WALK) R.string.activate_steps else R.string.manual_step)
                walkHint.setText(if (mode == Mode.WALK) R.string.steps_setup else R.string.no_repeat)
                form.visibility = View.VISIBLE
            }
            run()
        }

        fun listen(stride: Stride) {
            val manager = sensors
            val detector = manager?.getDefaultSensor(Sensor.TYPE_STEP_DETECTOR)
            if (mode != Mode.WALK || walk != null || !hasMotionPermission() || detector == null) {
                stop(R.string.steps_blocked)
                return
            }
            try {
                walkStart = elapsedRealtimeNanos()
                walk = StraightWalk(walkStart, stride)
                if (!manager.registerListener(this, detector, SensorManager.SENSOR_DELAY_NORMAL, main)) {
                    stop(R.string.steps_blocked)
                    return
                }
                status.setText(R.string.steps_active)
                form.visibility = View.GONE
            } catch (_: RuntimeException) {
                stop(R.string.steps_blocked)
            }
        }

        override fun run() {
            if (active !== this) return
            submit(Event(Kind.TICK, elapsedRealtime()))
            if (active === this) main.postDelayed(this, 1000L)
        }

        fun submit(event: Event) {
            if (active !== this) return
            if (mode == Mode.GPS && (!precise() || event.receivedMs - startNs / 1_000_000L >= 60_000L)) {
                stop(R.string.gps_ended)
                return
            }
            if (mode == Mode.WALK && (!hasMotionPermission() ||
                (walk != null && event.receivedMs - walkStart / 1_000_000L >= 60_000L))) {
                stop(R.string.steps_ended)
                return
            }
            try {
                val snapshot = engine.push(event)
                if (walk != null && event.kind == Kind.MOTION && snapshot.localMs != event.measuredMs) {
                    stop(R.string.steps_ended)
                    return
                }
                show(snapshot, event.receivedMs)
            } catch (_: IllegalStateException) {
                stop(R.string.engine_error)
            }
        }

        override fun onSensorChanged(event: SensorEvent) {
            if (active !== this || mode == Mode.GPS) return
            val received = elapsedRealtimeNanos()
            val value = event.values.firstOrNull() ?: return
            when (event.sensor.type) {
                Sensor.TYPE_PRESSURE -> {
                    val sample = clock.pressure(event.timestamp, received, value) ?: return
                    if (lastPressureNs != 0L && event.timestamp - lastPressureNs < 200_000_000L) return
                    lastPressureNs = event.timestamp
                    submit(sample)
                }
                Sensor.TYPE_STEP_DETECTOR -> {
                    val tracker = walk ?: return
                    val sample = tracker.step(event.timestamp, received, value)
                    if (sample == null) stop(R.string.steps_ended) else submit(sample)
                }
            }
        }

        override fun onAccuracyChanged(sensor: Sensor, accuracy: Int) = Unit

        override fun onLocationChanged(location: Location) {
            if (active !== this || mode != Mode.GPS) return
            if (!precise()) {
                stop(R.string.gps_ended)
                return
            }
            if (location.provider != GPS_PROVIDER) return
            if (location.isMarkedMock()) {
                stop(R.string.gps_mock)
                return
            }
            val received = elapsedRealtimeNanos()
            val height = if (Build.VERSION.SDK_INT >= 34 && location.hasMslAltitude())
                location.mslAltitudeMeters else null
            val zError = if (Build.VERSION.SDK_INT >= 34 && location.hasMslAltitudeAccuracy())
                location.mslAltitudeAccuracyMeters else null
            clock.gps(location.elapsedRealtimeNanos, received, location.latitude, location.longitude,
                location.accuracy.takeIf { location.hasAccuracy() }, height, zError)?.let(::submit)
        }

        override fun onProviderDisabled(provider: String) {
            if (active === this && provider == GPS_PROVIDER) stop(R.string.gps_disabled)
        }

        override fun onProviderEnabled(provider: String) = Unit

        @Deprecated("Required on older Android versions")
        override fun onStatusChanged(provider: String?, status: Int, extras: Bundle?) = Unit

        fun finishSession(boundary: Kind) {
            main.removeCallbacks(this)
            walk = null
            try {
                sensors?.unregisterListener(this)
                locations?.removeUpdates(this)
            } catch (_: SecurityException) {
                // Permission can disappear before the app processes the callback.
            } finally {
                engine.use {
                    try {
                        it.push(Event(boundary, elapsedRealtime()))
                    } catch (_: IllegalStateException) {
                        // A failed native call may already have destroyed the handle.
                    }
                }
            }
        }
    }
}
