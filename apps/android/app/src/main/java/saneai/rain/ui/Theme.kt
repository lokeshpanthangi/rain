package saneai.rain.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Text
import androidx.compose.material3.Typography
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import saneai.rain.R

/**
 * The grey monsoon look (docs/DESIGN.md): mist ground, charcoal ink, and one
 * new-leaf green that means "this waits for you". No blue or violet in any
 * shade, anywhere; every colour role is set so none falls back to Material's
 * default purple.
 */
object Rain {
    val mist = Color(0xFFE9EBE6)
    val mistDeep = Color(0xFFDDE0D9)
    val paper = Color(0xFFF6F7F3)
    val ink = Color(0xFF161814)
    val inkSoft = Color(0xFF4F544B)
    val line = Color(0xFFC9CDC4)
    val accent = Color(0xFF9FD36A)
    val accentWash = Color(0xFFE8F5D8)
    val accentDeep = Color(0xFF44701C)
    val ok = Color(0xFF1F7A4D)
    val danger = Color(0xFFB3261E)
}

private val colors = lightColorScheme(
    primary = Rain.ink,
    onPrimary = Rain.paper,
    primaryContainer = Rain.mistDeep,
    onPrimaryContainer = Rain.ink,
    inversePrimary = Rain.accent,
    secondary = Rain.inkSoft,
    onSecondary = Rain.paper,
    secondaryContainer = Rain.mistDeep,
    onSecondaryContainer = Rain.ink,
    tertiary = Rain.accentDeep,
    onTertiary = Rain.paper,
    tertiaryContainer = Rain.accentWash,
    onTertiaryContainer = Rain.ink,
    background = Rain.mist,
    onBackground = Rain.ink,
    surface = Rain.mist,
    onSurface = Rain.ink,
    surfaceVariant = Rain.mistDeep,
    onSurfaceVariant = Rain.inkSoft,
    surfaceTint = Rain.ink,
    inverseSurface = Rain.ink,
    inverseOnSurface = Rain.paper,
    error = Rain.danger,
    onError = Rain.paper,
    errorContainer = Color(0xFFF6DCD9),
    onErrorContainer = Color(0xFF5C120D),
    outline = Color(0xFF8A8F85),
    outlineVariant = Rain.line,
    scrim = Color.Black,
    surfaceBright = Rain.paper,
    surfaceDim = Rain.mistDeep,
    surfaceContainerLowest = Rain.paper,
    surfaceContainerLow = Rain.paper,
    surfaceContainer = Color(0xFFEEF0EB),
    surfaceContainerHigh = Rain.mistDeep,
    surfaceContainerHighest = Color(0xFFD3D7CE),
)

@OptIn(ExperimentalTextApi::class)
private fun weight(w: Int) = Font(
    R.font.atkinson_hyperlegible_next,
    weight = FontWeight(w),
    variationSettings = FontVariation.Settings(FontVariation.weight(w)),
)

/** Atkinson Hyperlegible Next, from the one variable font in the app. */
val Atkinson = FontFamily(weight(400), weight(500), weight(600), weight(700))

private val typography = Typography().let { t ->
    fun TextStyle.f() = copy(fontFamily = Atkinson)
    Typography(
        displayLarge = t.displayLarge.f(),
        displayMedium = t.displayMedium.f(),
        displaySmall = t.displaySmall.f(),
        headlineLarge = t.headlineLarge.f(),
        headlineMedium = t.headlineMedium.f(),
        headlineSmall = t.headlineSmall.f(),
        titleLarge = t.titleLarge.f().copy(fontWeight = FontWeight.SemiBold),
        titleMedium = t.titleMedium.f().copy(fontWeight = FontWeight.SemiBold),
        titleSmall = t.titleSmall.f(),
        bodyLarge = t.bodyLarge.f().copy(fontSize = 17.sp, lineHeight = 25.sp),
        bodyMedium = t.bodyMedium.f(),
        bodySmall = t.bodySmall.f(),
        labelLarge = t.labelLarge.f().copy(fontWeight = FontWeight.SemiBold),
        labelMedium = t.labelMedium.f(),
        labelSmall = t.labelSmall.f(),
    )
}

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

@Composable
fun RainTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = colors, typography = typography, shapes = shapes, content = content)
}

/**
 * RAIN, all caps, with a slow shimmer across the AI letters only. Android's
 * own animation-scale setting (and "remove animations") slows or stops it.
 */
@Composable
fun Wordmark(modifier: Modifier = Modifier, size: Int = 22) {
    val shimmer = rememberInfiniteTransition(label = "wordmark")
    val x by shimmer.animateFloat(
        initialValue = -60f,
        targetValue = 120f,
        animationSpec = infiniteRepeatable(tween(2600, easing = LinearEasing), RepeatMode.Restart),
        label = "shimmer",
    )
    val brush = Brush.linearGradient(
        colors = listOf(Rain.accentDeep, Rain.accent, Rain.accentDeep),
        start = Offset(x, 0f),
        end = Offset(x + 60f, 0f),
        tileMode = TileMode.Clamp,
    )
    Text(
        text = buildAnnotatedString {
            append("R")
            withStyle(SpanStyle(brush = brush)) { append("AI") }
            append("N")
        },
        modifier = modifier,
        style = TextStyle(
            fontFamily = Atkinson,
            fontWeight = FontWeight.Bold,
            fontSize = size.sp,
            letterSpacing = 1.5.sp,
            color = Rain.ink,
        ),
    )
}
