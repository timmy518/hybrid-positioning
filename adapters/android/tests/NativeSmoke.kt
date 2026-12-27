package org.example.positioning

import io.github.timmy518.hybridpositioning.Engine
import io.github.timmy518.hybridpositioning.Event
import io.github.timmy518.hybridpositioning.Kind
import io.github.timmy518.hybridpositioning.Stride

import kotlin.math.abs

// Host JVM test. Uses the same JNI bridge and engine as the app, without Android.
fun main() {
    val walk = syntheticWalk()
    val clock = SessionClock(0)
    val gps = clock.gps(1_000_000_000, 1_250_000_000, 37.0, 127.0, 4f)!!
    val local = Engine()
    local.use { engine ->
        check(runCatching { engine.push(gps) }.exceptionOrNull() is IllegalArgumentException)
        val empty = engine.push(Event(Kind.TICK, 0))
        check(empty.state == "unknown" && empty.verticalState == "unknown")
        check(empty.east == null && empty.msl == null && empty.up == null)
        val (fix, _, motion, end) = walk.map(engine::push)
        check(fix.source == "verified" && fix.east == 0.0 && fix.verticalError == 1.5)
        check(motion.state == "estimated" && !motion.synchronized && motion.xyz == null)
        check(end.east == 3.0 && end.north == 4.0 && end.localError == 0.5)
        check(end.localReferenceMs == 1000L && end.localMs == 2000L)
        check(end.verticalReferenceMs == 1000L && end.verticalMs == 2000L)
        check(end.verticalSource == "barometer" && end.verticalError!! > 1.5)
        check(end.verticalState == "estimated" && end.synchronized)
        check(abs(end.msl!! - 53.0368645) < 0.000001)
        check(abs(end.up!! - 3.0368645) < 0.000001)
        check(end.xyz == Triple(3.0, 4.0, end.up))
        check(end.display(2000).contains("3.00 m  /  4.00 m  /  3.04 m"))

        val stale = engine.push(Event(Kind.TICK, 7001))
        check(stale.latitude == null && stale.localMs == null && stale.up == null)
        val reset = engine.push(Event(Kind.RESET, 7500))
        check(reset.positionMs == null && reset.verticalMs == null)
        val buffered = engine.push(clock.pressure(7_400_000_000L, 7_800_000_000L, 1000f)!!)
        check(buffered.reason == "before reset" && buffered.up == null)
        val relative = engine.push(clock.pressure(8_000_000_000L, 8_100_000_000L, 1000f)!!)
        check(relative.east == null && relative.up == 0.0 && relative.msl == null)
        check(relative.verticalState == "relative" && relative.verticalMs == 8000L)
        val differentOrigins = engine.push(verifiedAnchor(8100, "37", "127", "2", "", "")!!)
        check(differentOrigins.synchronized && differentOrigins.xyz == null)
        val disabled = engine.push(Event(Kind.REVOKE, 8200))
        check(disabled.state == "disabled" && disabled.up == null)
        check(engine.push(walk.first().copy(measuredMs = 8300, receivedMs = 8300)).latitude == null)
    }
    local.close()
    check(runCatching { local.push(walk.first()) }.exceptionOrNull() is IllegalStateException)

    Engine().use { engine ->
        val walkSession = StraightWalk(1_000_000_000L, Stride(0.75, 90.0, 0.05, 5.0))
        engine.push(walk.first())
        for (i in 1..4) {
            val t = 1_000_000_000L + i * 500_000_000L
            val d = engine.push(walkSession.step(t, t, 1f)!!)
            check(d.state == "estimated" && abs(d.east!! - 0.75 * i) < 1e-10)
            check(abs(d.north!!) < 1e-10 && d.localError!! > 0.05 * i)
        }
    }

    Engine(comparison = true).use { engine ->
        for (event in walk) {
            check(runCatching { engine.push(event) }.exceptionOrNull() is IllegalArgumentException)
        }
        val result = engine.push(gps)
        check(result.source == "device GNSS" && result.positionMs == 1000L)
        check(result.latitude == 37.0 && result.horizontalError == 4.0 && result.msl == null)
        val late = engine.push(gps.copy(measuredMs = 2000, receivedMs = 8000))
        check(late.reason == "stale" && late.latitude == null)
    }
    println("Android JNI synthetic smoke test passed")
}
