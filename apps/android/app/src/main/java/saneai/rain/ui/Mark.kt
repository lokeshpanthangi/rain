package saneai.rain.ui

import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/** The Companion's body, in a 100 box (mock-up, Dec 16). */
private const val BODY = "M94.41 50.00C94.38 48.84 94.30 47.68 94.18 46.52C94.06 45.37 93.89 44.22 93.70 43.08C93.50 41.94 93.26 40.80 92.99 39.68C92.72 38.56 92.41 37.44 92.06 36.33C91.72 35.23 91.34 34.13 90.93 33.05C90.52 31.96 90.07 30.89 89.58 29.83C89.09 28.78 88.57 27.73 87.99 26.72C87.42 25.70 86.81 24.70 86.14 23.74C85.47 22.79 84.75 21.85 83.98 20.98C83.21 20.11 82.38 19.27 81.50 18.50C80.63 17.72 79.70 17.01 78.74 16.35C77.79 15.69 76.78 15.09 75.77 14.53C74.75 13.98 73.71 13.49 72.66 13.02C71.61 12.56 70.55 12.14 69.49 11.75C68.43 11.36 67.36 11.01 66.29 10.67C65.22 10.34 64.15 10.04 63.08 9.75C62.00 9.47 60.93 9.21 59.85 8.97C58.77 8.73 57.69 8.51 56.60 8.32C55.51 8.13 54.42 7.96 53.32 7.83C52.22 7.69 51.11 7.57 50.00 7.50C48.89 7.42 47.77 7.36 46.64 7.35C45.52 7.34 44.39 7.35 43.25 7.41C42.12 7.47 40.98 7.56 39.84 7.70C38.71 7.84 37.56 8.01 36.43 8.24C35.30 8.46 34.16 8.73 33.04 9.05C31.91 9.37 30.79 9.73 29.70 10.16C28.60 10.58 27.52 11.06 26.47 11.60C25.42 12.15 24.39 12.75 23.42 13.42C22.45 14.09 21.51 14.83 20.65 15.64C19.79 16.44 18.98 17.32 18.24 18.24C17.51 19.17 16.85 20.16 16.26 21.18C15.66 22.20 15.15 23.27 14.68 24.34C14.22 25.41 13.83 26.52 13.47 27.62C13.11 28.71 12.81 29.82 12.53 30.91C12.25 32.00 12.01 33.09 11.77 34.17C11.54 35.24 11.33 36.31 11.13 37.37C10.93 38.43 10.74 39.48 10.56 40.53C10.37 41.58 10.20 42.62 10.02 43.67C9.85 44.72 9.68 45.76 9.52 46.81C9.36 47.87 9.20 48.93 9.05 50.00C8.91 51.07 8.76 52.15 8.64 53.26C8.51 54.36 8.39 55.47 8.30 56.60C8.21 57.74 8.13 58.89 8.09 60.06C8.05 61.23 8.03 62.42 8.05 63.63C8.08 64.84 8.13 66.06 8.24 67.30C8.36 68.53 8.51 69.78 8.74 71.02C8.97 72.27 9.25 73.52 9.62 74.75C9.99 75.97 10.43 77.20 10.97 78.36C11.51 79.52 12.14 80.66 12.86 81.72C13.59 82.77 14.42 83.78 15.32 84.68C16.23 85.57 17.24 86.39 18.31 87.11C19.37 87.83 20.52 88.44 21.69 88.97C22.86 89.50 24.09 89.92 25.32 90.28C26.55 90.63 27.81 90.89 29.06 91.10C30.31 91.31 31.57 91.43 32.80 91.52C34.04 91.61 35.27 91.63 36.48 91.62C37.68 91.61 38.88 91.55 40.04 91.47C41.21 91.39 42.36 91.27 43.48 91.14C44.61 91.01 45.71 90.85 46.80 90.68C47.88 90.51 48.95 90.32 50.00 90.13C51.05 89.94 52.08 89.74 53.11 89.54C54.14 89.34 55.15 89.13 56.17 88.93C57.18 88.72 58.18 88.52 59.20 88.31C60.21 88.10 61.22 87.89 62.24 87.68C63.27 87.47 64.29 87.25 65.34 87.02C66.38 86.79 67.43 86.56 68.49 86.30C69.56 86.03 70.64 85.76 71.71 85.43C72.79 85.11 73.89 84.76 74.96 84.35C76.03 83.93 77.11 83.48 78.14 82.95C79.18 82.42 80.20 81.83 81.16 81.16C82.13 80.50 83.05 79.76 83.92 78.97C84.78 78.18 85.59 77.31 86.34 76.41C87.10 75.50 87.79 74.54 88.42 73.55C89.06 72.56 89.64 71.52 90.17 70.47C90.69 69.41 91.17 68.33 91.59 67.23C92.02 66.13 92.39 65.01 92.72 63.88C93.05 62.75 93.32 61.61 93.56 60.46C93.79 59.31 93.97 58.15 94.11 56.99C94.25 55.83 94.35 54.66 94.40 53.49C94.45 52.33 94.45 51.16 94.41 50.00Z"

private val body: Path by lazy { PathParser().parsePathString(BODY).toPath() }

private val EyeInk = Color(0xFF161814)
private val BodyLight = Color(0xFFD6F0B2)
private val BodyDeep = Color(0xFF62A02E)
private val LeafRing = Color(0xFF9FD36A)

/**
 * What RAIN is doing, shown by the Companion's eyes and how it moves (Nani
 * picked the Companion, Dec 16). Each mood plays when it starts; Ready,
 * Listening, Thinking, Working, Waiting and Quiet keep a gentle loop.
 */
enum class Mood { Ready, Opening, Listening, Thinking, Working, Waiting, Done, Couldnt, Quiet }

internal enum class Eyes { Ready, Listen, Think, Work, Smile, Sad, Sleep }

/** One moment of the mark, in the 100 box. */
internal data class MarkFrame(
    val eyes: Eyes,
    val grow: Float = 1f,
    val scaleX: Float = 1f,
    val scaleY: Float = 1f,
    val turn: Float = 0f,
    val dx: Float = 0f,
    val dy: Float = 0f,
    val eyesDx: Float = 0f,
    val eyesOpen: Float = 1f,
    /** Leaf rings round the body: (scale, alpha). */
    val rings: List<Pair<Float, Float>> = emptyList(),
)

private fun wave(ms: Long, period: Long): Float = ((1 - cos(2 * PI * (ms % period) / period)) / 2).toFloat()

private fun ease(t: Float): Float {
    val x = t.coerceIn(0f, 1f)
    return x * x * (3 - 2 * x)
}

private fun mix(a: Float, b: Float, t: Float) = a + (b - a) * t

/** Keyframes at even steps, eased between. */
private fun keys(p: Float, vararg v: Float): Float {
    val q = p.coerceIn(0f, 1f) * (v.size - 1)
    val i = q.toInt().coerceAtMost(v.size - 2)
    return mix(v[i], v[i + 1], ease(q - i))
}

/** A blink every 4.2 s: the eyes close to a tenth and open in 250 ms. */
private fun blink(ms: Long): Float {
    val phase = ms % 4200
    if (phase < 3950) return 1f
    return 1f - 0.9f * sin(PI * (phase - 3950) / 250.0).toFloat()
}

/**
 * The mark [ms] after [mood] began. With [still], loops stand still and
 * one-off moves show their last frame, for less motion and small marks.
 */
internal fun markFrame(mood: Mood, ms: Long, still: Boolean = false): MarkFrame {
    val t = if (still) 0L else ms
    fun w(period: Long) = if (still) 0f else wave(t, period)
    val open = if (still) 1f else blink(t)
    return when (mood) {
        Mood.Ready -> (1 + 0.035f * w(4500)).let { MarkFrame(Eyes.Ready, scaleX = it, scaleY = it, eyesOpen = open) }
        Mood.Opening -> if (!still && ms < 1000) {
            MarkFrame(Eyes.Ready, grow = keys(ms / 1000f, 0f, 0.7f, 1.14f, 0.96f, 1f))
        } else {
            // Then on as Ready, starting with a blink.
            markFrame(Mood.Ready, if (still) 0L else ms - 1000 + 3950, still)
        }
        Mood.Listening -> MarkFrame(Eyes.Listen, turn = -6f, dy = 3f * w(1300), eyesOpen = open)
        Mood.Thinking -> MarkFrame(
            Eyes.Think,
            turn = if (still) 0f else mix(-3f, 3f, w(3000)),
            eyesDx = if (still) 0f else mix(-4f, 3f, w(2400)),
        )
        Mood.Working -> MarkFrame(
            Eyes.Work,
            dy = -5f * w(1100),
            eyesDx = if (still) 0f else mix(-2f, 2f, w(2200)),
        )
        Mood.Waiting -> {
            val rings = if (still) {
                listOf(1f to 0.85f)
            } else {
                (0..1).map { k ->
                    val p = ((t + k * 900) % 1800) / 1800f
                    (1f + 0.32f * p) to (0.85f * (1 - p))
                }
            }
            (1 + 0.03f * w(1800)).let { MarkFrame(Eyes.Listen, scaleX = it, scaleY = it, rings = rings, eyesOpen = open) }
        }
        Mood.Done -> {
            // One hop: squash, rise 14, land, settle. Then it stays smiling.
            val p = if (still) 1f else (ms / 1200f).coerceAtMost(1f)
            val up = if (p in 0.2f..0.5f) sin(PI * (p - 0.2f) / 0.3f).toFloat() else 0f
            MarkFrame(
                Eyes.Smile,
                scaleX = keys(p, 1f, 1.06f, 0.96f, 1.05f, 1f),
                scaleY = keys(p, 1f, 0.92f, 1.05f, 0.95f, 1f),
                dy = -14f * up,
            )
        }
        Mood.Couldnt -> {
            val p = if (still) 1f else (ms / 600f).coerceAtMost(1f)
            MarkFrame(Eyes.Sad, dx = keys(p, 0f, -5f, 5f, -4f, 3f, 0f), dy = 2f * ease(p))
        }
        Mood.Quiet -> (1 + 0.045f * w(6000)).let { MarkFrame(Eyes.Sleep, scaleX = it, scaleY = it) }
    }
}

/**
 * The Companion, RAIN's mark: a soft leaf-green pebble with two ink eyes.
 * With [color] it is drawn in that one colour with the eyes cut out, for
 * quiet places. With less motion asked for, or [moving] off, it holds still.
 */
@Composable
fun RainMark(
    size: Dp,
    modifier: Modifier = Modifier,
    mood: Mood = Mood.Ready,
    moving: Boolean = true,
    color: Color? = null,
    label: String? = null,
) {
    val still = LocalReducedMotion.current || !moving
    val clock = remember { mutableLongStateOf(0L) }
    LaunchedEffect(mood, still) {
        clock.longValue = 0L
        if (still) return@LaunchedEffect
        var start = -1L
        // An infinite animation: UI tests skip it, so the screen counts as idle.
        while (true) {
            withInfiniteAnimationFrameNanos { now ->
                if (start < 0) start = now
                clock.longValue = (now - start) / 1_000_000
            }
        }
    }
    val described = if (label != null) Modifier.semantics { contentDescription = label } else Modifier
    Canvas(
        modifier
            .size(size)
            .then(described)
            .then(if (color != null) Modifier.graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen } else Modifier),
    ) {
        // Read in the draw step only, so a moving mark redraws without recomposing.
        val f = markFrame(mood, clock.longValue, still)
        val k = minOf(this.size.width, this.size.height) / 100f
        translate((this.size.width - 100f * k) / 2f, (this.size.height - 100f * k) / 2f) {
            scale(k, k, pivot = Offset.Zero) { drawCompanion(f, color) }
        }
    }
}

private fun DrawScope.drawCompanion(f: MarkFrame, color: Color?) {
    scale(f.grow, f.grow, pivot = Offset(50f, 50f)) {
        f.rings.forEach { (s, a) ->
            drawCircle(LeafRing.copy(alpha = a), radius = 44f * s, center = Offset(50f, 50f), style = Stroke(3f))
        }
        translate(f.dx, f.dy) {
            rotate(f.turn, pivot = Offset(50f, 75f)) {
                scale(f.scaleX, f.scaleY, pivot = Offset(50f, 75f)) {
                    if (color != null) {
                        drawPath(body, color)
                    } else {
                        drawPath(body, Brush.linearGradient(listOf(BodyLight, BodyDeep), Offset(23f, 8f), Offset(77f, 92f)))
                    }
                    val ink = if (color != null) Color.Black else EyeInk
                    val blend = if (color != null) BlendMode.Clear else BlendMode.SrcOver
                    translate(f.eyesDx, 0f) {
                        val pivotY = when (f.eyes) { Eyes.Listen -> 45f; else -> 46f }
                        scale(1f, f.eyesOpen, pivot = Offset(52f, pivotY)) { drawEyes(f.eyes, ink, blend) }
                    }
                }
            }
        }
    }
}

private fun DrawScope.drawEyes(eyes: Eyes, ink: Color, blend: BlendMode) {
    fun oval(cx: Float, cy: Float, rx: Float, ry: Float) =
        drawOval(ink, Offset(cx - rx, cy - ry), Size(2 * rx, 2 * ry), blendMode = blend)
    when (eyes) {
        Eyes.Ready -> { oval(42f, 46f, 4.5f, 8.5f); oval(62f, 46f, 4.5f, 8.5f) }
        Eyes.Listen -> { oval(45f, 45f, 5f, 9.5f); oval(65f, 45f, 5f, 9.5f) }
        Eyes.Think -> { oval(50f, 39f, 4.5f, 4.5f); oval(65f, 39f, 4.5f, 4.5f) }
        Eyes.Work -> listOf(37f, 57f).forEach {
            drawRoundRect(ink, Offset(it, 45f), Size(10f, 4.4f), CornerRadius(2.2f), blendMode = blend)
        }
        Eyes.Smile -> listOf(42f, 62f).forEach {
            drawArc(ink, 180f, 180f, false, Offset(it - 6.5f, 43.5f), Size(13f, 13f), style = Stroke(4.5f, cap = StrokeCap.Round), blendMode = blend)
        }
        Eyes.Sad -> {
            rotate(-18f, pivot = Offset(42f, 49f)) { oval(42f, 49f, 4.3f, 7f) }
            rotate(18f, pivot = Offset(62f, 49f)) { oval(62f, 49f, 4.3f, 7f) }
        }
        Eyes.Sleep -> listOf(42f, 62f).forEach {
            drawArc(ink, 0f, 180f, false, Offset(it - 4.5f, 42.5f), Size(9f, 9f), style = Stroke(3.6f, cap = StrokeCap.Round), blendMode = blend)
        }
    }
}
