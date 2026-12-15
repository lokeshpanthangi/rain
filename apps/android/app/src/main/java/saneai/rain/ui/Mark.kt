package saneai.rain.ui

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

private val curl: Path by lazy { PathParser().parsePathString(CURL_PATH).toPath() }

/** Where the glyph sits in its 48 box, so it can be drawn centred and turn on its own middle. */
private val curlBounds by lazy { curl.getBounds() }

/** How the mark moves: still, breathing slowly, or spinning while RAIN thinks. */
enum class MarkMotion { Still, Idle, Thinking }

private val ThinkEase = CubicBezierEasing(0.45f, 0f, 0.25f, 1f)

/**
 * Thinking, one loop of 1.7 s: the mark turns a little as it shrinks to
 * nothing, waits a beat, then grows back with a small overshoot while it
 * finishes the turn. Nani picked this, "Shrink with a turn", Dec 15.
 * Returns scale and rotation for a point in the loop (0 to 1).
 */
internal fun thinkingFrame(p: Float): Pair<Float, Float> {
    fun seg(a: Float, b: Float) = ThinkEase.transform(((p - a) / (b - a)).coerceIn(0f, 1f))
    fun mix(from: Float, to: Float, t: Float) = from + (to - from) * t
    return when {
        p < 0.42f -> seg(0f, 0.42f).let { mix(1f, 0f, it) to mix(0f, -120f, it) }
        p < 0.54f -> 0f to -120f
        p < 0.82f -> seg(0.54f, 0.82f).let { mix(0f, 1.08f, it) to mix(-120f, -355f, it) }
        else -> seg(0.82f, 1f).let { mix(1.08f, 1f, it) to mix(-355f, -360f, it) }
    }
}

/**
 * The Curl, RAIN's mark: the glyph alone, no box, in ink. It breathes when
 * idle (1 to 1.045 over 4.5 s). While RAIN is thinking it shrinks to nothing
 * with a turn and grows back. With less motion asked for, it stays put, and
 * while thinking only fades gently in and out.
 */
@Composable
fun CurlMark(
    size: Dp,
    modifier: Modifier = Modifier,
    motion: MarkMotion = MarkMotion.Still,
    color: Color = Rain.ink,
    label: String? = null,
) {
    val reduced = LocalReducedMotion.current
    val move = if (reduced) MarkMotion.Still else motion
    // Only the motion in use runs, so a still mark costs nothing per frame.
    val loop: State<Float>? = if (move == MarkMotion.Thinking) thinking() else null
    val breathe: State<Float>? = if (move == MarkMotion.Idle) breath() else null
    val fade: State<Float>? = if (reduced && motion == MarkMotion.Thinking) fading() else null
    val described = if (label != null) Modifier.semantics { contentDescription = label } else Modifier
    Canvas(
        modifier
            .size(size)
            .then(described)
            .graphicsLayer {
                transformOrigin = TransformOrigin.Center
                loop?.let {
                    val (scale, turn) = thinkingFrame(it.value)
                    scaleX = scale
                    scaleY = scale
                    rotationZ = turn
                }
                fade?.let { alpha = it.value }
                breathe?.let {
                    scaleX = it.value
                    scaleY = it.value
                }
            },
    ) {
        // Centred on the canvas and a touch smaller than the box, so a turning
        // mark never pokes out of its space or sits off to one side.
        val b = curlBounds
        val w = this.size.width
        val h = this.size.height
        val fit = w * 0.9f / maxOf(b.width, b.height)
        withTransform({
            translate(w / 2f, h / 2f)
            scale(fit, fit, pivot = Offset.Zero)
            translate(-b.center.x, -b.center.y)
        }) { drawPath(curl, color) }
    }
}

@Composable
private fun thinking(): State<Float> = rememberInfiniteTransition(label = "thinking").animateFloat(
    initialValue = 0f,
    targetValue = 1f,
    animationSpec = infiniteRepeatable(tween(1700, easing = LinearEasing), RepeatMode.Restart),
    label = "loop",
)

@Composable
private fun fading(): State<Float> = rememberInfiniteTransition(label = "fade").animateFloat(
    initialValue = 1f,
    targetValue = 0.35f,
    animationSpec = infiniteRepeatable(tween(1200, easing = FastOutSlowInEasing), RepeatMode.Reverse),
    label = "alpha",
)

@Composable
private fun breath(): State<Float> = rememberInfiniteTransition(label = "breath").animateFloat(
    initialValue = 1f,
    targetValue = 1.045f,
    animationSpec = infiniteRepeatable(tween(2250, easing = FastOutSlowInEasing), RepeatMode.Reverse),
    label = "breathe",
)
