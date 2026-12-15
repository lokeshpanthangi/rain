package saneai.rain.ui

import android.provider.Settings
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Text
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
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
 * One token set, two looks (docs/DESIGN.md and the phone mock-up). Stone and
 * charcoal, and one new-leaf green that only ever means "this waits for your
 * yes". No blue or violet in any shade; every Material role is set so none
 * falls back to Material's default purple.
 */
@Immutable
data class RainColors(
    val isDark: Boolean,
    val bg: Color,
    val s1: Color,
    val s2: Color,
    val s3: Color,
    val field: Color,
    val sheet: Color,
    val sheet2: Color,
    val group: Color,
    val drawer: Color,
    val line: Color,
    val line2: Color,
    val line3: Color,
    val ink: Color,
    val ink2: Color,
    val muted: Color,
    val faint: Color,
    val knob: Color,
    val goInk: Color,
    val goWash: Color,
    val danger: Color,
    val scrim: Color,
)

/** The green itself, the same in both looks, and the ink that sits on it. */
val Go = Color(0xFF9FD36A)
val OnGo = Color(0xFF10120E)

val LightColors = RainColors(
    isDark = false,
    bg = Color(0xFFE9EBE6),
    s1 = Color(0xFFF7F8F4),
    s2 = Color(0xFFE1E4DC),
    s3 = Color(0xFFDCDFD6),
    field = Color(0xFFFFFFFF),
    sheet = Color(0xFFF3F4F0),
    sheet2 = Color(0xFFECEEE8),
    group = Color(0xFFFAFBF7),
    drawer = Color(0xFFF1F2ED),
    line = Color(0xFFD3D6CC),
    line2 = Color(0xFFC3C7BC),
    line3 = Color(0xFF9FA398),
    ink = Color(0xFF161814),
    ink2 = Color(0xFF383B34),
    muted = Color(0xFF585C53),
    faint = Color(0xFF6A6E64),
    knob = Color(0xFFFFFFFF),
    goInk = Color(0xFF44701C),
    goWash = Color(0xFFE3F2D1),
    danger = Color(0xFF9B2C1F),
    scrim = Color(0x52161814),
)

val DarkColors = RainColors(
    isDark = true,
    bg = Color(0xFF0D0E0C),
    s1 = Color(0xFF1C1D1A),
    s2 = Color(0xFF262724),
    s3 = Color(0xFF2E302B),
    field = Color(0xFF141513),
    sheet = Color(0xFF161715),
    sheet2 = Color(0xFF111210),
    group = Color(0xFF1F201D),
    drawer = Color(0xFF0A0B09),
    line = Color(0xFF2F312C),
    line2 = Color(0xFF3A3C36),
    line3 = Color(0xFF4A4C45),
    ink = Color(0xFFF1F2ED),
    ink2 = Color(0xFFC9CDC3),
    muted = Color(0xFFA9ADA3),
    faint = Color(0xFF8D9187),
    knob = Color(0xFFA9ADA3),
    goInk = Color(0xFF9FD36A),
    goWash = Color(0x249FD36A),
    danger = Color(0xFFF0907F),
    scrim = Color(0x99000000),
)

val LocalRainColors = staticCompositionLocalOf { LightColors }

/** True when the phone asks for less motion ("Remove animations"). */
val LocalReducedMotion = staticCompositionLocalOf { false }

/**
 * The colours of the current look. The older names (mist, paper, inkSoft,
 * accent…) map onto the mock-up's tokens so every screen follows the look.
 */
object Rain {
    val c: RainColors
        @Composable @ReadOnlyComposable get() = LocalRainColors.current
    val bg: Color @Composable @ReadOnlyComposable get() = c.bg
    val s1: Color @Composable @ReadOnlyComposable get() = c.s1
    val s2: Color @Composable @ReadOnlyComposable get() = c.s2
    val s3: Color @Composable @ReadOnlyComposable get() = c.s3
    val field: Color @Composable @ReadOnlyComposable get() = c.field
    val sheet: Color @Composable @ReadOnlyComposable get() = c.sheet
    val sheet2: Color @Composable @ReadOnlyComposable get() = c.sheet2
    val group: Color @Composable @ReadOnlyComposable get() = c.group
    val drawer: Color @Composable @ReadOnlyComposable get() = c.drawer
    val line: Color @Composable @ReadOnlyComposable get() = c.line
    val line2: Color @Composable @ReadOnlyComposable get() = c.line2
    val line3: Color @Composable @ReadOnlyComposable get() = c.line3
    val ink: Color @Composable @ReadOnlyComposable get() = c.ink
    val ink2: Color @Composable @ReadOnlyComposable get() = c.ink2
    val muted: Color @Composable @ReadOnlyComposable get() = c.muted
    val faint: Color @Composable @ReadOnlyComposable get() = c.faint
    val knob: Color @Composable @ReadOnlyComposable get() = c.knob
    val goInk: Color @Composable @ReadOnlyComposable get() = c.goInk
    val goWash: Color @Composable @ReadOnlyComposable get() = c.goWash
    val danger: Color @Composable @ReadOnlyComposable get() = c.danger
    val scrim: Color @Composable @ReadOnlyComposable get() = c.scrim

    // Older names, kept so every screen reads the current look.
    val mist: Color @Composable @ReadOnlyComposable get() = c.bg
    val mistDeep: Color @Composable @ReadOnlyComposable get() = c.s2
    val paper: Color @Composable @ReadOnlyComposable get() = c.s1
    val inkSoft: Color @Composable @ReadOnlyComposable get() = c.muted
    val accent: Color @Composable @ReadOnlyComposable get() = Go
    val accentWash: Color @Composable @ReadOnlyComposable get() = c.goWash
    val accentDeep: Color @Composable @ReadOnlyComposable get() = c.goInk
    val ok: Color @Composable @ReadOnlyComposable get() = c.goInk
}

/** The mock-up's one easing: quick out, soft landing. */
val RainEase = CubicBezierEasing(0.2f, 0.8f, 0.2f, 1f)

private fun scheme(t: RainColors): ColorScheme {
    val base = if (t.isDark) darkColorScheme() else lightColorScheme()
    return base.copy(
        primary = t.ink,
        onPrimary = t.bg,
        primaryContainer = t.s2,
        onPrimaryContainer = t.ink,
        inversePrimary = Go,
        secondary = t.muted,
        onSecondary = t.bg,
        secondaryContainer = t.s2,
        onSecondaryContainer = t.ink,
        tertiary = t.goInk,
        onTertiary = t.bg,
        tertiaryContainer = t.goWash,
        onTertiaryContainer = t.ink,
        background = t.bg,
        onBackground = t.ink,
        surface = t.bg,
        onSurface = t.ink,
        surfaceVariant = t.s2,
        onSurfaceVariant = t.muted,
        surfaceTint = t.ink,
        inverseSurface = t.ink,
        inverseOnSurface = t.bg,
        error = t.danger,
        onError = t.bg,
        errorContainer = t.s2,
        onErrorContainer = t.danger,
        outline = t.line3,
        outlineVariant = t.line,
        scrim = Color.Black,
        surfaceBright = t.s1,
        surfaceDim = t.bg,
        surfaceContainerLowest = t.field,
        surfaceContainerLow = t.s1,
        surfaceContainer = t.s1,
        surfaceContainerHigh = t.s2,
        surfaceContainerHighest = t.s3,
    )
}

@OptIn(ExperimentalTextApi::class)
private fun weight(w: Int) = Font(
    R.font.atkinson_hyperlegible_next,
    weight = FontWeight(w),
    variationSettings = FontVariation.Settings(FontVariation.weight(w)),
)

/** Atkinson Hyperlegible Next, from the one variable font in the app. */
val Atkinson = FontFamily(weight(400), weight(500), weight(600), weight(700), weight(800))

val Heavy = FontWeight(800)

private val typography = Typography().let { t ->
    fun TextStyle.f() = copy(fontFamily = Atkinson)
    Typography(
        displayLarge = t.displayLarge.f().copy(fontWeight = Heavy),
        displayMedium = t.displayMedium.f().copy(fontWeight = Heavy),
        displaySmall = t.displaySmall.f().copy(fontWeight = Heavy),
        headlineLarge = t.headlineLarge.f().copy(fontWeight = Heavy, fontSize = 34.sp, lineHeight = 38.sp),
        headlineMedium = t.headlineMedium.f().copy(fontWeight = Heavy, fontSize = 30.sp, lineHeight = 34.sp),
        headlineSmall = t.headlineSmall.f().copy(fontWeight = Heavy, fontSize = 24.sp, lineHeight = 28.sp),
        titleLarge = t.titleLarge.f().copy(fontWeight = Heavy, fontSize = 20.sp),
        titleMedium = t.titleMedium.f().copy(fontWeight = FontWeight.Bold, fontSize = 17.sp),
        titleSmall = t.titleSmall.f().copy(fontWeight = FontWeight.Bold, fontSize = 15.sp),
        bodyLarge = t.bodyLarge.f().copy(fontSize = 17.sp, lineHeight = 25.sp),
        bodyMedium = t.bodyMedium.f().copy(fontSize = 15.sp, lineHeight = 21.sp),
        bodySmall = t.bodySmall.f().copy(fontSize = 13.sp),
        labelLarge = t.labelLarge.f().copy(fontWeight = FontWeight.Bold, fontSize = 15.sp),
        labelMedium = t.labelMedium.f().copy(fontWeight = FontWeight.Bold),
        labelSmall = t.labelSmall.f(),
    )
}

private val shapes = Shapes(
    extraSmall = RoundedCornerShape(12.dp),
    small = RoundedCornerShape(20.dp),
    medium = RoundedCornerShape(24.dp),
    large = RoundedCornerShape(28.dp),
    extraLarge = RoundedCornerShape(32.dp),
)

/** Light, dark, or whatever the phone is set to. Picked in Settings. */
enum class Look(val label: String) { LIGHT("Light"), DARK("Dark"), PHONE("Phone") }

/**
 * How big the whole app draws: type and spacing together. The phone's own
 * text size still applies on top. Default sits a touch under the system size.
 */
enum class UiSize(val label: String, val scale: Float) { SMALL("Small", 0.88f), DEFAULT("Default", 0.94f), LARGE("Large", 1.06f) }

@Composable
fun isDarkLook(look: Look): Boolean = when (look) {
    Look.LIGHT -> false
    Look.DARK -> true
    Look.PHONE -> isSystemInDarkTheme()
}

@Composable
fun RainTheme(look: Look, size: UiSize = UiSize.DEFAULT, content: @Composable () -> Unit) {
    val colors = if (isDarkLook(look)) DarkColors else LightColors
    val context = LocalContext.current
    val reduced = remember {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }
    val phone = LocalDensity.current
    val scaled = Density(phone.density * size.scale, phone.fontScale)
    CompositionLocalProvider(LocalRainColors provides colors, LocalReducedMotion provides reduced, LocalDensity provides scaled) {
        MaterialTheme(colorScheme = scheme(colors), typography = typography, shapes = shapes, content = content)
    }
}

/**
 * RAIN, all caps, with a slow shimmer across the AI letters only. Still when
 * the phone asks for less motion.
 */
@Composable
fun Wordmark(modifier: Modifier = Modifier, size: Int = 22) {
    val reduced = LocalReducedMotion.current
    val dark = Rain.c.isDark
    val shimmer = rememberInfiniteTransition(label = "wordmark")
    val moving by shimmer.animateFloat(
        initialValue = -1f,
        targetValue = 2f,
        animationSpec = infiniteRepeatable(tween(2600, easing = LinearEasing), RepeatMode.Restart),
        label = "shimmer",
    )
    val px = size * 2.2f
    val x = if (reduced) px * 0.5f else moving * px
    val stops = if (dark) {
        listOf(Go, Color(0xFFE3F4CF), Go)
    } else {
        listOf(Color(0xFF44701C), Go, Color(0xFF44701C))
    }
    val brush = Brush.linearGradient(
        colors = stops,
        start = Offset(x - px * 0.5f, 0f),
        end = Offset(x + px * 0.5f, 0f),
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
            fontWeight = Heavy,
            fontSize = size.sp,
            letterSpacing = (size * 0.04f).sp,
            color = Rain.ink,
        ),
    )
}
