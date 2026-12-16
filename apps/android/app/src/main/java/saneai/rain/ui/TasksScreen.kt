package saneai.rain.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.Briefs
import saneai.rain.Phone
import saneai.rain.RainApp
import uniffi.rain_core.TodoTask
import uniffi.rain_core.TaskSource
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** When a task is due, as the add and edit forms pick it. */
private sealed class Due {
    data object None : Due()
    data object Today : Due()
    data object Tomorrow : Due()
    data class Day(val day: LocalDate) : Due()

    fun day(): String? = when (this) {
        None -> null
        Today -> LocalDate.now().toString()
        Tomorrow -> LocalDate.now().plusDays(1).toString()
        is Day -> day.toString()
    }

    companion object {
        fun of(task: TodoTask): Due {
            val d = task.dueDay?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return None
            val today = LocalDate.now()
            return when (d) {
                today -> Today
                today.plusDays(1) -> Tomorrow
                else -> Day(d)
            }
        }
    }
}

private val shortDate = DateTimeFormatter.ofPattern("EEE, d MMM")
private val shortTime = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)

/** "Today", "Tomorrow", "Fri, 19 Dec". */
internal fun dayText(day: LocalDate): String {
    val today = LocalDate.now()
    return when (day) {
        today -> "Today"
        today.plusDays(1) -> "Tomorrow"
        today.minusDays(1) -> "Yesterday"
        else -> day.format(shortDate)
    }
}

internal fun timeText(at: Long): String =
    Instant.ofEpochSecond(at).atZone(ZoneId.systemDefault()).format(shortTime)

private fun detailOf(task: TodoTask, showDay: Boolean): String {
    val parts = mutableListOf<String>()
    val day = task.dueDay?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
    if (showDay && day != null) parts += dayText(day)
    task.dueAt?.let { parts += timeText(it) }
    when (task.source) {
        TaskSource.MAIL -> parts += "From mail"
        TaskSource.TEXT -> parts += "From a text"
        TaskSource.RAIN -> parts += "Added in chat"
        TaskSource.YOU -> {}
    }
    return parts.joinToString(" · ")
}

/** The round tick the Tasks page and the brief share. */
@Composable
internal fun Tick(done: Boolean, label: String, onToggle: () -> Unit) {
    val reduced = LocalReducedMotion.current
    val fill by animateColorAsState(if (done) Rain.ink else Rain.s1, tween(if (reduced) 0 else 200), label = "tick")
    val mark by animateFloatAsState(if (done) 1f else 0f, tween(if (reduced) 0 else 220, easing = RainEase), label = "mark")
    Box(
        Modifier
            .size(44.dp)
            .press(role = Role.Checkbox, haptic = true, onClick = onToggle)
            .semantics {
                contentDescription = label
                stateDescription = if (done) "Done" else "Not done"
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .size(26.dp)
                .clip(CircleShape)
                .background(fill)
                .border(2.dp, if (done) Rain.ink else Rain.line2, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                RainIcons.Check,
                null,
                tint = Rain.bg,
                modifier = Modifier
                    .size(16.dp)
                    .graphicsLayer {
                        alpha = mark
                        scaleX = 0.6f + 0.4f * mark
                        scaleY = 0.6f + 0.4f * mark
                    },
            )
        }
    }
}

/** One line of a list with a tick: title, a quiet detail line, tap for more. */
@Composable
internal fun TickRow(
    title: String,
    detail: String,
    done: Boolean,
    onToggle: () -> Unit,
    onOpen: (() -> Unit)? = null,
    late: Boolean = false,
    sources: List<String> = emptyList(),
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .then(if (onOpen != null) Modifier.press(onClick = onOpen) else Modifier)
            .padding(end = 8.dp, top = 2.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Tick(done, title, onToggle)
        HGap(6.dp)
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(
                title,
                color = if (done) Rain.muted else Rain.ink,
                fontSize = 17.sp,
                fontWeight = FontWeight.Bold,
                textDecoration = if (done) TextDecoration.LineThrough else null,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
            if (detail.isNotBlank() || sources.isNotEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SourceMarks(sources)
                    if (detail.isNotBlank()) {
                        Text(detail, color = if (late && !done) Rain.danger else Rain.muted, fontSize = 14.sp, maxLines = 2)
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DueChips(due: Due, onDue: (Due) -> Unit) {
    var picking by remember { mutableStateOf(false) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Chip("No date", due == Due.None) { onDue(Due.None) }
        Chip("Today", due == Due.Today) { onDue(Due.Today) }
        Chip("Tomorrow", due == Due.Tomorrow) { onDue(Due.Tomorrow) }
        Chip(if (due is Due.Day) due.day.format(shortDate) else "Pick a day", due is Due.Day) { picking = true }
    }
    if (picking) DayPicker(onPick = { onDue(Due.Day(it)); picking = false }, onClose = { picking = false })
}

@Composable
internal fun Chip(text: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier
            .press(role = Role.RadioButton, onClick = onClick)
            .clip(RoundedCornerShape(50))
            .background(if (selected) Rain.ink else Rain.s2)
            .padding(horizontal = 14.dp, vertical = 9.dp)
            .semantics { stateDescription = if (selected) "Chosen" else "" },
    ) {
        Text(text, color = if (selected) Rain.bg else Rain.ink, fontWeight = FontWeight.Bold, fontSize = 14.sp, maxLines = 1)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DayPicker(
    onPick: (LocalDate) -> Unit,
    onClose: () -> Unit,
    initial: LocalDate = LocalDate.now(),
    confirm: String = "Choose",
) {
    val state = rememberDatePickerState(
        initialSelectedDateMillis = initial.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
    )
    DatePickerDialog(
        onDismissRequest = onClose,
        confirmButton = {
            TextButton(onClick = {
                state.selectedDateMillis?.let { onPick(Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate()) } ?: onClose()
            }) { Text(confirm, color = Rain.ink, fontWeight = FontWeight.Bold) }
        },
        dismissButton = { TextButton(onClick = onClose) { Text("Cancel", color = Rain.ink) } },
        colors = DatePickerDefaults.colors(containerColor = Rain.s1),
    ) {
        DatePicker(
            state = state,
            colors = DatePickerDefaults.colors(
                containerColor = Rain.s1,
                selectedDayContainerColor = Rain.ink,
                selectedDayContentColor = Rain.bg,
                todayDateBorderColor = Rain.ink,
                todayContentColor = Rain.ink,
                dayContentColor = Rain.ink,
                weekdayContentColor = Rain.muted,
                titleContentColor = Rain.muted,
                headlineContentColor = Rain.ink,
                navigationContentColor = Rain.ink,
                yearContentColor = Rain.ink,
                currentYearContentColor = Rain.ink,
                selectedYearContainerColor = Rain.ink,
                selectedYearContentColor = Rain.bg,
            ),
        )
    }
}

@Composable
fun TasksScreen(app: RainApp, name: String, top: Dp, bottom: Dp) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var tasks by remember { mutableStateOf<List<TodoTask>?>(null) }
    var title by remember { mutableStateOf("") }
    var due by remember { mutableStateOf<Due>(Due.Today) }
    var showDone by remember { mutableStateOf(false) }
    var editing by remember { mutableStateOf<TodoTask?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    suspend fun reload() {
        io { app.core.tasks(true) }.onSuccess { tasks = it; error = null }.onFailure { error = it.friendly() }
    }
    LaunchedEffect(Unit) { reload() }
    val route by saneai.rain.Maps.plan.collectAsState()
    LaunchedEffect(Unit) { io { saneai.rain.Maps.load(app) } }

    fun act(block: () -> Unit) {
        scope.launch {
            io(block).onFailure { error = it.friendly() }
            reload()
            Briefs.stale.value = true
            saneai.rain.RainWidget.refresh(app)
        }
    }

    fun toggle(task: TodoTask) {
        // Ticks show at once; the list settles after the save.
        tasks = tasks?.map { if (it.id == task.id) it.copy(done = !task.done) else it }
        act { app.core.setTaskDone(task.id, !task.done) }
    }

    fun add() {
        val t = title.trim()
        if (t.isEmpty()) return
        title = ""
        act { app.core.addTask(t, "", due.day(), null) }
    }

    val today = LocalDate.now()
    val all = tasks.orEmpty()
    val open = all.filter { !it.done }
    val done = all.filter { it.done }.sortedByDescending { it.doneAt ?: 0 }
    fun dayOf(t: TodoTask) = t.dueDay?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
    val groups = listOf(
        "Overdue" to open.filter { dayOf(it)?.isBefore(today) == true },
        "Today" to open.filter { dayOf(it) == today },
        "Tomorrow" to open.filter { dayOf(it) == today.plusDays(1) },
        "Later" to open.filter { dayOf(it)?.isAfter(today.plusDays(1)) == true },
        "Someday" to open.filter { dayOf(it) == null },
    ).map { (label, list) -> label to list.sortedWith(compareBy({ dayOf(it) }, { it.dueAt ?: Long.MAX_VALUE }, { it.createdAt })) }

    PageList(top, bottom) {
        item {
            Card {
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    modifier = Modifier.fillMaxWidth(),
                    placeholder = { Text("Add a task", color = Rain.faint) },
                    singleLine = true,
                    shape = RoundedCornerShape(28.dp),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { add() }),
                    colors = fieldColors(),
                )
                DueChips(due) { due = it }
                Pill("Add task", onClick = { add() }, enabled = title.isNotBlank(), icon = RainIcons.Plus, height = 48.dp)
            }
        }
        item { ErrorLine(error) }
        if (route != null) {
            item(key = "route") {
                Pill(
                    (route?.stops?.size ?: 0).let { n -> "Show route · $n stop" + if (n == 1) "" else "s" },
                    onClick = { saneai.rain.Maps.showing.value = true },
                    kind = PillKind.Soft,
                    icon = RainIcons.Pin,
                    height = 48.dp,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        if (tasks != null && open.isEmpty()) {
            item {
                Card {
                    Text("Nothing on your list", color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 18.sp)
                    Note("Add one above, or tell $name in chat, like \"remind me to pay rent on the 5th\". To-dos found in your mail" + (if (Phone.readsTexts) " and texts" else "") + " show up here too.")
                }
            }
        }
        groups.filter { it.second.isNotEmpty() }.forEach { (label, list) ->
            item(key = "h-$label") { GroupLabel("$label · ${list.size}") }
            item(key = "g-$label") {
                Card {
                    list.forEach { task ->
                        TickRow(
                            title = task.title,
                            detail = detailOf(task, showDay = label == "Overdue" || label == "Later"),
                            done = task.done,
                            onToggle = { toggle(task) },
                            onOpen = { editing = task },
                            late = label == "Overdue",
                        )
                    }
                }
            }
        }
        if (done.isNotEmpty()) {
            item(key = "done-row") {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Pill(if (showDone) "Hide done" else "Done · ${done.size}", onClick = { showDone = !showDone }, kind = PillKind.Soft, height = 44.dp)
                    if (showDone) Pill("Clear done", onClick = { act { app.core.clearDoneTasks() } }, kind = PillKind.Outline, height = 44.dp)
                }
            }
            if (showDone) {
                item(key = "done-list") {
                    Card {
                        done.take(50).forEach { task ->
                            TickRow(task.title, detailOf(task, showDay = true), true, onToggle = { toggle(task) }, onOpen = { editing = task })
                        }
                    }
                }
            }
        }
    }

    editing?.let { task ->
        EditTask(
            task = task,
            onClose = { editing = null },
            onSave = { t, notes, d ->
                editing = null
                act { app.core.updateTask(task.id, t, notes, d.day(), if (d.day() == task.dueDay) task.dueAt else null) }
            },
            onDelete = {
                editing = null
                act { app.core.deleteTask(task.id) }
            },
            onOpenLink = task.link?.let { link -> { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(link))) } } },
        )
    }
}

@Composable
private fun EditTask(
    task: TodoTask,
    onClose: () -> Unit,
    onSave: (String, String, Due) -> Unit,
    onDelete: () -> Unit,
    onOpenLink: (() -> Unit)?,
) {
    var title by remember(task.id) { mutableStateOf(task.title) }
    var notes by remember(task.id) { mutableStateOf(task.notes) }
    var due by remember(task.id) { mutableStateOf(Due.of(task)) }
    AlertDialog(
        onDismissRequest = onClose,
        containerColor = Rain.s1,
        title = { Text("Task", color = Rain.ink, fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                OutlinedTextField(
                    value = title, onValueChange = { title = it }, modifier = Modifier.fillMaxWidth(),
                    label = { Text("What") }, colors = fieldColors(),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                )
                OutlinedTextField(
                    value = notes, onValueChange = { notes = it }, modifier = Modifier.fillMaxWidth(),
                    label = { Text("Notes") }, minLines = 2, colors = fieldColors(),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                )
                DueChips(due) { due = it }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (onOpenLink != null) {
                        Pill(if (task.source == TaskSource.MAIL) "Open mail" else "Open", onClick = onOpenLink, kind = PillKind.Outline, height = 44.dp)
                    }
                    Pill("Delete", onClick = onDelete, kind = PillKind.Danger, height = 44.dp, icon = RainIcons.Trash)
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onSave(title, notes, due) }, enabled = title.isNotBlank()) {
                Text("Save", color = Rain.ink, fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = { TextButton(onClick = onClose) { Text("Cancel", color = Rain.ink) } },
    )
}
