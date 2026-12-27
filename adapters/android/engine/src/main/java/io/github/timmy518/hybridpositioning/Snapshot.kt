package io.github.timmy518.hybridpositioning

private val states = listOf(
    "unknown", "confirmed", "estimated", "relative", "held", "disabled", "candidate"
)
private val reasons = listOf(
    "no anchor", "fix", "motion", "pressure", "tick", "reset", "revoked", "granted",
    "conflict", "stale", "out of order", "invalid", "gap exceeded", "error exceeded",
    "disabled", "future", "duplicate", "before reset", "altitude", "climb",
    "source excluded", "candidate", "vertical conflict", "awaiting fix"
)
private val sources = listOf(
    "verified", "satellite", "radio", "device GNSS", "system", "inertial", "barometer"
)

// Matches the fields array in bridge.c. Keep missing data distinct from a real zero.
class Snapshot internal constructor(fields: DoubleArray) {
    init { require(fields.size == 24) }

    private fun Double.present() = takeIf { isFinite() }
    private fun Double.name(names: List<String>) =
        present()?.let { names.getOrNull(it.toInt()) } ?: "—"

    val state = fields[0].name(states)
    val reason = fields[1].name(reasons)
    val source = fields[2].name(sources)
    val latitude = fields[3].present()
    val longitude = fields[4].present()
    val horizontalError = fields[5].present()
    val positionMs = fields[6].present()?.toLong()
    val east = fields[7].present()
    val north = fields[8].present()
    val localError = fields[9].present()
    val localMs = fields[10].present()?.toLong()
    val verticalState = fields[11].name(states)
    val verticalReason = fields[12].name(reasons)
    val verticalSource = fields[13].name(sources)
    val msl = fields[14].present()
    val up = fields[15].present()
    val verticalError = fields[16].present()
    val verticalMs = fields[17].present()?.toLong()
    val synchronized = fields[18] == 1.0
    val localReferenceMs = fields[19].present()?.toLong()
    val verticalReferenceMs = fields[20].present()?.toLong()
    val xyz = if (fields[21].isFinite()) Triple(fields[21], fields[22], fields[23]) else null
}
