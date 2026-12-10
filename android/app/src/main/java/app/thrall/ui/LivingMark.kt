package app.thrall.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.unit.Dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * Thrall's living mark (design system: LivingMark), as the desktop and web app draw it: a dot
 * grid that shows what Thrall is doing. Unleashed, it's Thrall himself: his helmet, unleashed in
 * front of you when it's switched on, then resting Unbound (broken chain stubs, violet seams).
 * [activity] is `idle`, `thinking`, `tool`, `waiting`, `done` or `failed`.
 */
@Composable
fun LivingMark(activity: String, size: Dp, unleashed: Boolean, modifier: Modifier = Modifier) {
    val t = LocalTokens.current
    var now by remember { mutableLongStateOf(0L) }
    val began = remember(activity) { System.currentTimeMillis() }
    // When it was switched on while showing: the unleashing plays from then.
    val was = remember { booleanArrayOf(unleashed) }
    val unleashedAt = remember { longArrayOf(-1L) }
    if (unleashed && !was[0]) unleashedAt[0] = System.currentTimeMillis()
    if (!unleashed) unleashedAt[0] = -1L
    was[0] = unleashed
    LaunchedEffect(activity, unleashed) {
        while (true) withFrameMillis { now = System.currentTimeMillis() }
    }
    Canvas(modifier.size(size)) {
        val px = this.size.minDimension
        val n = if (size.value < SMALL_BELOW_DP) SMALL_GRID else if (unleashed) UNLEASHED_GRID else LARGE_GRID
        val cell = 2f / n
        // Every dot a whole number of screen pixels wide, starting on a pixel, so none smear.
        val step = max(1, (px / n).toInt())
        val off = ((px.toInt() - step * n) / 2).toFloat()
        val square = step <= SQUARE_DOTS_UP_TO
        val time = (max(now, began) - began) / 1000f
        val since = if (unleashedAt[0] < 0) Float.POSITIVE_INFINITY else (max(now, unleashedAt[0]) - unleashedAt[0]) / 1000f
        val helmet = unleashed && activity != "done" && activity != "failed"
        for (i in 0 until n) for (j in 0 until n) {
            val u = -1f + cell * (i + 0.5f)
            val v = -1f + cell * (j + 0.5f)
            if (hypot(u, v) > 1f) continue
            val (kind, strength) = if (helmet) helmetDot(activity, u, v, time, cell, since) else markDot(activity, u, v, time, cell)
            val colour = when (kind) {
                Ink.OFF -> t.line
                Ink.INK -> t.ink
                Ink.ACC -> t.accent
                Ink.OK -> t.ok
                Ink.ERR -> t.danger
            }
            val alpha = if (kind == Ink.OFF) 1f else max(0.15f, min(1f, strength))
            if (square) {
                // One pixel of gap, the rest dot.
                val side = max(1, step - 1).toFloat()
                drawRect(colour, Offset(off + step * i, off + step * j), Size(side, side), alpha)
            } else {
                drawCircle(
                    color = colour,
                    radius = step * DOT_RADIUS,
                    center = Offset(off + step * (i + 0.5f), off + step * (j + 0.5f)),
                    alpha = alpha,
                )
            }
        }
    }
}

private enum class Ink { OFF, INK, ACC, OK, ERR }

private fun tMark(u: Float, v: Float, cell: Float): Boolean {
    val hw = max(0.13f, cell * 0.55f)
    return (abs(u) < 0.56f && v > -0.58f && v < -0.58f + 2 * hw) || (abs(u) < hw && v > -0.58f && v < 0.62f)
}

private fun seg(u: Float, v: Float, ax: Float, ay: Float, bx: Float, by: Float): Pair<Float, Float> {
    val dx = bx - ax
    val dy = by - ay
    val t = (((u - ax) * dx + (v - ay) * dy) / (dx * dx + dy * dy)).coerceIn(0f, 1f)
    return hypot(u - ax - t * dx, v - ay - t * dy) to t
}

/** The T in a ring and its states, as on the computer. */
private fun markDot(activity: String, u: Float, v: Float, t: Float, cell: Float): Pair<Ink, Float> {
    val mark = tMark(u, v, cell)
    val width = max(0.1f, cell * 0.6f)
    return when (activity) {
        "thinking" -> {
            val d = hypot(u, v)
            var best = 0f
            for (w in 0..1) {
                val r = ((t * 0.55f + w * 0.5f) % 1f) * 1.25f
                best = max(best, max(0f, 1 - abs(d - r) / 0.12f) * (1 - r / 1.4f))
            }
            if (best > 0.08f) Ink.ACC to best else if (mark) Ink.INK to 0.28f else Ink.OFF to 1f
        }
        "tool" -> if (hypot(u, v) > 0.84f) {
            val head = ((t * 3.2f) % (2 * PI.toFloat())) - PI.toFloat()
            val diff = (head - atan2(v, u) + 4 * PI.toFloat()) % (2 * PI.toFloat())
            if (diff < 2.2f) Ink.ACC to 1 - diff / 2.2f else Ink.OFF to 1f
        } else if (mark) Ink.INK to 0.55f else Ink.OFF to 1f
        "waiting" -> {
            val s = 0.45f + 0.55f * (0.5f + 0.5f * cos(t * 3.4f))
            if (mark) Ink.ACC to s else if (hypot(u, v) > 0.9f) Ink.ACC to s * 0.6f else Ink.OFF to 1f
        }
        "done" -> {
            val a = seg(u, v, -0.5f, 0.02f, -0.14f, 0.38f).first
            val b = seg(u, v, -0.14f, 0.38f, 0.52f, -0.34f).first
            if (a < width || b < width) Ink.OK to 1f else Ink.OFF to 1f
        }
        "failed" -> if (abs(u) < 0.46f && abs(v) < 0.46f && (abs(u - v) < width || abs(u + v) < width)) Ink.ERR to 1f else Ink.OFF to 1f
        else -> if (mark) Ink.ACC to 0.8f + 0.2f * sin(t * 1.2f) else Ink.OFF to 1f
    }
}

// ---------- the helmet (the same drawing as the web app's glyph.ts) ----------

private enum class Part { HELM, EYE, VISOR, SEAM, CHAIN, STUB }

private fun solid(u: Float, v: Float): Boolean {
    val dome = (u / 0.5f).pow(2) + ((v + 0.12f) / 0.62f).pow(2) <= 1f && v < 0.2f
    val half = 0.5f - ((v - 0.2f) / 0.35f) * 0.22f
    val face = v in 0.2f..0.55f && abs(u) <= half
    val pauldron = ((abs(u) - 0.56f) / 0.36f).pow(2) + ((v - 0.72f) / 0.2f).pow(2) <= 1f
    val collar = v in 0.55f..0.92f && abs(u) <= 0.62f
    return dome || face || pauldron || collar
}

private val CHAINS = listOf(
    floatArrayOf(-0.9f, 0.58f, 0.9f, 0.9f),
    floatArrayOf(0.9f, 0.58f, -0.9f, 0.9f),
    floatArrayOf(-0.62f, 0.6f, 0.62f, 0.6f),
)
private val STUBS = listOf(
    floatArrayOf(-0.3f, 0.6f, -0.36f, 0.86f),
    floatArrayOf(0.3f, 0.6f, 0.36f, 0.86f),
    floatArrayOf(-0.82f, 0.62f, -0.92f, 0.82f),
    floatArrayOf(0.82f, 0.62f, 0.92f, 0.82f),
)

private fun helmetPart(u: Float, x: Float, cell: Float, bound: Boolean): Part? {
    val v = x + HELMET_LIFT
    val line = max(0.06f, cell * 0.55f)
    val width = max(0.045f, cell * 0.5f)
    val near = { l: List<FloatArray> -> l.any { seg(u, v, it[0], it[1], it[2], it[3]).first < width } }
    if (bound && near(CHAINS)) return Part.CHAIN
    if (!bound && near(STUBS)) return Part.STUB
    if (!solid(u, v)) return null
    if (abs(v + 0.02f) < line * 0.9f && abs(u) < 0.36f) return Part.EYE
    if (abs(u) < line * 0.6f && v > 0.04f && v < 0.42f) return Part.VISOR
    val edge = max(0.05f, cell * 0.9f)
    val inner = solid(u - edge, v) && solid(u + edge, v) && solid(u, v - edge) && solid(u, v + edge)
    if (!inner || (abs(v - 0.56f) < line * 0.6f && abs(u) < 0.4f)) return Part.SEAM
    return Part.HELM
}

/** Unleashed: the unleashing ([since] seconds after it was switched on), then resting Unbound. */
private fun helmetDot(activity: String, u: Float, v: Float, t: Float, cell: Float, since: Float): Pair<Ink, Float> {
    val flicker = { k: Float -> 0.5f + 0.5f * sin(t * k + u * 13 + v * 7) }
    when {
        since < FOLD -> {
            val p = since / FOLD
            if (p < 0.5f && tMark(u, v, cell)) return Ink.ACC to 1 - p * 2
            val part = helmetPart(u, v, cell, true)
            return if (part != null && part != Part.CHAIN) Ink.INK to 0.15f + 0.6f * p else Ink.OFF to 1f
        }
        since < STRAIN -> {
            val straining = since >= BOUND
            val p = if (straining) (since - BOUND) / (STRAIN - BOUND) else 0f
            return when (helmetPart(u, v, cell, true)) {
                Part.CHAIN -> if (straining && flicker(40f) > 0.6f - p * 0.4f) Ink.ERR to 0.6f + 0.4f * p
                else Ink.INK to if (flicker(0f) > 0.5f) 0.95f else 0.6f
                Part.EYE -> Ink.ACC to 0.25f
                Part.SEAM -> if (straining) Ink.ACC to 0.2f + 0.5f * p * flicker(18f) else Ink.INK to 0.45f
                Part.VISOR -> Ink.INK to 0.4f
                null -> Ink.OFF to 1f
                else -> Ink.INK to 0.75f
            }
        }
        since < BURST -> {
            val p = (since - STRAIN) / (BURST - STRAIN)
            val was = helmetPart(u, v, cell, true)
            val now = helmetPart(u, v, cell, false)
            if (was == Part.CHAIN && now == null) return if (p < 0.6f) Ink.ACC to 1 - p / 0.6f else Ink.OFF to 1f
            if (was == Part.CHAIN && now != Part.STUB) return if (p < 0.7f) Ink.ERR to 1 - p else Ink.INK to 0.75f
            return when (now) {
                Part.EYE -> Ink.ACC to 0.3f
                Part.SEAM -> Ink.ACC to 0.6f
                null -> Ink.OFF to 1f
                else -> Ink.INK to 0.75f
            }
        }
    }
    val part = helmetPart(u, v, cell, false) ?: return Ink.OFF to 1f
    if (since < FLARE) {
        val p = (since - BURST) / (FLARE - BURST)
        if (part == Part.EYE) return Ink.ACC to 0.3f + 0.7f * p
        if (part == Part.HELM && abs(v + 0.09f) < 0.12f && abs(u) < 0.42f) return Ink.ACC to 0.6f * sin(p * PI.toFloat())
    }
    val base = when (part) {
        Part.EYE -> Ink.ACC to 0.85f + 0.15f * sin(t * 1.2f)
        Part.SEAM -> Ink.ACC to 0.3f + 0.2f * flicker(1.5f)
        Part.STUB -> Ink.INK to 0.75f
        Part.VISOR -> Ink.INK to 0.4f
        else -> Ink.INK to 0.8f
    }
    return when (activity) {
        "thinking" -> {
            val r = ((t * 0.6f) % 1f) * 1.3f
            val wave = max(0f, 1 - abs(hypot(u, v + 0.09f) - r) / 0.1f)
            if (wave > 0.15f) Ink.ACC to wave else if (part == Part.EYE) Ink.ACC to 0.6f else base.first to base.second * 0.6f
        }
        "tool" -> if (part == Part.SEAM || part == Part.STUB) {
            val head = ((t * 3.2f) % (2 * PI.toFloat())) - PI.toFloat()
            val diff = (head - atan2(v, u) + 4 * PI.toFloat()) % (2 * PI.toFloat())
            if (diff < 1.6f) Ink.ACC to 1 - diff / 1.6f else base.first to 0.25f
        } else base.first to base.second * 0.7f
        "waiting" -> if (part == Part.EYE || part == Part.SEAM) Ink.ACC to 0.45f + 0.55f * (0.5f + 0.5f * cos(t * 3.4f)) else base
        else -> base
    }
}

private const val LARGE_GRID = 25
private const val SMALL_GRID = 15
private const val UNLEASHED_GRID = 41
private const val SMALL_BELOW_DP = 48f
private const val DOT_RADIUS = 0.36f
private const val SQUARE_DOTS_UP_TO = 3
private const val HELMET_LIFT = 0.07f

// When each beat of the unleashing ends (seconds), as on the computer.
private const val FOLD = 0.6f
private const val BOUND = 1.3f
private const val STRAIN = 2.1f
private const val BURST = 2.7f
private const val FLARE = 3.3f

/** The mark's state for a chat's state (`working`, `waiting_for_you`, else idle). */
fun markActivity(state: String?): String = when (state) {
    "working" -> "thinking"
    "waiting_for_you" -> "waiting"
    else -> "idle"
}

