package saneai.rain.ui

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
import saneai.rain.RainApp
import uniffi.rain_core.Provider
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
 * Which model answers and with which key. Used in Settings and in setup.
 * [onSaved] hears when a choice is saved, so setup can move on.
 */
@Composable
fun BrainSettings(app: RainApp, name: String, onSaved: () -> Unit = {}) {
    val scope = rememberCoroutineScope()
    var provider by remember { mutableStateOf(Provider.ECHO) }
    var model by remember { mutableStateOf("") }
    var address by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    var hasKey by remember { mutableStateOf(false) }
    var onDevice by remember { mutableStateOf("Checking…") }
    var note by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        io { Triple(Models.provider(app.core), Models.name(app.core), Models.address(app.core)) }
            .onSuccess { (p, n, a) ->
                provider = p
                model = n
                address = a
                hasKey = app.keys.has(Models.keyName(p))
            }
            .onFailure { error = it.friendly() }
        io { OnDeviceModel.describe() }.onSuccess { onDevice = it }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Group {
            Provider.entries.forEachIndexed { i, option ->
                if (i > 0) RowLine()
                GroupRow(
                    title = Models.label(option),
                    onClick = {
                        provider = option
                        hasKey = app.keys.has(Models.keyName(option))
                        note = null
                    },
                ) {
                    if (provider == option) Icon(RainIcons.Check, "Chosen", tint = Rain.ink, modifier = Modifier.size(22.dp))
                }
            }
        }
        when (provider) {
            Provider.ECHO -> Note("$name repeats what you say, so you can try the app without a model.")
            Provider.ON_DEVICE -> Note(onDevice)
            else -> Note("Replies come from this provider with your own key. Messages go straight from this phone to them.")
        }
        if (Models.needsKey(provider)) {
            Field(model, { model = it }, Models.placeholder(provider), label = "Model")
            Field(
                key,
                { key = it },
                placeholder = if (hasKey) "Key saved. Type a new one to replace it" else "Paste your key",
                label = "Your key",
                secret = true,
                keyboard = KeyboardType.Password,
            )
            if (provider == Provider.OPEN_AI || provider == Provider.GEMINI) {
                Field(address, { address = it }, "https://…/v1/", label = "Address (optional)", keyboard = KeyboardType.Uri)
            }
            Note("Your key is locked in this phone's secure store. It is never saved with your chats.")
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
            Pill("Save", onClick = {
                val chosen = provider
                val typedKey = key
                scope.launch {
                    io {
                        Models.save(app.core, chosen, model, address)
                        if (typedKey.isNotBlank()) app.keys.put(Models.keyName(chosen), typedKey)
                    }.onSuccess {
                        key = ""
                        hasKey = app.keys.has(Models.keyName(chosen))
                        error = null
                        note = "Saved."
                        onSaved()
                    }.onFailure { error = it.friendly(); note = null }
                }
            }, height = 46.dp)
            if (Models.needsKey(provider) && hasKey) {
                Pill("Remove key", onClick = {
                    app.keys.put(Models.keyName(provider), null)
                    hasKey = false
                }, kind = PillKind.Danger, height = 46.dp)
            }
            note?.let { Text(it, color = Rain.muted, fontWeight = FontWeight.Bold) }
        }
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
            }
        }
        item { GroupLabel("Apps and the internet") }
        item {
            Group {
                GroupRow("Connections", "Services and the internet $name can use", RainIcons.Apps, onClick = onConnections) {
                    Icon(RainIcons.Forward, null, tint = Rain.muted, modifier = Modifier.size(20.dp))
                }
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
                    val dollars = u.costMicroUsd.toDouble() / 1_000_000
                    Text(String.format(Locale.US, "About $%.4f", dollars), color = Rain.ink)
                    if (u.unpricedCalls > 0uL) Note("${u.unpricedCalls} replies came from models $name has no price for.")
                }
            }
        }
        item { GroupLabel("Privacy") }
        item {
            Group {
                GroupRow("Everything stays on this phone", "Chats, memory and routines live here. There is no RAIN server.", RainIcons.Lock)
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
                CurlMark(28.dp, motion = MarkMotion.Still, color = Rain.muted)
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Wordmark(size = 16)
                    Text("by sane.ai", color = Rain.muted, fontSize = 14.sp)
                    Box(
                        Modifier
                            .clip(CircleShape)
                            .background(Rain.s3)
                            .padding(horizontal = 10.dp, vertical = 3.dp),
                    ) { Text("Beta", color = Rain.ink2, fontSize = 13.sp, fontWeight = FontWeight.Bold) }
                }
            }
        }
    }
}
