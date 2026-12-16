package saneai.rain.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import saneai.rain.Phone
import saneai.rain.RainApp
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.TextStyle
import java.util.Locale

private val dayName = DateTimeFormatter.ofPattern("EEE, d MMM", Locale.getDefault())

/** "Fri, 18 Dec", for the Today pill when another day is shown. */
fun shortDay(day: LocalDate): String = day.format(dayName)

/**
 * The Today calendar: one month that slides down from under the top bar.
 * Today has a ring, the day shown is filled, and a dot marks each day with
 * something on it. Tap a day to show it; tap outside or swipe up to close.
 */
@Composable
fun DayCalendar(
    app: RainApp,
    open: Boolean,
    top: Dp,
    shown: LocalDate,
    onPick: (LocalDate) -> Unit,
    onClose: () -> Unit,
) {
    val reduced = LocalReducedMotion.current
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(
            visible = open,
            enter = if (reduced) EnterTransition.None else fadeIn(tween(200)),
            exit = if (reduced) ExitTransition.None else fadeOut(tween(200)),
        ) {
            // Tapping outside closes it.
            Box(
                Modifier
                    .fillMaxSize()
                    .background(Color.Black.copy(alpha = 0.18f))
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClickLabel = "Close the calendar",
                        onClick = onClose,
                    ),
            )
        }
        AnimatedVisibility(
            visible = open,
            enter = if (reduced) EnterTransition.None else slideInVertically(tween(420, easing = RainEase)) { -it } + fadeIn(tween(200)),
            exit = if (reduced) ExitTransition.None else slideOutVertically(tween(260, easing = RainEase)) { -it } + fadeOut(tween(200)),
        ) {
            Month(app, top, shown, onPick, onClose)
        }
    }
}

@Composable
private fun Month(app: RainApp, top: Dp, shown: LocalDate, onPick: (LocalDate) -> Unit, onClose: () -> Unit) {
    val today = LocalDate.now()
    var month by remember { mutableStateOf(YearMonth.from(shown)) }
    var busy by remember { mutableStateOf<Set<LocalDate>>(emptySet()) }
    LaunchedEffect(month) {
        val first = month.atDay(1)
        val last = month.atEndOfMonth()
        val zone = ZoneId.systemDefault()
        val days = mutableSetOf<LocalDate>()
        io { app.core.busyDays(first.toString(), last.toString()) }
            .onSuccess { list -> list.forEach { runCatching { days += LocalDate.parse(it) } } }
        io { Phone.calendar(app, first.atStartOfDay(zone).toEpochSecond(), last.plusDays(1).atStartOfDay(zone).toEpochSecond()) }
            .onSuccess { items ->
                items.forEach { item ->
                    item.startsAt?.let { days += java.time.Instant.ofEpochSecond(it).atZone(zone).toLocalDate() }
                }
            }
        busy = days
    }
    // Swiping up closes it; the month follows the finger until it does.
    var drag by remember { mutableFloatStateOf(0f) }
    val dragState = rememberDraggableState { delta -> drag = (drag + delta).coerceAtMost(0f) }
    Column(
        Modifier
            .padding(top = top + 8.dp, start = 12.dp, end = 12.dp)
            .fillMaxWidth()
            .graphicsLayer { translationY = drag }
            .draggable(
                dragState,
                Orientation.Vertical,
                onDragStopped = {
                    if (drag < -60f) onClose()
                    drag = 0f
                },
            )
            .clip(RoundedCornerShape(28.dp))
            .background(Rain.s1)
            .border(1.dp, Rain.line, RoundedCornerShape(28.dp))
            .padding(start = 14.dp, end = 14.dp, top = 12.dp, bottom = 10.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircleButton(RainIcons.Back, "Last month", { month = month.minusMonths(1) }, size = 44.dp, edge = null, iconSize = 20.dp)
            Text(
                month.month.getDisplayName(TextStyle.FULL, Locale.getDefault()) + " " + month.year,
                color = Rain.ink,
                fontWeight = FontWeight.Bold,
                fontSize = 17.sp,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            CircleButton(RainIcons.Forward, "Next month", { month = month.plusMonths(1) }, size = 44.dp, edge = null, iconSize = 20.dp)
        }
        // Monday first, as calendars in India are.
        Row(Modifier.fillMaxWidth()) {
            DayOfWeek.values().forEach { d ->
                Text(
                    d.getDisplayName(TextStyle.NARROW, Locale.getDefault()),
                    color = Rain.muted,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                    modifier = Modifier.weight(1f),
                )
            }
        }
        val lead = month.atDay(1).dayOfWeek.value - 1
        val count = month.lengthOfMonth()
        val rows = (lead + count + 6) / 7
        for (r in 0 until rows) {
            Row(Modifier.fillMaxWidth()) {
                for (c in 0 until 7) {
                    val n = r * 7 + c - lead + 1
                    Box(Modifier.weight(1f).height(46.dp), contentAlignment = Alignment.Center) {
                        if (n in 1..count) {
                            val day = month.atDay(n)
                            DayCell(
                                day = day,
                                isToday = day == today,
                                isShown = day == shown,
                                busy = day in busy,
                                onClick = { onPick(day) },
                            )
                        }
                    }
                }
            }
        }
        // A handle: the month swipes up to close.
        Box(
            Modifier
                .align(Alignment.CenterHorizontally)
                .padding(top = 2.dp)
                .width(36.dp)
                .height(4.dp)
                .clip(CircleShape)
                .background(Rain.line2),
        )
    }
}

@Composable
private fun DayCell(day: LocalDate, isToday: Boolean, isShown: Boolean, busy: Boolean, onClick: () -> Unit) {
    val ink = if (isShown) Rain.bg else Rain.ink
    Column(
        Modifier
            .size(42.dp)
            .clip(CircleShape)
            .then(if (isShown) Modifier.background(Rain.ink) else Modifier)
            .then(if (isToday && !isShown) Modifier.border(1.5.dp, Rain.ink, CircleShape) else Modifier)
            .press(role = Role.Button, onClick = onClick)
            .semantics {
                selected = isShown
                contentDescription = buildString {
                    append(day.format(DateTimeFormatter.ofPattern("EEEE, d MMMM", Locale.getDefault())))
                    if (isToday) append(", today")
                    if (busy) append(", has plans")
                }
            },
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            day.dayOfMonth.toString(),
            color = ink,
            fontSize = 15.sp,
            fontWeight = if (isToday || isShown) FontWeight.Bold else FontWeight.Normal,
        )
        Box(
            Modifier
                .padding(top = 2.dp)
                .size(4.dp)
                .clip(CircleShape)
                .background(if (busy) (if (isShown) Rain.bg else Rain.ink2) else Color.Transparent),
        )
    }
}
