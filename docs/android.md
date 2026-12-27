# Android foreground sample

[This Kotlin app](../adapters/android) calls the [v2 C API](c-api.md) through [JNI](../adapters/android/engine/src/main/jni/bridge.c). It targets API 35 and runs on API 26+ for arm64-v8a and x86_64. The Android framework, Kotlin standard library and native engine supply the runtime. AndroidX instrumentation and JUnit are test-only dependencies. No Google Play services library, `INTERNET` permission, background service, map or recording feature is required. The UI follows the device's English or Korean locale.

## Embed the AAR in a Kotlin app

The [library module](../adapters/android/engine) has no Activity, permission,
sensor listener or recorder. The sample handles consent, units, calibration
and lifecycle separately. Build the [Android library](https://developer.android.com/studio/projects/android-library)
with the commands below under **Build**. Copy
`target/android-adapter/engine/outputs/aar/engine-release.aar` into the
host app's `libs/` directory. Add this to the host module's Kotlin DSL build.

```kotlin
dependencies {
    implementation(files("libs/engine-release.aar"))
}
```

Use Kotlin 2.1.20, JVM 17 and the standard library in the host. API 26+
and either arm64-v8a or x86_64 are required. The AAR includes both native
libraries and the consumer rule preserving the JNI names. It needs no
sensor permissions to replay data. After the host has permission to use
the observations, create one engine per device and monotonic clock epoch.

```kotlin
import io.github.timmy518.hybridpositioning.Engine
import io.github.timmy518.hybridpositioning.Event
import io.github.timmy518.hybridpositioning.Kind

fun checkWalk() {
    Engine().use { engine ->
        engine.push(Event(Kind.FIX, 1000, latitude = 37.0, longitude = 127.0,
            errorM = 4.0, mslM = 50.0, verticalErrorM = 1.5))
        engine.push(Event(Kind.PRESSURE, 1000, pressurePa = 100000.0, pressureErrorPa = 2.0))
        val moved = engine.push(Event(Kind.MOTION, 2000, eastM = 3.0, northM = 4.0, errorM = 0.5))
        check(moved.xyz == null)
        val result = engine.push(Event(Kind.PRESSURE, 2000, pressurePa = 99964.0, pressureErrorPa = 2.0))
        val (x, y, z) = checkNotNull(result.xyz)
        check(x == 3.0 && y == 4.0 && kotlin.math.abs(z - 3.0368645) < 0.000001)
    }
}
```

This [Kotlin API](../adapters/android/engine/src/main/java/io/github/timmy518/hybridpositioning/Event.kt)
covers the sample's fix, displacement, calibrated step, pressure, tick,
reset and revoke events. Supply `receivedMs` whenever delivery differs from
measurement. Timestamps must fit 0 through 2⁵³−1 milliseconds. The supplied
clock mappings use Android's monotonic clock. Use `Engine(comparison = true)`
and `gps = true` only for the separate device comparison. Stop the source,
clear the UI, submit `Kind.REVOKE` and close the instance on withdrawal.
Create a fresh engine after consent returns. The [full C API](c-api.md)
also supports standalone altitude, climb, radio and guarded reacquisition.

## First run

Choose **Run synthetic walk** (합성 보행 예제 실행). No sensor or runtime permission is used. This is the [same example](../examples/replay/xyz.jsonl) as in the README. The result freezes at 2,000 ms with **X 3.00 m, Y 4.00 m, Z 3.04 m and MSL 53.04 m**. The values illustrate calculation and display precision only.

## Live sessions

Opening the app starts no collection. Choose one of these modes. Changing modes, pausing the app, rotating the screen or closing the session clears measurements and form entries. Returning to the app or granting an OS permission never starts collection automatically.

| Mode | What it does |
| --- | --- |
| **Allow pressure + manual anchor** | Starts an independent session. A barometer, if present, provides relative height. A manually verified fix can supply WGS 84 position, MSL and errors. The button uses your tap as the acquisition time. |
| **Allow pressure + step detector** | Starts a separate independent session. [Step detection](https://developer.android.com/reference/android/hardware/Sensor#TYPE_STEP_DETECTOR) requires compatible hardware and activity recognition access. On Android 10+ grant access if prompted, then tap the button again. Configure the walk and explicitly start the detector. It stops after 60 s of listening. |
| **Allow separate GPS comparison** | Requests [coarse and fine location](https://developer.android.com/develop/sensors-and-location/location/permissions/runtime) together. Approximate-only permission leaves comparison off. Tap again after granting precise access. A separate `device_gnss` engine receives foreground `GPS_PROVIDER` observations with accuracy at a requested 2 s interval for up to 60 s. |

**Straight walk.** Remain stationary during setup. Enter the calibrated horizontal distance per step (above 0 and up to 3 m), direction of travel clockwise from true north (0° north, 90° east), length error in 0–3 m and angular error in 0–180°. Local mode lets you record one completed step per tap. Detector mode listens for individual steps and submits the same calibration each time. Only use a known straight path. End the session before turning or if the phone misses a step. The app does not infer direction from the way the phone is held. If heading or stride is unknown, use the other observations alone.

For a geographic result, enter the verified anchor while at that point. Use only verified MSL when entering a height. The app validates fields and cannot determine whether a person is at the given coordinates. For relative steps, the first step establishes the segment. When entering a long calibration, complete the movement form before confirming the anchor so the projection budget remains available.

**Pressure.** The app requests a non-wakeup barometer at 4 Hz and limits accepted samples to one every 200 ms. It holds no wake lock. [Pressure in hPa](https://developer.android.com/develop/sensors-and-location/sensors/sensors_environment) is multiplied by 100 for Pa. A verified MSL and a pressure measurement within 250 ms of each other can establish an absolute reference. The first pressure alone gives relative zero. Only the synthetic walk supplies a pressure error. Weather, ventilation and cabin pressure can change the result.

**GPS.** Comparison never receives manual anchors, steps or pressure. [Android horizontal accuracy](https://developer.android.com/reference/android/location/Location#getAccuracy()) is a 68th-percentile estimate. On API 34+ the adapter checks [explicit MSL](https://developer.android.com/reference/android/location/Location#getMslAltitudeMeters()) and its optional accuracy. Missing MSL stays absent. The app never converts ellipsoid altitude implicitly. A location [marked as mock by Android](https://developer.android.com/reference/android/location/Location#isMock()) ends the comparison and clears its readings. An unmarked location can still be inaccurate or simulated. A device provider may use assistance and cannot establish independent ground truth.

**Reset and revocation.** Reset ends the current segment. Revoke & clear withdraws session consent. Both invalidate queued callbacks, stop ticks, unregister listeners, clear the form and display, signal the boundary and destroy the engine. Change OS permissions in Android settings. The app protects live windows against screen capture and excludes its data from backups. Clearing references cannot guarantee memory erasure or control the OS or an input method.

## Read the display

A dash means missing. The last event may be a pressure update or tick. The horizontal and vertical sections show their own sources, clocks and estimates. A one-second foreground tick lets the engine expire silent readings after 5 s by default. The XYZ row uses `hp_v2_get_xyz`, which requires synchronized updates and matching reference times. Each independent component may remain visible when XYZ is absent.

[Sensor timestamps](https://developer.android.com/reference/android/hardware/SensorEvent#timestamp) and [GPS acquisition times](https://developer.android.com/reference/android/location/Location#getElapsedRealtimeNanos()) are compared with `SystemClock.elapsedRealtimeNanos()` on receipt. Cached pre-session and future samples are excluded before truncating times to milliseconds. Duplicate or unusable step callbacks end automatic walking because continuity may have been lost.

## Build

Use JDK 17 or 21, Gradle 8.11.1, Android SDK platform 35, Build Tools 34.0.0 and 35.0.0, NDK 28.2.13676358, Python 3.9+ and Rust 1.85+. Set `JAVA_HOME` and `ANDROID_HOME`, and optionally `ANDROID_NDK_HOME` if the NDK is outside the SDK. Add Gradle to PATH. The build pins Android Gradle Plugin 8.7.3 and Kotlin 2.1.20. Initial dependency resolution may require the network.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
python tools/build_android.py --device-tests
```

The [build script](../tools/build_android.py) compiles and checks the AAR, builds the sample against that exact archive, runs the [mapping tests](../adapters/android/src/test/java/org/example/positioning/MappingTest.kt) and lint, assembles the debug APK and checks the permissions, native bytes in both artifacts, ABI contents and ZIP alignment for 16 KiB pages. Android Studio normally uses the local library project. The script uses `-PusePackedEngine` to exercise the standalone AAR. `--offline` requires cached dependencies. `--native-only` skips Gradle. `--device-tests` also assembles the separate test APK. The script never installs an app or connects to a device.

Find the APK at `target/android-adapter/build/outputs/apk/debug/hybrid-sample-debug.apk`. The debug build uses a local debug signing key. Production distribution needs a release build and a managed signing key.

## Run the device checks

Use a disposable Android emulator with a known serial. Set `ANDROID_SERIAL` to that emulator. The [instrumentation tests](../adapters/android/src/androidTest/java/org/example/positioning/DeviceSmoke.kt) exercise lifecycle, revocation, reset, a synthetic XYZ walk and a manual anchor and step. They also check the platform mock marker and relative pressure without an altitude reference. The pressure test is skipped if the emulator cannot register a barometer. These tests use no GPS or activity permission.

```sh
adb -s "$ANDROID_SERIAL" install -r target/android-adapter/build/outputs/apk/debug/hybrid-sample-debug.apk
adb -s "$ANDROID_SERIAL" install -r -t target/android-adapter/build/outputs/apk/androidTest/debug/hybrid-sample-debug-androidTest.apk
adb -s "$ANDROID_SERIAL" shell am instrument -w org.example.positioning.test/androidx.test.runner.AndroidJUnitRunner
```

## Optional host JNI test

With a JDK, C11 compiler, Rust and `kotlinc` on Linux, run the same Kotlin-to-native calls without starting Android.

```bash
set -eu
out=target/android-adapter/host
src=adapters/android/src/main
sdk=adapters/android/engine/src/main
cargo build --locked -p hp-ffi --target-dir "$out"
cc -std=c11 -Wall -Wextra -Werror -shared -fPIC -Iinclude \
  -I"$JAVA_HOME/include" -I"$JAVA_HOME/include/linux" "$sdk/jni/bridge.c" \
  -L"$out/debug" -lhp_ffi -Wl,-rpath,'$ORIGIN' -o "$out/debug/libhp_android.so"
kotlinc "$sdk"/java/io/github/timmy518/hybridpositioning/*.kt \
  "$src"/java/org/example/positioning/{Mapping,Display}.kt \
  adapters/android/tests/NativeSmoke.kt -include-runtime -d "$out/test.jar"
java -Xcheck:jni -Djava.library.path="$out/debug" -jar "$out/test.jar"
```

This checks the synthetic walk, four calibrated step callbacks, missing values, stale data, reset, withdrawal and source isolation. Physical step detection, battery use and positioning accuracy require field tests.
