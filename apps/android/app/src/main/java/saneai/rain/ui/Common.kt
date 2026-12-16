package saneai.rain.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.lifecycle.repeatOnLifecycle
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.layout.fillMaxSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.rain_core.RainException
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Run a core call off the main thread. */
suspend fun <T> io(block: () -> T): Result<T> = withContext(Dispatchers.IO) { runCatching(block) }

/** Text that can be shown as is: the core's own words, or a plain fallback. */
fun Throwable.friendly(): String {
    val text = when (this) {
        is RainException.Storage -> reason
        is RainException.InvalidInput -> reason
        is RainException.RateLimited -> reason
        is RainException.Model -> reason
        is RainException.Network -> reason
        is RainException.Callback -> reason
        is RainException.NotFound -> "That item no longer exists."
        is RainException.NoLocalModel -> "This phone has no on-device model. Pick another brain in Settings."
        else -> null
    }
    return text?.takeIf { it.isNotBlank() } ?: "Something went wrong. Try again."
}

private val timeOnly = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)
private val dateOnly = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)

/** "9:30 AM" today, otherwise the date. */
fun whenText(unixSeconds: Long): String {
    val at = Instant.ofEpochSecond(unixSeconds).atZone(ZoneId.systemDefault())
    return if (at.toLocalDate() == LocalDate.now()) at.format(timeOnly) else at.format(dateOnly)
}

/** "Mon, Dec 15 at 9:30 AM" style, for routine times. */
fun dateTimeText(unixSeconds: Long): String {
    val at = Instant.ofEpochSecond(unixSeconds).atZone(ZoneId.systemDefault())
    return at.format(dateOnly) + " at " + at.format(timeOnly)
}

/**
 * Click with the mock-up's press feedback: the thing shrinks to 95% while
 * held and springs back. No ripple, since the shape itself moves.
 */
@Composable
fun Modifier.press(
    enabled: Boolean = true,
    role: Role = Role.Button,
    haptic: Boolean = false,
    onClick: () -> Unit,
): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val reduced = LocalReducedMotion.current
    val scale by animateFloatAsState(
        targetValue = if (pressed && !reduced) 0.95f else 1f,
        animationSpec = tween(160, easing = RainEase),
        label = "press",
    )
    val feedback = LocalHapticFeedback.current
    return this
        .graphicsLayer {
            scaleX = scale
            scaleY = scale
        }
        .clickable(source, indication = null, enabled = enabled, role = role) {
            if (haptic) feedback.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            onClick()
        }
}

enum class PillKind { Ink, Outline, Go, Danger, Soft }

/** The app's one button shape: a full pill. Ink for the main step, green only for a yes. */
@Composable
fun Pill(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: PillKind = PillKind.Ink,
    enabled: Boolean = true,
    height: Dp = 52.dp,
    icon: ImageVector? = null,
    padH: Dp = 22.dp,
) {
    val c = Rain.c
    val (bg, fg, edge) = when (kind) {
        PillKind.Ink -> Triple(c.ink, c.bg, null)
        PillKind.Outline -> Triple(c.s1, c.ink, c.line)
        PillKind.Go -> Triple(Go, OnGo, null)
        PillKind.Danger -> Triple(c.s1, c.danger, c.line)
        PillKind.Soft -> Triple(c.s3, c.ink, null)
    }
    val shape = RoundedCornerShape(50)
    Row(
        modifier
            .press(enabled = enabled, haptic = kind == PillKind.Go, onClick = onClick)
            .heightIn(min = height)
            .clip(shape)
            .background(if (enabled) bg else c.s2)
            .then(if (edge != null) Modifier.border(1.dp, edge, shape) else Modifier)
            .padding(horizontal = padH),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        val color = if (enabled) fg else c.faint
        if (icon != null) Icon(icon, null, tint = color, modifier = Modifier.size(20.dp))
        // One line, never squeezed: a pill is as wide as its label.
        Text(text, color = color, fontWeight = Heavy, fontSize = 17.sp, maxLines = 1, softWrap = false)
    }
}

// The older names, so every screen gets the pill.
@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) =
    Pill(text, onClick, modifier, PillKind.Ink, enabled, height = 48.dp)

@Composable
fun QuietButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, danger: Boolean = false) =
    Pill(text, onClick, modifier, if (danger) PillKind.Danger else PillKind.Outline, height = 44.dp)

/** A round icon button: the drawer, close, Settings, Memory. */
@Composable
fun CircleButton(
    icon: ImageVector,
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 56.dp,
    fill: Color = Rain.s1,
    edge: Color? = Rain.line,
    tint: Color = Rain.ink,
    iconSize: Dp = 24.dp,
) {
    Box(
        modifier
            .size(size)
            .press(onClick = onClick)
            .clip(CircleShape)
            .background(fill)
            .then(if (edge != null) Modifier.border(1.dp, edge, CircleShape) else Modifier)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { Icon(icon, null, tint = tint, modifier = Modifier.size(iconSize)) }
}

/** A raised block of content: the mock-up's s1 surface, soft corners. */
@Composable
fun Card(
    modifier: Modifier = Modifier,
    edge: Boolean = false,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = Rain.s1,
        shape = RoundedCornerShape(26.dp),
        border = if (edge) BorderStroke(1.dp, Rain.line) else null,
    ) { Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content) }
}

/** A settings group: rows on one rounded block, hairlines between them. */
@Composable
fun Group(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(24.dp))
            .background(Rain.group),
        content = content,
    )
}

/** A small caption over a group, like "Look" or "Brain". */
@Composable
fun GroupLabel(text: String) {
    Text(
        text,
        color = Rain.ink2,
        fontSize = 15.sp,
        // A heading of its own, so screen readers and searches find it
        // in the list rather than folded into the page around it.
        modifier = Modifier
            .padding(start = 18.dp, top = 14.dp, bottom = 6.dp)
            .semantics(mergeDescendants = true) { heading() },
    )
}

@Composable
fun RowLine() = HorizontalDivider(color = Rain.line, modifier = Modifier.padding(start = 18.dp))

/** One row in a group: an optional icon, a title, an optional line under it, and whatever sits at the end. */
@Composable
fun GroupRow(
    title: String,
    sub: String? = null,
    icon: ImageVector? = null,
    titleColor: Color = Rain.ink,
    onClick: (() -> Unit)? = null,
    end: @Composable RowScope.() -> Unit = {},
) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .heightIn(min = 58.dp)
            .padding(horizontal = 18.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (icon != null) Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(22.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = titleColor, fontWeight = FontWeight.Bold, fontSize = 17.sp)
            if (sub != null) Text(sub, color = Rain.muted, fontSize = 14.sp)
        }
        end()
    }
}

/** The mock-up's switch: a 52 by 32 track, ink when on, with a sliding knob. */
@Composable
fun Toggle(checked: Boolean, onChange: (Boolean) -> Unit, label: String? = null) {
    val c = Rain.c
    val x by animateDpAsState(if (checked) 24.dp else 4.dp, tween(260, easing = RainEase), label = "knob")
    val track by animateColorAsState(if (checked) c.ink else c.line2, tween(260), label = "track")
    val knob = if (checked) c.bg else c.knob
    Box(
        Modifier
            .size(52.dp, 32.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(track)
            .clickable(role = Role.Switch) { onChange(!checked) }
            .then(if (label != null) Modifier.semantics { contentDescription = label } else Modifier),
    ) {
        Box(
            Modifier
                .offset(x = x, y = 4.dp)
                .size(24.dp)
                .background(knob, CircleShape),
        )
    }
}

@Composable
fun ToggleRow(title: String, checked: Boolean, onChange: (Boolean) -> Unit, sub: String? = null, icon: ImageVector? = null) {
    GroupRow(title, sub, icon, onClick = { onChange(!checked) }) { Toggle(checked, onChange, title) }
}

/**
 * A page under the floating bars. The top bar already names the page, so
 * pages start with their content; [top] and [bottom] are the room the bars
 * take, plus a little air so nothing touches them.
 */
@Composable
fun PageList(top: Dp, bottom: Dp, content: LazyListScope.() -> Unit) {
    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = top + 22.dp, bottom = bottom + 24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        content = content,
    )
}

/** A rounded field on the field colour. */
@Composable
fun Field(
    value: String,
    onChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    secret: Boolean = false,
    singleLine: Boolean = true,
    minLines: Int = 1,
    keyboard: KeyboardType = KeyboardType.Text,
    label: String? = null,
) {
    val labelSlot: (@Composable () -> Unit)? = label?.let { l -> @Composable { Text(l) } }
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth(),
        placeholder = { Text(placeholder, color = Rain.faint) },
        label = labelSlot,
        singleLine = singleLine,
        minLines = minLines,
        visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(
            keyboardType = if (secret) KeyboardType.Password else keyboard,
            autoCorrectEnabled = !secret && keyboard == KeyboardType.Text,
        ),
        shape = if (singleLine) RoundedCornerShape(28.dp) else RoundedCornerShape(22.dp),
        colors = fieldColors(),
    )
}

@Composable
fun fieldColors() = OutlinedTextFieldDefaults.colors(
    focusedBorderColor = Rain.ink,
    unfocusedBorderColor = Rain.line2,
    focusedContainerColor = Rain.field,
    unfocusedContainerColor = Rain.field,
    cursorColor = Rain.ink,
    focusedLabelColor = Rain.ink,
    unfocusedLabelColor = Rain.muted,
    focusedTextColor = Rain.ink,
    unfocusedTextColor = Rain.ink,
)

@Composable
fun Note(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier = modifier, style = MaterialTheme.typography.bodyMedium, color = Rain.muted)
}

/**
 * The one signature mark: a new-leaf dot beside anything that waits for the
 * person's yes, with a slow ring that pulses out from it. Used nowhere else,
 * so it always means the same thing.
 */
@Composable
fun LeafDot(modifier: Modifier = Modifier, size: Dp = 8.dp) {
    val reduced = LocalReducedMotion.current
    val ring = if (reduced) null else rememberInfiniteTransition(label = "pulse").animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(2000), RepeatMode.Restart),
        label = "ring",
    )
    Box(
        modifier
            .size(size)
            .drawBehind {
                ring?.let {
                    val t = it.value
                    drawCircle(Go.copy(alpha = 0.55f * (1f - t)), radius = this.size.minDimension / 2 * (1f + 1.4f * t))
                }
                drawCircle(Go)
            },
    )
}

/** "Waits for your yes", in the green pill: a step that has stopped for the person. */
@Composable
fun WaitsForYou(text: String = "Waits for your yes", modifier: Modifier = Modifier) {
    Row(
        modifier
            .clip(RoundedCornerShape(50))
            .background(Rain.goWash)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        LeafDot()
        Text(text, fontWeight = FontWeight.Bold, fontSize = 14.sp, color = Rain.goInk)
    }
}

@Composable
fun ErrorLine(text: String?, modifier: Modifier = Modifier) {
    if (text != null) {
        Text(text, style = MaterialTheme.typography.bodyMedium, color = Rain.danger, modifier = modifier.padding(vertical = 4.dp))
    }
}

/** A circle with a letter, for a brain or a connection without a logo. */
@Composable
fun InitialTile(text: String, size: Dp = 40.dp, shape: Shape = CircleShape) {
    Box(
        Modifier
            .size(size)
            .clip(shape)
            .background(Rain.s3),
        contentAlignment = Alignment.Center,
    ) {
        Text(text.take(1).uppercase(), color = Rain.ink, fontWeight = Heavy, fontSize = (size.value * 0.42f).sp)
    }
}

/** Content colour for icons inside a block, matching the text. */
@Composable
fun Inked(color: Color = Rain.ink, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalContentColor provides color, content = content)

@Composable
fun Gap(h: Dp) = Spacer(Modifier.height(h))

@Composable
fun HGap(w: Dp) = Spacer(Modifier.width(w))

/**
 * The time now in unix seconds, updated each minute while the screen is in
 * front and again whenever the app comes back, so lists of things with a
 * time (reminders, today's events) drop what has passed.
 */
@Composable
fun minuteTick(): Long {
    var now by androidx.compose.runtime.remember { androidx.compose.runtime.mutableLongStateOf(System.currentTimeMillis() / 1000) }
    val owner = androidx.lifecycle.compose.LocalLifecycleOwner.current
    androidx.compose.runtime.LaunchedEffect(owner) {
        owner.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.RESUMED) {
            while (true) {
                val ms = System.currentTimeMillis()
                now = ms / 1000
                kotlinx.coroutines.delay(60_000 - ms % 60_000 + 50)
            }
        }
    }
    return now
}

/** "₹1,23,456" or "₹250.50", from paise. */
fun rupees(paise: Long): String {
    val format = java.text.NumberFormat.getCurrencyInstance(java.util.Locale.forLanguageTag("en-IN"))
    format.maximumFractionDigits = if (paise % 100 == 0L) 0 else 2
    format.minimumFractionDigits = if (paise % 100 == 0L) 0 else 2
    return format.format(paise / 100.0)
}

/** "1.0.0 Beta": the version, as the person sees it. */
val shownVersion: String = saneai.rain.BuildConfig.VERSION_NAME.replace("-beta", " Beta")
