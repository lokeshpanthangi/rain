package saneai.rain.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RoutineWorker
import saneai.rain.RainApp
import saneai.rain.Reminders
import uniffi.rain_core.Reminder
import uniffi.rain_core.ReplyListener
import uniffi.rain_core.RoutineKind
import uniffi.rain_core.Routine

private val intervals = listOf(15u to "15 min", 60u to "Hourly", 1440u to "Daily")

private fun intervalText(minutes: UInt): String = when (minutes) {
    60u -> "Every hour"
    1440u -> "Every day"
    else -> "Every $minutes min"
}

private object Quiet : ReplyListener {
    override fun onText(text: String): Boolean = true
}

@Composable
fun RoutinesScreen(app: RainApp, name: String, top: Dp, bottom: Dp, onOpen: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var routines by remember { mutableStateOf<List<Routine>?>(null) }
    var title by remember { mutableStateOf("") }
    var prompt by remember { mutableStateOf("") }
    var every by remember { mutableStateOf(60u) }
    var running by remember { mutableStateOf<String?>(null) }
    var ran by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var reminders by remember { mutableStateOf<List<Reminder>>(emptyList()) }
    val remindersChanged by Reminders.changed.collectAsState()
    // A reminder leaves the list once its time has passed: read again each
    // minute and whenever the app comes back.
    val now = minuteTick()
    LaunchedEffect(remindersChanged, now) { io { app.core.reminders() }.onSuccess { reminders = it } }
    val upcoming = reminders.filter { it.dueAt > now }

    val askToNotify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    fun notifyAllowed(): Boolean =
        Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    suspend fun reload() {
        io { app.core.routines() }.onSuccess { routines = it }.onFailure { error = it.friendly() }
    }

    LaunchedEffect(Unit) { reload() }

    fun act(block: () -> Unit) {
        scope.launch {
            io(block).onSuccess {
                error = null
                reload()
                // A routine was added or changed: set the next alarm from the new times.
                RoutineWorker.now(context)
            }.onFailure { error = it.friendly() }
        }
    }

    PageList(top, bottom) {
            item { Note("$name runs these in the background and tells you with a notification. Each one keeps its own chat: Open chat shows it. Reminders you ask for show here until they go off.") }
            item {
                Card {
                    OutlinedTextField(
                        value = title,
                        onValueChange = { title = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Name") },
                        singleLine = true,
                        colors = fieldColors(),
                    )
                    OutlinedTextField(
                        value = prompt,
                        onValueChange = { prompt = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("What $name should do") },
                        minLines = 2,
                        colors = fieldColors(),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        intervals.forEach { (minutes, label) ->
                            FilterChip(
                                selected = every == minutes,
                                onClick = { every = minutes },
                                label = { Text(label) },
                                colors = FilterChipDefaults.filterChipColors(
                                    selectedContainerColor = Rain.ink,
                                    selectedLabelColor = Rain.bg,
                                    labelColor = Rain.ink,
                                ),
                            )
                        }
                    }
                    PrimaryButton("Add scheduled task", onClick = {
                        val t = title.trim()
                        val p = prompt.trim()
                        title = ""
                        prompt = ""
                        if (!notifyAllowed()) askToNotify.launch(Manifest.permission.POST_NOTIFICATIONS)
                        act { app.core.addRoutine(t, p, every) }
                    }, enabled = title.isNotBlank() && prompt.isNotBlank())
                }
            }
            item { ErrorLine(error) }
            if (upcoming.isNotEmpty()) {
                item { Note("Reminders") }
                items(upcoming, key = { "r-" + it.id }) { reminder ->
                    Card {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f)) {
                                Text(reminder.text, style = MaterialTheme.typography.titleMedium)
                                Text(reminderWhen(reminder), style = MaterialTheme.typography.labelSmall, color = Rain.muted)
                            }
                            QuietButton("Remove", onClick = {
                                scope.launch {
                                    io { app.core.deleteReminder(reminder.id) }
                                        .onSuccess { Reminders.sync(app) }
                                        .onFailure { error = it.friendly() }
                                }
                            }, danger = true)
                        }
                    }
                }
                item { Note("Scheduled tasks") }
            }
            val list = routines.orEmpty()
            if (routines != null && list.isEmpty()) {
                item { Note("Nothing scheduled yet.") }
            }
            items(list, key = { it.id }) { routine ->
                Card {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(routine.title, style = MaterialTheme.typography.titleMedium)
                            Text(
                                (if (routine.kind == RoutineKind.NOTIFY) "Notification · " else "$name does the work · ") +
                                    routine.rule +
                                    if (routine.enabled) ". Next: " + dateTimeText(routine.nextRunAt) else ". Paused",
                                style = MaterialTheme.typography.labelSmall,
                                color = Rain.muted,
                            )
                        }
                        Toggle(
                            checked = routine.enabled,
                            onChange = { on ->
                                act { app.core.updateRoutine(routine.id, routine.title, routine.prompt, routine.everyMinutes, on) }
                            },
                            label = "Run " + routine.title,
                        )
                    }
                    Text(routine.prompt, style = MaterialTheme.typography.bodyMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (running == routine.id) {
                            Note("Running…")
                        } else if (ran == routine.id) {
                            Note("Done")
                        } else {
                            QuietButton("Run now", onClick = {
                                running = routine.id
                                scope.launch {
                                    io { app.core.runRoutine(routine.id, Models.choice(app), Quiet, OnDeviceModel, AppTools(app)) }
                                        // It runs out of sight: its chat opens only from Open chat.
                                        .onSuccess { running = null; ran = routine.id; reload() }
                                        .onFailure { running = null; error = it.friendly(); reload() }
                                }
                            })
                        }
                        routine.conversationId?.let { chat -> QuietButton("Open chat", onClick = { onOpen(chat) }) }
                        QuietButton("Delete", onClick = { act { app.core.deleteRoutine(routine.id) } }, danger = true)
                    }
                }
            }
        }
}

/** When a reminder goes off: once, or how often, the next go and its end. */
internal fun reminderWhen(reminder: uniffi.rain_core.Reminder): String {
    val every = reminder.everyMinutes?.toInt() ?: return dateTimeText(reminder.dueAt)
    val often = when {
        every % 10080 == 0 -> if (every == 10080) "Every week" else "Every ${every / 10080} weeks"
        every % 1440 == 0 -> if (every == 1440) "Every day" else "Every ${every / 1440} days"
        every % 60 == 0 -> if (every == 60) "Every hour" else "Every ${every / 60} hours"
        else -> "Every $every min"
    }
    val end = when {
        every < 60 -> "until you're done"
        reminder.untilAt != null -> "until " + dateTimeText(reminder.untilAt!!)
        else -> "no end"
    }
    return "$often · next ${dateTimeText(reminder.dueAt)} · $end"
}
