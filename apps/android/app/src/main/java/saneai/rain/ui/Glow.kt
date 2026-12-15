package saneai.rain.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * A soft light round whatever Mira is using right now, in the space's own
 * colour: a halo that breathes, and a ring. With reduced motion it holds
 * still. [corner] is the shape's corner radius; a circle passes half its size.
 */
fun Modifier.agentGlow(on: Boolean, color: Color, corner: Dp, spread: Dp = 10.dp): Modifier = composed {
    val reduced = LocalReducedMotion.current
    val shown by animateFloatAsState(if (on) 1f else 0f, tween(if (reduced) 0 else 320), label = "glow")
    val pulse = if (on && !reduced) {
        val t = rememberInfiniteTransition(label = "glow pulse")
        t.animateFloat(0.55f, 1f, infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Reverse), label = "pulse").value
    } else {
        1f
    }
    if (shown == 0f) return@composed this
    drawBehind {
        val s = spread.toPx() * (0.6f + 0.4f * pulse)
        val r = corner.toPx()
        // The halo: a few widening rounded rings, fading out.
        for (i in 4 downTo 1) {
            val grow = s * i / 4f
            drawRoundRect(
                color = color.copy(alpha = 0.10f * shown * pulse),
                topLeft = Offset(-grow, -grow),
                size = Size(size.width + 2 * grow, size.height + 2 * grow),
                cornerRadius = CornerRadius(r + grow),
            )
        }
        drawRoundRect(
            brush = Brush.linearGradient(listOf(color, color.copy(alpha = 0.6f), color)),
            topLeft = Offset(-1.5.dp.toPx(), -1.5.dp.toPx()),
            size = Size(size.width + 3.dp.toPx(), size.height + 3.dp.toPx()),
            cornerRadius = CornerRadius(r + 1.5.dp.toPx()),
            style = Stroke(width = 2.5.dp.toPx()),
            alpha = shown * (0.7f + 0.3f * pulse),
        )
    }
}

/** The colour Mira glows in: the space's own, or the app's green in a plain one. */
@Composable
fun glowColor(space: String?): Color = spaceShade(space)?.dot ?: Rain.accent
