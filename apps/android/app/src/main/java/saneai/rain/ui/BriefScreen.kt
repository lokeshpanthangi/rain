package saneai.rain.ui

import android.Manifest
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.Briefs
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.Phone
import saneai.rain.RainApp
import uniffi.rain_core.BriefItem
import uniffi.rain_core.BriefKind
import uniffi.rain_core.DayBrief
import uniffi.rain_core.RoutineResult
import uniffi.rain_core.SpendPeriod
import uniffi.rain_core.SpendSummary

/** How old the brief's look at mail and calendars may get before it looks again. */
private const val STALE_SECONDS = 60 * 60

/**
 * Today: a greeting, then one list of everything to do today (tasks,
 * events, reminders, to-dos found in mail and texts), each with a tick.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BriefScreen(
    app: RainApp,
    name: String,
    top: Dp,
    bottom: Dp,
    onConnections: () -> Unit,
    onTasks: () -> Unit,
    onTexts: () -> Unit = {},
    onBills: () -> Unit = {},
    onTrips: () -> Unit = {},
    /** Open a routine's own chat, to answer what it said. */
    onRoutineChat: (String) -> Unit = {},
    /** The day shown; null is today. */
    day: java.time.LocalDate? = null,
    onDay: (java.time.LocalDate?) -> Unit = {},
) {
    val shownDay = day?.takeIf { it != java.time.LocalDate.now() }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var brief by remember { mutableStateOf<DayBrief?>(null) }
    var looking by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var linked by remember { mutableStateOf(true) }
    var spend by remember { mutableStateOf<SpendSummary?>(null) }
    var results by remember { mutableStateOf<List<RoutineResult>>(emptyList()) }
    val stale by Briefs.stale.collectAsState()
    val phoneCalendar by app.prefs.phoneCalendar.collectAsState()
    val readTexts by app.prefs.readTexts.collectAsState()
    val now = minuteTick()

    suspend fun reload() {
        io {
            if (shownDay == null) app.core.dayBrief(Phone.today(app))
            else app.core.dayBriefOn(shownDay.toString(), Phone.on(app, shownDay))
        }.onSuccess { brief = it; error = null }.onFailure { error = it.friendly() }
        io { app.core.appLinks().any { it.linked } }.onSuccess { linked = it }
        // What routines said in the last day, so a missed notification isn't lost.
        if (shownDay == null) {
            io { app.core.routineResults(System.currentTimeMillis() / 1000 - 24 * 3600) }
                .onSuccess { results = it.take(5) }
        } else {
            results = emptyList()
        }
        if (shownDay == null && Phone.canReadTexts(app)) {
            io { app.core.spendSummary(AppTools(app), SpendPeriod.TODAY) }.onSuccess { spend = it }
        } else {
            spend = null
        }
    }

    fun look() {
        if (looking) return
        looking = true
        scope.launch {
            io { app.core.refreshBrief(Models.choice(app), OnDeviceModel, AppTools(app)) }.onFailure { error = it.friendly() }
            reload()
            looking = false
        }
    }

    LaunchedEffect(now, phoneCalendar, readTexts, shownDay) { reload() }
    // Read mail, calendars and texts again when the last look is old, or
    // when something the brief reads was just connected.
    LaunchedEffect(brief?.madeAt, stale) {
        val b = brief ?: return@LaunchedEffect
        if (shownDay != null) return@LaunchedEffect
        val old = b.madeAt?.let { System.currentTimeMillis() / 1000 - it > STALE_SECONDS } ?: true
        val hasSource = linked || Phone.canReadTexts(app)
        if (stale || (old && hasSource)) {
            Briefs.stale.value = false
            look()
        }
    }

    val askCalendar = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        app.prefs.setPhoneCalendar(ok)
    }

    fun toggle(item: BriefItem) {
        val b = brief ?: return
        brief = b.copy(items = b.items.map { if (it.key == item.key) it.copy(done = !item.done) else it })
        scope.launch {
            io { app.core.setBriefItemDone(b.day, item.key, !item.done) }.onFailure { error = it.friendly() }
            reload()
            saneai.rain.RainWidget.refresh(app)
        }
    }

    PageList(top, bottom) {
        item(key = "head") {
            Column(Modifier.padding(horizontal = 4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                // Plain text: the Today pill at the top opens the calendar.
                Text(
                    brief?.dateLine.orEmpty(),
                    color = Rain.muted,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(vertical = 4.dp),
                )
                Text(
                    brief?.greeting ?: " ",
                    color = Rain.ink,
                    fontSize = 32.sp,
                    fontWeight = FontWeight(800),
                    modifier = Modifier.semantics { heading() },
                )
                Text(brief?.summary.orEmpty(), color = Rain.ink2, fontSize = 17.sp)
            }
        }
        if (shownDay != null) item(key = "back") {
            Text(
                "Back to today",
                color = Rain.ink,
                fontWeight = FontWeight.Bold,
                fontSize = 15.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(50))
                    .background(Rain.s2)
                    .clickable { onDay(null) }
                    .padding(horizontal = 14.dp, vertical = 9.dp),
            )
        }
        if (shownDay == null) item(key = "look") {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(
                    Modifier
                        .press(enabled = !looking, onClick = { look() })
                        .padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    RainMark(22.dp, mood = if (looking) Mood.Thinking else Mood.Ready, moving = looking)
                    Text(
                        if (looking) "Looking at your day…" else "Look again",
                        color = Rain.ink,
                        fontWeight = FontWeight.Bold,
                        fontSize = 15.sp,
                    )
                }
                brief?.madeAt?.takeIf { !looking }?.let {
                    Text("Read at ${timeText(it)}", color = Rain.muted, fontSize = 14.sp)
                }
            }
        }
        brief?.note?.takeIf { it.isNotBlank() && !looking }?.let { note -> item(key = "note") { Note(note) } }
        item(key = "err") { ErrorLine(error) }
        if (results.isNotEmpty()) {
            item(key = "routines-head") { Note("From your scheduled tasks") }
            results.forEach { result ->
                item(key = "routine-" + result.routineId) {
                    Card(
                        Modifier
                            .clip(RoundedCornerShape(26.dp))
                            .clickable { onRoutineChat(result.conversationId) }
                            .semantics { contentDescription = result.title + ": " + result.text + ". Open its chat" },
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                result.title,
                                color = Rain.ink,
                                fontWeight = FontWeight.Bold,
                                fontSize = 15.sp,
                                maxLines = 1,
                                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Text(timeText(result.at), color = Rain.muted, fontSize = 14.sp)
                        }
                        Text(
                            result.text,
                            color = Rain.ink2,
                            fontSize = 15.sp,
                            maxLines = 3,
                            overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        val b = brief
        if (b != null) {
            val open = b.items.filter { !it.done }
            val done = b.items.filter { it.done }
            item(key = "todo") {
                Card {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(if (shownDay == null) "To do today" else "To do", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 19.sp, modifier = Modifier.weight(1f))
                        if (b.items.isNotEmpty()) Text("${done.size} of ${b.items.size} done", color = Rain.muted, fontSize = 14.sp)
                    }
                    if (b.items.isEmpty()) {
                        Note(
                            if (shownDay == null) "Nothing for today yet. Add a task, or ask $name to remind you of something."
                            else "Nothing on this day yet. Add a task for it, or ask $name to remind you.",
                        )
                    }
                    (open + done).forEach { item ->
                        TickRow(
                            title = item.title,
                            detail = detailOf(item),
                            done = item.done,
                            late = item.overdue,
                            sources = item.sources,
                            onToggle = { toggle(item) },
                            onOpen = item.link?.let { link ->
                                { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link))) } }
                            } ?: if (item.kind == BriefKind.TASK) onTasks else null,
                        )
                    }
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Pill("All tasks", onClick = onTasks, kind = PillKind.Soft, height = 44.dp, icon = RainIcons.Tasks, padH = 16.dp)
                        Pill("Bills", onClick = onBills, kind = PillKind.Soft, height = 44.dp, icon = RainIcons.Bill, padH = 16.dp)
                        Pill("Trips", onClick = onTrips, kind = PillKind.Soft, height = 44.dp, icon = RainIcons.Train, padH = 16.dp)
                    }
                }
            }
        }

        spend?.takeIf { it.spent > 0 || it.received > 0 }?.let { s ->
            item(key = "spend") {
                Card(Modifier.press(onClick = onTexts)) {
                    Text("Money today", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 19.sp)
                    Text("${rupees(s.spent)} spent" + if (s.received > 0) " · ${rupees(s.received)} in" else "", color = Rain.ink, fontSize = 17.sp)
                    s.byCategory.take(3).takeIf { it.isNotEmpty() }?.let { cats ->
                        Note(cats.joinToString(" · ") { "${it.name} ${rupees(it.amount)}" })
                    }
                }
            }
        }

        if (!linked || !phoneCalendar) {
            item(key = "bring") {
                Card {
                    Text("Bring in more of your day", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 19.sp)
                    Note("$name reads only what you turn on, from this phone. Nothing goes to a server of ours.")
                    if (!phoneCalendar) {
                        Pill("Use this phone's calendar", onClick = {
                            if (Phone.calendarAllowed(context)) app.prefs.setPhoneCalendar(true)
                            else askCalendar.launch(Manifest.permission.READ_CALENDAR)
                        }, kind = PillKind.Outline, height = 46.dp, icon = RainIcons.Calendar)
                    }
                    if (!linked) {
                        Pill("Connect mail and calendar", onClick = onConnections, kind = PillKind.Outline, height = 46.dp, icon = RainIcons.Mail)
                    }
                }
            }
        }
    }
}

private fun detailOf(item: BriefItem): String {
    val parts = mutableListOf<String>()
    // Events already say "10:30 to 11:00" in their detail.
    if (item.kind != BriefKind.EVENT && !item.overdue) item.at?.let { parts += timeText(it) }
    if (item.detail.isNotBlank()) parts += item.detail
    return parts.joinToString(" · ")
}
