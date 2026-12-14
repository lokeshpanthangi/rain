package saneai.rain.ui

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing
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

private val ThinkEase = CubicBezierEasing(0.55f, 0.15f, 0.45f, 0.85f)

/**
 * The Curl, RAIN's mark: the glyph alone, no box, in ink. It breathes when
 * idle (1 to 1.045 over 4.5 s) and turns once every 1.4 s on its own centre
 * while RAIN is thinking. Still when the phone asks for less motion.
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
    val turn: State<Float>? = if (move == MarkMotion.Thinking) spin() else null
    val breathe: State<Float>? = if (move == MarkMotion.Idle) breath() else null
    val described = if (label != null) Modifier.semantics { contentDescription = label } else Modifier
    Canvas(
        modifier
            .size(size)
            .then(described)
            .graphicsLayer {
                transformOrigin = TransformOrigin.Center
                turn?.let { rotationZ = it.value }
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
private fun spin(): State<Float> = rememberInfiniteTransition(label = "spin").animateFloat(
    initialValue = 0f,
    targetValue = 360f,
    animationSpec = infiniteRepeatable(tween(1400, easing = ThinkEase), RepeatMode.Restart),
    label = "turn",
)

@Composable
private fun breath(): State<Float> = rememberInfiniteTransition(label = "breath").animateFloat(
    initialValue = 1f,
    targetValue = 1.045f,
    animationSpec = infiniteRepeatable(tween(2250, easing = FastOutSlowInEasing), RepeatMode.Reverse),
    label = "breathe",
)
