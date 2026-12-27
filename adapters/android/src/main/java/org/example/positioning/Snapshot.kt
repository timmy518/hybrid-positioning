package org.example.positioning

import java.util.Locale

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
internal class Snapshot(fields: DoubleArray) {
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

    fun display(nowMs: Long, korean: Boolean = false): String {
        fun label(en: String, ko: String) = if (korean) ko else en
        fun Double?.meters() = this?.let { "%.2f m".format(Locale.US, it) } ?: "—"
        fun Double?.degrees() = this?.let { "%.6f°".format(Locale.US, it) } ?: "—"
        fun time(ms: Long?) = ms?.let {
            if (korean) "$it ms · ${nowMs - it} ms 전" else "$it ms · age ${nowMs - it} ms"
        } ?: "—"
        fun tag(value: String) = if (korean) labelsKo[value] ?: value else value
        val combined = xyz?.let { (x, y, z) ->
            "XYZ   ${x.meters()}  /  ${y.meters()}  /  ${z.meters()}"
        } ?: "XYZ   —"
        return buildString {
            appendLine(combined)
            appendLine("${label("Last event", "최근 판정")}   ${tag(reason)}")
            appendLine("XY   ${tag(state)} · ${tag(source)}")
            appendLine("WGS84   ${latitude.degrees()}, ${longitude.degrees()}")
            appendLine("${label("Error", "오차")} ${horizontalError.meters()} · ${time(positionMs)}")
            appendLine("${label("X east", "X 동쪽")} ${east.meters()}    ${label("Y north", "Y 북쪽")} ${north.meters()}")
            appendLine("${label("Local error", "상대 오차")} ${localError.meters()} · ${time(localMs)}")
            appendLine()
            appendLine("Z   ${tag(verticalState)} · ${tag(verticalSource)} · ${tag(verticalReason)}")
            appendLine("${label("Up", "상대 높이")} ${up.meters()}    ${label("MSL", "해발")} ${msl.meters()}")
            appendLine("${label("Error", "오차")} ${verticalError.meters()} · ${time(verticalMs)}")
            append(label("XY and Z synchronized", "수평·수직 시각 일치"))
            append(if (synchronized) label("   yes", "   예") else label("   no", "   아니요"))
        }
    }
}

private val labelsKo = mapOf(
    "unknown" to "미확인", "confirmed" to "확인", "estimated" to "추정", "relative" to "상대",
    "held" to "보류", "disabled" to "중지", "candidate" to "구역 후보", "no anchor" to "기준점 없음",
    "fix" to "위치 관측", "motion" to "이동", "pressure" to "기압", "tick" to "시간 경과",
    "reset" to "초기화", "revoked" to "동의 철회", "granted" to "허용", "conflict" to "충돌",
    "stale" to "만료", "out of order" to "역순", "invalid" to "유효하지 않음",
    "gap exceeded" to "단절 시간 초과", "error exceeded" to "오차 초과", "future" to "미래 시각",
    "duplicate" to "중복", "before reset" to "초기화 전", "altitude" to "고도 관측",
    "climb" to "수직 이동", "source excluded" to "제외된 출처", "vertical conflict" to "고도 충돌",
    "awaiting fix" to "후속 관측 대기", "verified" to "검증한 기준점", "satellite" to "위성",
    "radio" to "무선", "device GNSS" to "단말 GNSS", "system" to "시스템",
    "inertial" to "이동량", "barometer" to "기압계"
)
