package saneai.rain.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RainApp
import uniffi.rain_core.ReplyListener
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
fun RoutinesScreen(app: RainApp, onOpen: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var routines by remember { mutableStateOf<List<Routine>?>(null) }
    var title by remember { mutableStateOf("") }
    var prompt by remember { mutableStateOf("") }
    var every by remember { mutableStateOf(60u) }
    var running by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    val askToNotify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    fun notifyAllowed(): Boolean =
        Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    suspend fun reload() {
        io { app.core.routines() }.onSuccess { routines = it }.onFailure { error = it.friendly() }
    }

    LaunchedEffect(Unit) { reload() }

    fun act(block: () -> Unit) {
        scope.launch { io(block).onSuccess { error = null; reload() }.onFailure { error = it.friendly() } }
    }

    Column(Modifier.fillMaxSize()) {
        Header(title = { Text("Routines", style = MaterialTheme.typography.titleLarge) })
        LazyColumn(
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item { Note("RAIN runs these on its own and lets you know when a reply is ready. Phones may delay them a little to save battery.") }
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
                        label = { Text("What RAIN should do") },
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
                                    selectedLabelColor = Rain.paper,
                                    labelColor = Rain.ink,
                                ),
                            )
                        }
                    }
                    PrimaryButton("Add routine", onClick = {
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
            val list = routines.orEmpty()
            if (routines != null && list.isEmpty()) {
                item { Note("No routines yet.") }
            }
            items(list, key = { it.id }) { routine ->
                Card {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(routine.title, style = MaterialTheme.typography.titleMedium)
                            Text(
                                intervalText(routine.everyMinutes) +
                                    if (routine.enabled) ". Next: " + dateTimeText(routine.nextRunAt) else ". Paused",
                                style = MaterialTheme.typography.labelSmall,
                                color = Rain.inkSoft,
                            )
                        }
                        Switch(
                            checked = routine.enabled,
                            onCheckedChange = { on ->
                                act { app.core.updateRoutine(routine.id, routine.title, routine.prompt, routine.everyMinutes, on) }
                            },
                            colors = SwitchDefaults.colors(
                                checkedTrackColor = Rain.ink,
                                checkedThumbColor = Rain.paper,
                                uncheckedTrackColor = Rain.mistDeep,
                                uncheckedThumbColor = Rain.inkSoft,
                                uncheckedBorderColor = Rain.line,
                            ),
                        )
                    }
                    Text(routine.prompt, style = MaterialTheme.typography.bodyMedium)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (running == routine.id) {
                            Note("Running…")
                        } else {
                            QuietButton("Run now", onClick = {
                                running = routine.id
                                scope.launch {
                                    io { app.core.runRoutine(routine.id, Models.choice(app), Quiet, OnDeviceModel, AppTools(app)) }
                                        .onSuccess { reply -> running = null; onOpen(reply.conversationId) }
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
}
