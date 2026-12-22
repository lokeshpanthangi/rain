package saneai.rain.ui

import android.app.TimePickerDialog
import android.text.format.DateFormat
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import uniffi.rain_core.NudgeSettings
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import saneai.rain.RoutineWorker
import saneai.rain.Reminders
import saneai.rain.Rainmo
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import uniffi.rain_core.RainmoSettings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.Phone
import saneai.rain.RainApp
import uniffi.rain_core.UsageTotals
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

/** Light, Dark or Phone, as three segments with the current one raised. */
@Composable
fun LookPicker(look: Look, onLook: (Look) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(26.dp))
            .background(Rain.s2)
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Look.entries.forEach { option ->
            val here = option == look
            Row(
                Modifier
                    .weight(1f)
                    .press { onLook(option) }
                    .height(46.dp)
                    .clip(RoundedCornerShape(23.dp))
                    .background(if (here) Rain.s1 else Rain.s2)
                    .then(if (here) Modifier.border(1.dp, Rain.line2, RoundedCornerShape(23.dp)) else Modifier),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                val icon = when (option) {
                    Look.LIGHT -> RainIcons.Sun
                    Look.DARK -> RainIcons.Moon
                    Look.PHONE -> RainIcons.Phone
                }
                Icon(icon, null, tint = if (here) Rain.ink else Rain.muted, modifier = Modifier.size(18.dp))
                Text(option.label, color = if (here) Rain.ink else Rain.muted, fontWeight = FontWeight.Bold, fontSize = 15.sp)
            }
        }
    }
}

/** Small, Default or Large: the same segmented look as the Look picker. */
@Composable
fun SizePicker(size: UiSize, onSize: (UiSize) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(26.dp))
            .background(Rain.s2)
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        UiSize.entries.forEach { option ->
            val here = option == size
            Box(
                Modifier
                    .weight(1f)
                    .press { onSize(option) }
                    .height(46.dp)
                    .clip(RoundedCornerShape(23.dp))
                    .background(if (here) Rain.s1 else Rain.s2)
                    .then(if (here) Modifier.border(1.dp, Rain.line2, RoundedCornerShape(23.dp)) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                val px = when (option) { UiSize.SMALL -> 13; UiSize.DEFAULT -> 15; UiSize.LARGE -> 17 }
                Text(option.label, color = if (here) Rain.ink else Rain.muted, fontWeight = FontWeight.Bold, fontSize = px.sp)
            }
        }
    }
}

/** The assistant's name, saved in the core when the field loses its last change. */
@Composable
fun NameEditor(app: RainApp, name: String, onName: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var draft by remember(name) { mutableStateOf(name) }
    var error by remember { mutableStateOf<String?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Field(
            value = draft,
            onChange = { draft = it.take(32); error = null },
            placeholder = "RAIN",
            label = "Your assistant's name",
        )
        if (draft.trim() != name) {
            Pill("Save name", onClick = {
                val typed = draft
                scope.launch {
                    io { app.core.setAssistantName(typed.ifBlank { "RAIN" }) }
                        .onSuccess { saved -> draft = saved; onName(saved) }
                        .onFailure { error = it.friendly() }
                }
            }, height = 44.dp, kind = PillKind.Outline)
        }
        ErrorLine(error)
    }
}

/**
 * Which model answers and with which key: pick a kind, pick a model from a
 * short list (or type one), and one button that tests the choice with a tiny
 * request before saving it. Used in Settings and in setup; [onSaved] hears
 * when a choice is tested and saved, so setup can move on.
 */
@Composable
fun BrainSettings(app: RainApp, name: String, actionLabel: String = "Save", onSaved: () -> Unit = {}) {
    val scope = rememberCoroutineScope()
    var kind by rememberSaveable { mutableStateOf(Models.Kind.TRY) }
    var savedKind by rememberSaveable { mutableStateOf(Models.Kind.TRY) }
    var savedModel by rememberSaveable { mutableStateOf("") }
    var model by rememberSaveable { mutableStateOf("") }
    var other by rememberSaveable { mutableStateOf(false) }
    var address by rememberSaveable { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    var hasKey by remember { mutableStateOf(false) }
    var onDevice by remember { mutableStateOf("Checking…") }
    var busy by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    // A pick made before the saved choice loads wins over it. Saveable, so
    // scrolling Settings past this part doesn't undo an unsaved pick.
    var touched by rememberSaveable { mutableStateOf(false) }

    fun pick(next: Models.Kind) {
        kind = next
        val options = Models.options(next)
        model = when {
            next == savedKind -> savedModel
            options.isNotEmpty() -> options[1.coerceAtMost(options.size - 1)].id
            else -> ""
        }
        other = options.isNotEmpty() && options.none { it.id == model }
        key = ""
        hasKey = app.keys.has(Models.keyName(next))
        note = null
        error = null
    }

    LaunchedEffect(Unit) {
        io { Triple(Models.kind(app.core), Models.name(app.core), Models.address(app.core)) }
            .onSuccess { (k, n, a) ->
                savedKind = k
                savedModel = n
                if (!touched) {
                    address = a
                    pick(k)
                }
            }
            .onFailure { error = it.friendly() }
        io { OnDeviceModel.describe() }.onSuccess { onDevice = it }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            Models.Kind.entries.forEachIndexed { i, option ->
                if (i > 0) RowLine()
                GroupRow(title = option.label, sub = option.sub, onClick = { touched = true; pick(option) }) {
                    if (kind == option) Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                }
            }
        }

        when (kind) {
            Models.Kind.TRY -> Note("$name repeats what you say, so you can try the app without a model.")
            Models.Kind.PHONE -> {
                Group {
                    GroupRow(title = "Built into this phone", sub = "Google's Gemini Nano. $onDevice", onClick = { model = "" }) {
                        if (model.isBlank()) Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                    }
                }
                PhoneModelList(app, name, chosen = model) { model = it }
            }
            else -> {
                val options = Models.options(kind)
                if (options.isNotEmpty()) {
                    Group {
                        options.forEachIndexed { i, option ->
                            if (i > 0) RowLine()
                            GroupRow(title = option.name, sub = option.note, onClick = { model = option.id; other = false }) {
                                if (!other && model == option.id) {
                                    Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                                }
                            }
                        }
                        RowLine()
                        GroupRow(title = "Other model", sub = "Type its name", onClick = {
                            if (!other) model = ""
                            other = true
                        }) {
                            if (other) Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                        }
                    }
                }
                if (kind == Models.Kind.COMPATIBLE) {
                    Field(address, { address = it }, "https://…/v1/", label = "Address", keyboard = KeyboardType.Uri)
                }
                if (options.isEmpty() || other) {
                    Field(model, { model = it }, Models.placeholder(kind), label = "Model name", keyboard = KeyboardType.Uri)
                }
                Field(
                    key,
                    { key = it },
                    placeholder = if (hasKey) "Key saved. Type a new one to replace it" else "Paste your key",
                    label = if (kind == Models.Kind.COMPATIBLE) "Key, if your server needs one" else "Your key",
                    secret = true,
                    keyboard = KeyboardType.Password,
                )
                Note("Your key is locked in this phone's secure store. It is never saved with your chats, and messages go straight from this phone to the model.")
            }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Pill(if (busy) "Checking…" else actionLabel, enabled = !busy, onClick = save@{
                val chosen = kind
                val typedKey = key.trim()
                val chosenModel = model.trim()
                val chosenAddress = address.trim()
                error = null
                note = null
                val problem = when {
                    Models.needsKey(chosen) && typedKey.isEmpty() && !hasKey -> "Paste your key first."
                    Models.takesKey(chosen) && chosenModel.isEmpty() -> "Pick a model or type its name."
                    chosen == Models.Kind.COMPATIBLE && chosenAddress.isEmpty() -> "Type your server's address."
                    chosen == Models.Kind.PHONE && chosenModel.isEmpty() && onDevice.startsWith("This phone doesn't") ->
                        "This phone doesn't have a built-in model. Download one above, or pick a model with your own key."
                    else -> null
                }
                if (problem != null) {
                    error = problem
                    return@save
                }
                busy = true
                scope.launch {
                    io {
                        val useKey = typedKey.ifEmpty { app.keys.get(Models.keyName(chosen)).orEmpty() }
                        app.core.testModel(Models.choiceOf(chosen, chosenModel, chosenAddress, useKey))
                        if (typedKey.isNotEmpty()) app.keys.put(Models.keyName(chosen), typedKey)
                        Models.save(app.core, chosen, chosenModel, chosenAddress)
                    }.onSuccess {
                        busy = false
                        key = ""
                        savedKind = chosen
                        savedModel = chosenModel
                        hasKey = app.keys.has(Models.keyName(chosen))
                        note = if (Models.takesKey(chosen)) "It works. Saved." else "Saved."
                        onSaved()
                    }.onFailure {
                        busy = false
                        error = it.friendly()
                    }
                }
            }, height = 48.dp)
            if (Models.takesKey(kind) && hasKey && !busy) {
                Pill("Remove key", onClick = {
                    app.keys.put(Models.keyName(kind), null)
                    hasKey = false
                }, kind = PillKind.Danger, height = 48.dp, padH = 18.dp)
            }
        }
        note?.let { Text(it, color = Rain.muted, fontWeight = FontWeight.Bold) }
        ErrorLine(error)
    }
}

/** Everything in Settings, as the content of the sheet. */
@Composable
fun SettingsContent(
    app: RainApp,
    look: Look,
    onLook: (Look) -> Unit,
    name: String,
    onName: (String) -> Unit,
    onConnections: () -> Unit,
    bottom: Dp,
) {
    val readAloud by app.prefs.readAloud.collectAsState()
    var usage by remember { mutableStateOf<UsageTotals?>(null) }
    var told by remember { mutableStateOf("") }
    var showTold by remember { mutableStateOf(false) }

    LaunchedEffect(name) {
        io {
            val monthStart = LocalDate.now().withDayOfMonth(1).atStartOfDay(ZoneId.systemDefault()).toEpochSecond()
            app.core.usageSince(monthStart) to app.core.currentInstructions()
        }.onSuccess { (u, t) -> usage = u; told = t }
    }

    LazyColumn(
        Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = bottom),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        item { GroupLabel("Look") }
        item {
            LookPicker(look, onLook)
            Note("Phone follows your phone's light or dark setting.", Modifier.padding(start = 18.dp, top = 8.dp))
        }
        item { GroupLabel("Size") }
        item {
            val size by app.prefs.size.collectAsState()
            SizePicker(size) { app.prefs.setSize(it) }
            Note("Text and spacing together. Your phone's own text size still applies.", Modifier.padding(start = 18.dp, top = 8.dp))
        }
        item { GroupLabel("Name") }
        item { Card { NameEditor(app, name, onName) } }
        item { GroupLabel("Brain") }
        item { BrainSettings(app, name) }
        item { GroupLabel("When $name speaks") }
        item {
            Group {
                ToggleRow(
                    "Read replies aloud",
                    readAloud,
                    { app.prefs.setReadAloud(it) },
                    sub = "With your phone's own voice, on the phone. You can also hold any reply and tap Read aloud.",
                    icon = RainIcons.Speaker,
                )
                val suggest by app.prefs.suggest.collectAsState()
                ToggleRow(
                    "Reply suggestions",
                    suggest,
                    { app.prefs.setSuggest(it) },
                    sub = "A few short replies to tap under each answer, written by your model.",
                    icon = RainIcons.Chat,
                )
                val online by app.prefs.speechOnline.collectAsState()
                ToggleRow(
                    "Online speech to text",
                    online,
                    { app.prefs.setSpeechOnline(it) },
                    sub = "Off: the mic turns your words into text on the phone, and your voice stays here. On: when the phone has no offline speech for your language, its online speech service hears the mic.",
                    icon = RainIcons.Mic,
                )
            }
        }
        item { GroupLabel("In the background") }
        item { InTheBackground(app, name) }
        item { GroupLabel("Memory tidy (RAINMO)") }
        item { MemoryTidy(app, name) }
        item { GroupLabel("$name starts the talk") }
        item { OnItsOwn(app, name) }
        item { PlaceNudges(app, name) }
        item { GroupLabel("Apps and the internet") }
        item {
            Group {
                GroupRow("Connections", "Services and the internet $name can use", RainIcons.Apps, onClick = onConnections) {
                    Icon(RainIcons.Forward, null, tint = Rain.muted, modifier = Modifier.size(20.dp))
                }
                RowLine()
                AssistantRow(name)
            }
        }
        item { GroupLabel("This month") }
        item {
            Card {
                val u = usage
                if (u == null || u.calls == 0uL) {
                    Note("No model calls yet.")
                } else {
                    Text("${u.calls} replies, ${u.inputTokens + u.outputTokens} tokens", color = Rain.ink)
                    // Only replies with a known price add up to a cost; a
                    // month of free or unpriced models shows no dollar line.
                    if (u.unpricedCalls < u.calls) {
                        val dollars = u.costMicroUsd.toDouble() / 1_000_000
                        val cost = if (dollars < 0.01) "Under $0.01" else String.format(Locale.US, "About $%.2f", dollars)
                        Text(cost, color = Rain.ink)
                    }
                    if (u.unpricedCalls > 0uL) Note("${u.unpricedCalls} replies came from models $name has no price for.")
                }
            }
        }
        if (saneai.rain.Updates.available) {
            item { GroupLabel("Updates") }
            item { UpdatesGroup(app) }
        }
        item { GroupLabel("Privacy") }
        item {
            Group {
                GroupRow("Everything stays on this phone", "Chats, memory and scheduled tasks live here. There is no RAIN server.", RainIcons.Lock)
                RowLine()
                GroupRow(
                    "What $name is told",
                    if (showTold) "Tap to hide" else "The words read before every reply, then your memory notes",
                    RainIcons.Memory,
                    onClick = { showTold = !showTold },
                )
                if (showTold) {
                    Text(told, color = Rain.ink2, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 18.dp, vertical = 12.dp))
                }
            }
        }
        item {
            Column(
                Modifier.fillMaxWidth().padding(top = 24.dp, bottom = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RainMark(28.dp, moving = false, color = Rain.muted)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Wordmark(size = 16)
                    Text("by sane.ai", color = Rain.muted, fontSize = 14.sp)
                    Box(
                        Modifier
                            .clip(CircleShape)
                            .background(Rain.s3)
                            .padding(horizontal = 10.dp, vertical = 3.dp),
                    ) { Text(saneai.rain.ui.shownVersion, color = Rain.ink2, fontSize = 13.sp, fontWeight = FontWeight.Bold) }
                }
            }
        }
    }
}

/**
 * RAIN doesn't stay running: alarms and Android's scheduled work wake it.
 * The one thing to allow is alarms on the minute, on phones that ask.
 * Coming back to the app re-checks it.
 */
@Composable
private fun InTheBackground(app: RainApp, name: String) {
    val context = LocalContext.current
    var onTheMinute by remember { mutableStateOf(Reminders.exactAllowed(context)) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.currentStateFlow.collect {
            if (it == Lifecycle.State.RESUMED) {
                val exact = Reminders.exactAllowed(context)
                // Just allowed: set the alarms again, now exact.
                if (exact && !onTheMinute) {
                    Reminders.sync(app)
                    RoutineWorker.now(context)
                }
                onTheMinute = exact
            }
        }
    }
    if (!onTheMinute) {
        Group {
            GroupRow(
                "Ring reminders on time",
                "Allow alarms, or the phone may show reminders a few minutes late.",
                RainIcons.Routines,
                onClick = { Reminders.askExact(context) },
            ) { Icon(RainIcons.Forward, null, tint = Rain.muted, modifier = Modifier.size(20.dp)) }
        }
    }
    Note(
        "$name doesn't stay running and shows no notification while it waits. The phone wakes it for " +
            "reminders, scheduled tasks and your morning brief. Check-ins may come a few minutes late when the phone is resting.",
        Modifier.padding(start = 18.dp, top = 6.dp),
    )
}

/**
 * Messages RAIN starts on its own and the morning brief. The model decides
 * what to say from the day; these only set when it may speak and how often.
 */
@Composable
private fun OnItsOwn(app: RainApp, name: String) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var s by remember { mutableStateOf<NudgeSettings?>(null) }
    LaunchedEffect(Unit) { io { app.core.nudgeSettings() }.onSuccess { s = it } }
    val now = s ?: return

    fun save(next: NudgeSettings) {
        s = next
        scope.launch {
            io { app.core.setNudgeSettings(next) }.onSuccess {
                s = it
                // A new brief time: set the alarm for it.
                RoutineWorker.now(context)
            }
        }
    }
    fun pick(current: String, onPicked: (String) -> Unit) {
        val (h, m) = current.split(":").let { (it.getOrNull(0)?.toIntOrNull() ?: 8) to (it.getOrNull(1)?.toIntOrNull() ?: 0) }
        TimePickerDialog(context, { _, hh, mm -> onPicked(String.format(Locale.US, "%02d:%02d", hh, mm)) }, h, m, DateFormat.is24HourFormat(context)).show()
    }

    Group {
        ToggleRow(
            "Morning brief",
            now.briefEnabled,
            { save(now.copy(briefEnabled = it)) },
            sub = if (Phone.readsTexts) "Your to-do list for the day, from mail, calendar, texts and tasks." else "Your to-do list for the day, from mail, calendar and tasks.",
            icon = RainIcons.Sun,
        )
        if (now.briefEnabled) {
            RowLine()
            GroupRow("Brief at", timeLabel(context, now.briefAt), RainIcons.Bell, onClick = { pick(now.briefAt) { save(now.copy(briefAt = it)) } })
        }
        RowLine()
        ToggleRow(
            "Message me on my own",
            now.enabled,
            { save(now.copy(enabled = it)) },
            sub = "$name writes to you before events, at lunch and dinner, the evening before a trip, and whenever something in your day is worth it.",
            icon = RainIcons.Chat,
        )
        if (now.enabled) {
            RowLine()
            GroupRow(
                "Quiet hours",
                "${timeLabel(context, now.quietFrom)} to ${timeLabel(context, now.quietTo)}",
                RainIcons.Moon,
                onClick = { pick(now.quietFrom) { from -> pick(now.quietTo) { to -> save(now.copy(quietFrom = from, quietTo = to)) } } },
            )
            RowLine()
            GroupRow("Before events", if (now.leadMinutes == 0u) "Off" else "${now.leadMinutes} minutes before", RainIcons.Bell) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(0u, 10u, 30u).forEach { n -> Chip(if (n == 0u) "Off" else "$n", now.leadMinutes == n) { save(now.copy(leadMinutes = n)) } }
                }
            }
            RowLine()
            val meals = now.lunchAt.isNotEmpty() || now.dinnerAt.isNotEmpty()
            ToggleRow(
                "Lunch and dinner",
                meals,
                { on -> save(if (on) now.copy(lunchAt = "13:30", dinnerAt = "20:30") else now.copy(lunchAt = "", dinnerAt = "")) },
                sub = "$name checks in on whether you've eaten.",
                icon = RainIcons.Sun,
            )
            if (meals) {
                RowLine()
                GroupRow("Lunch at", if (now.lunchAt.isEmpty()) "Off" else timeLabel(context, now.lunchAt), RainIcons.Bell, onClick = { pick(now.lunchAt.ifEmpty { "13:30" }) { save(now.copy(lunchAt = it)) } })
                RowLine()
                GroupRow("Dinner at", if (now.dinnerAt.isEmpty()) "Off" else timeLabel(context, now.dinnerAt), RainIcons.Bell, onClick = { pick(now.dinnerAt.ifEmpty { "20:30" }) { save(now.copy(dinnerAt = it)) } })
            }
            RowLine()
            GroupRow("Looks at your day", if (now.heartbeatMinutes == 0u) "Off" else "Every ${now.heartbeatMinutes} minutes", RainIcons.Gauge) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(0u, 15u, 30u, 60u).forEach { n -> Chip(if (n == 0u) "Off" else "$n", now.heartbeatMinutes == n) { save(now.copy(heartbeatMinutes = n)) } }
                }
            }
            RowLine()
            GroupRow("Unasked messages", if (now.maxPerDay == 0u) "No limit" else "${now.maxPerDay} a day at most", RainIcons.Gauge) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    listOf(0u, 4u, 8u).forEach { n -> Chip(if (n == 0u) "No limit" else "$n", now.maxPerDay == n) { save(now.copy(maxPerDay = n)) } }
                }
            }
        }
    }
    Notebook(app, name)
    Note("Heads-ups ring on time when alarms are allowed. A look at your day calls your AI only when something changed.", Modifier.padding(start = 18.dp, top = 8.dp))
}

/** Mira's notebook (heartbeat.md): what she noted on her own wakes, to read and edit. */
@Composable
private fun Notebook(app: RainApp, name: String) {
    val scope = rememberCoroutineScope()
    var book by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { io { app.core.heartbeatNotebook() }.onSuccess { book = it } }
    val text = book ?: return
    val open = text.lines().count { it.trim().startsWith("- ") && !it.contains("[x]") }
    Group(Modifier.padding(top = 12.dp)) {
        GroupRow(
            "$name's notebook",
            if (open == 0) "Empty. $name writes here what can wait." else "$open open, from $name's own looks at your day",
            RainIcons.Chat,
            onClick = { editing = text },
        )
    }
    editing?.let { draft ->
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { editing = null },
            containerColor = Rain.s1,
            title = { Text("$name's notebook", color = Rain.ink, fontWeight = FontWeight.Bold) },
            text = {
                Field(
                    draft,
                    { editing = it },
                    "- [ ] A to-do (due 2026-12-24 09:00)\n- A note",
                    singleLine = false,
                    minLines = 6,
                )
            },
            confirmButton = {
                androidx.compose.material3.TextButton(onClick = {
                    val next = draft
                    editing = null
                    scope.launch {
                        io { app.core.setHeartbeatNotebook(next) }
                        io { app.core.heartbeatNotebook() }.onSuccess { book = it }
                    }
                }) { Text("Save", color = Rain.ink, fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                androidx.compose.material3.TextButton(onClick = { editing = null }) { Text("Cancel", color = Rain.ink2) }
            },
        )
    }
}

private fun timeLabel(context: android.content.Context, hm: String): String {
    val parts = hm.split(":")
    val t = java.time.LocalTime.of(parts.getOrNull(0)?.toIntOrNull() ?: 0, parts.getOrNull(1)?.toIntOrNull() ?: 0)
    val pattern = if (DateFormat.is24HourFormat(context)) "HH:mm" else "h:mm a"
    return t.format(java.time.format.DateTimeFormatter.ofPattern(pattern, Locale.getDefault()))
}


/** Assistant mode: whether holding the home button opens RAIN, and the way to change it. */
@Composable
private fun AssistantRow(name: String) {
    val context = LocalContext.current
    var on by remember { mutableStateOf(Phone.isDefaultAssistant(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { on = Phone.isDefaultAssistant(context) }
    GroupRow(
        "Assistant app",
        if (on) "Holding the home button opens $name." else "Make $name open when you hold the home button.",
        RainIcons.Phone,
        onClick = { Phone.openAssistantSettings(context) },
    ) {
        Text(if (on) "On" else "Off", color = Rain.muted, fontSize = 15.sp)
    }
}

/**
 * Nudges near places. Turning it on is the one time RAIN asks for location
 * "all the time": Android needs it to tell RAIN, while closed, that the
 * phone is near a place a to-do needs.
 */
@Composable
private fun PlaceNudges(app: RainApp, name: String) {
    val context = LocalContext.current
    var on by remember { mutableStateOf(false) }
    var explain by remember { mutableStateOf(false) }
    var wanted by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { io { saneai.rain.Places.nudgesOn(app) }.onSuccess { on = it } }

    fun turnOn() {
        wanted = false
        on = true
        note = null
        saneai.rain.Places.setNudges(app, true)
    }
    val always = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) turnOn() else note = "Nudges need location set to \"Allow all the time\" for RAIN."
    }
    val whileOpen = androidx.activity.compose.rememberLauncherForActivityResult(
        androidx.activity.result.contract.ActivityResultContracts.RequestMultiplePermissions(),
    ) {
        if (saneai.rain.Places.hasLocation(context)) explain = true else note = "Nudges need location."
    }
    // The person may allow it on the phone's settings page and come back.
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_RESUME) {
        if (wanted && saneai.rain.Places.hasBackground(context)) turnOn()
    }

    Group {
        ToggleRow(
            "Nudges near places",
            on,
            { want ->
                when {
                    !want -> {
                        on = false
                        note = null
                        saneai.rain.Places.setNudges(app, false)
                    }
                    saneai.rain.Places.hasBackground(context) -> turnOn()
                    !saneai.rain.Places.hasLocation(context) -> whileOpen.launch(
                        arrayOf(android.Manifest.permission.ACCESS_FINE_LOCATION, android.Manifest.permission.ACCESS_COARSE_LOCATION),
                    )
                    else -> explain = true
                }
            },
            sub = note ?: "When you pass a place a to-do needs, like a supermarket for \"buy groceries\", $name lets you know. Once a day for each to-do, never in quiet hours. Your to-dos stay on the phone.",
            icon = RainIcons.Pin,
        )
    }
    if (explain) {
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { explain = false },
            containerColor = Rain.s1,
            title = { Text("Location all the time", color = Rain.ink, fontWeight = FontWeight.Bold) },
            text = {
                Text(
                    "So $name can nudge you while RAIN is closed, Android needs location set to \"Allow all the time\". " +
                        "On the next screen, pick that option. Android checks a few places near you, not where you go all day.",
                    color = Rain.ink,
                )
            },
            confirmButton = {
                androidx.compose.material3.TextButton(onClick = {
                    explain = false
                    wanted = true
                    if (android.os.Build.VERSION.SDK_INT >= 29) always.launch(android.Manifest.permission.ACCESS_BACKGROUND_LOCATION) else turnOn()
                }) { Text("Continue", color = Rain.ink, fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                androidx.compose.material3.TextButton(onClick = { explain = false }) { Text("Not now", color = Rain.ink) }
            },
        )
    }
}


/**
 * RAINMO, RAIN's memory tidy: how often a model reads new chats and keeps
 * memory clean. Every change it makes shows on the Memory screen with Undo.
 */
@Composable
private fun MemoryTidy(app: RainApp, name: String) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var s by remember { mutableStateOf<RainmoSettings?>(null) }
    LaunchedEffect(Unit) { io { app.core.rainmoSettings() }.onSuccess { s = it } }
    val now = s ?: return

    fun save(every: UInt = now.everyMinutes, wifi: Boolean = now.wifiOnly, charging: Boolean = now.chargingOnly) {
        s = now.copy(everyMinutes = every, wifiOnly = wifi, chargingOnly = charging)
        scope.launch {
            io { app.core.setRainmo(every, wifi, charging); app.core.rainmoSettings() }.onSuccess {
                s = it
                Rainmo.schedule(context)
            }
        }
    }

    Group {
        GroupRow(
            "Tidy memory",
            if (now.everyMinutes == 0u) "Off" else "Every ${now.everyMinutes} minutes",
            RainIcons.Memory,
        ) {}
        Row(
            Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 18.dp, end = 18.dp, bottom = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            listOf(0u, 5u, 15u, 30u, 60u).forEach { n ->
                Chip(if (n == 0u) "Off" else "$n min", now.everyMinutes == n) { save(every = n) }
            }
        }
        if (now.everyMinutes != 0u) {
            RowLine()
            ToggleRow("Only on Wi-Fi", now.wifiOnly, { save(wifi = it) }, icon = RainIcons.Globe)
            RowLine()
            ToggleRow("Only while charging", now.chargingOnly, { save(charging = it) }, icon = RainIcons.Gauge)
        }
    }
    val last = now.lastRun?.let { "Last tidy ${whenText(it)}: ${if (now.lastChanges == 0u) "nothing to change" else "${now.lastChanges} changes"}. " }.orEmpty()
    Note(
        last + "A model reads your new messages and saves only what you said: plans, people, places and likes. " +
            "A correction replaces the old note, and nothing is saved twice. Every change shows in Memory, with Undo. " +
            "5 minutes works while $name is open; closed, the phone runs it every 15 minutes at most.",
        Modifier.padding(start = 18.dp, top = 6.dp),
    )
}
