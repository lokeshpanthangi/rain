package saneai.rain.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import saneai.rain.BuildConfig
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RainApp
import uniffi.rain_core.Provider
import uniffi.rain_core.UsageTotals
import uniffi.rain_core.coreVersion
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

@Composable
fun SettingsScreen(app: RainApp) {
    val scope = rememberCoroutineScope()
    var provider by remember { mutableStateOf(Provider.ECHO) }
    var name by remember { mutableStateOf("") }
    var address by remember { mutableStateOf("") }
    var key by remember { mutableStateOf("") }
    var hasKey by remember { mutableStateOf(false) }
    var onDevice by remember { mutableStateOf("Checking…") }
    var usage by remember { mutableStateOf<UsageTotals?>(null) }
    var told by remember { mutableStateOf("") }
    var showTold by remember { mutableStateOf(false) }
    var note by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        io {
            val core = app.core
            val monthStart = LocalDate.now().withDayOfMonth(1).atStartOfDay(ZoneId.systemDefault()).toEpochSecond()
            Loaded(
                Models.provider(core), Models.name(core), Models.address(core),
                core.usageSince(monthStart), core.currentInstructions(),
            )
        }.onSuccess {
            provider = it.provider
            name = it.name
            address = it.address
            usage = it.usage
            told = it.told
            hasKey = app.keys.has(Models.keyName(it.provider))
        }.onFailure { error = it.friendly() }
        io { OnDeviceModel.describe() }.onSuccess { onDevice = it }
    }

    val save: () -> Unit = {
        val chosen = provider
        val typedKey = key
        scope.launch {
            io {
                Models.save(app.core, chosen, name, address)
                if (typedKey.isNotBlank()) app.keys.put(Models.keyName(chosen), typedKey)
            }.onSuccess {
                key = ""
                hasKey = app.keys.has(Models.keyName(chosen))
                error = null
                note = "Saved."
            }.onFailure { error = it.friendly(); note = null }
        }
    }

    Column(Modifier.fillMaxSize()) {
        Header(title = { Text("Settings", style = MaterialTheme.typography.titleLarge) })
        LazyColumn(
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Card {
                    Text("Who answers", style = MaterialTheme.typography.titleMedium)
                    Provider.entries.forEach { option ->
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .clickable {
                                    provider = option
                                    hasKey = app.keys.has(Models.keyName(option))
                                    note = null
                                },
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            RadioButton(
                                selected = provider == option,
                                onClick = null,
                                colors = RadioButtonDefaults.colors(selectedColor = Rain.ink, unselectedColor = Rain.inkSoft),
                            )
                            Text(Models.label(option), modifier = Modifier.padding(start = 8.dp, top = 12.dp, bottom = 12.dp))
                        }
                    }
                    when (provider) {
                        Provider.ECHO -> Note("RAIN repeats what you say, to try the app without a model.")
                        Provider.ON_DEVICE -> Note(onDevice)
                        else -> Note("Replies come from this provider with your own key. Messages go straight from this phone to them.")
                    }
                }
            }
            if (provider != Provider.ECHO && provider != Provider.ON_DEVICE) {
                item {
                    Card {
                        OutlinedTextField(
                            value = name,
                            onValueChange = { name = it },
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text("Model") },
                            placeholder = { Text(Models.placeholder(provider)) },
                            singleLine = true,
                            colors = fieldColors(),
                        )
                        OutlinedTextField(
                            value = key,
                            onValueChange = { key = it },
                            modifier = Modifier.fillMaxWidth(),
                            label = { Text(if (hasKey) "Key saved. Type a new one to replace it" else "Your key") },
                            singleLine = true,
                            visualTransformation = PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                            colors = fieldColors(),
                        )
                        if (provider == Provider.OPEN_AI || provider == Provider.GEMINI) {
                            OutlinedTextField(
                                value = address,
                                onValueChange = { address = it },
                                modifier = Modifier.fillMaxWidth(),
                                label = { Text("Address (optional)") },
                                placeholder = { Text("https://…/v1/") },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
                                colors = fieldColors(),
                            )
                        }
                        Note("Your key is locked in this phone's secure store. It is never saved with your chats.")
                        if (hasKey) {
                            QuietButton("Remove key", onClick = {
                                app.keys.put(Models.keyName(provider), null)
                                hasKey = false
                            }, danger = true)
                        }
                    }
                }
            }
            item {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                    PrimaryButton("Save", save)
                    note?.let { Text(it, color = Rain.ok) }
                }
                ErrorLine(error)
            }
            item { InternetCard(app) }
            item { ConnectionsCard(app) }
            item {
                Card {
                    Text("This month", style = MaterialTheme.typography.titleMedium)
                    val u = usage
                    if (u == null || u.calls == 0uL) {
                        Note("No model calls yet.")
                    } else {
                        Text("${u.calls} replies, ${u.inputTokens + u.outputTokens} tokens")
                        val dollars = u.costMicroUsd.toDouble() / 1_000_000
                        Text(String.format(Locale.US, "About $%.4f", dollars))
                        if (u.unpricedCalls > 0uL) Note("${u.unpricedCalls} replies came from models RAIN has no price for.")
                    }
                }
            }
            item {
                Card {
                    Text("What RAIN is told", style = MaterialTheme.typography.titleMedium)
                    Note("RAIN reads these words, then your memory notes, before every reply.")
                    if (showTold) {
                        Text(told, style = MaterialTheme.typography.bodyMedium)
                        QuietButton("Hide", onClick = { showTold = false })
                    } else {
                        QuietButton("Show", onClick = { showTold = true })
                    }
                }
            }
            item {
                Column(Modifier.padding(vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Wordmark(size = 18)
                    Note("Version ${BuildConfig.VERSION_NAME}, core ${coreVersion()}. Everything stays on this phone.")
                }
            }
        }
    }
}

private data class Loaded(
    val provider: Provider,
    val name: String,
    val address: String,
    val usage: UsageTotals,
    val told: String,
)
