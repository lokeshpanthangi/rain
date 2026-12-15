package saneai.rain.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import saneai.rain.AppTools
import saneai.rain.Briefs
import saneai.rain.Phone
import saneai.rain.RainApp
import saneai.rain.SignIns
import saneai.rain.WEB_ACCESS
import uniffi.rain_core.AppKind
import uniffi.rain_core.AppLink
import uniffi.rain_core.CatalogAuth
import uniffi.rain_core.CatalogEntry
import uniffi.rain_core.ConnectionStatus
import uniffi.rain_core.McpServer
import uniffi.rain_core.connectionCatalog

/** A row with words on the left and a switch on the right. */
@Composable
private fun SwitchRow(label: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(label, modifier = Modifier.weight(1f), color = Rain.ink)
        Toggle(checked = checked, onChange = onChange, label = label)
    }
}

/** Web search and page reading, and the Brave key for models without a search. */
@Composable
fun InternetCard(app: RainApp) {
    val scope = rememberCoroutineScope()
    var on by remember { mutableStateOf(true) }
    var hasKey by remember { mutableStateOf(false) }
    var key by remember { mutableStateOf("") }

    LaunchedEffect(Unit) {
        io { (app.core.setting(WEB_ACCESS) != "off") to app.keys.has(AppTools.searchKey) }
            .onSuccess { (web, saved) -> on = web; hasKey = saved }
    }

    Card {
        Text("Internet", style = MaterialTheme.typography.titleMedium)
        SwitchRow("Search the web and read pages", on) { value ->
            on = value
            scope.launch { io { app.core.setSetting(WEB_ACCESS, if (value) "on" else "off") } }
        }
        Note(
            "Search works with no key: other models search through this phone's browser, and Claude uses " +
                "Anthropic's own search. A Brave Search key is optional and makes search faster.",
        )
        if (on) {
            OutlinedTextField(
                value = key,
                onValueChange = { key = it },
                modifier = Modifier.fillMaxWidth(),
                label = { Text(if (hasKey) "Brave key saved. Type a new one to replace it" else "Brave Search key (optional)") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                colors = fieldColors(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (key.isNotBlank()) {
                    QuietButton("Save key", onClick = {
                        app.keys.put(AppTools.searchKey, key)
                        key = ""
                        hasKey = true
                    })
                }
                if (hasKey) {
                    QuietButton("Remove key", danger = true, onClick = {
                        app.keys.put(AppTools.searchKey, null)
                        hasKey = false
                    })
                }
            }
        }
    }
}

/** Remote MCP servers: add, sign in, turn on or off, remove. */
@Composable
fun ConnectionsCard(app: RainApp, startAdding: Boolean = false) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val host = remember { AppTools(app) }
    var servers by remember { mutableStateOf<List<McpServer>>(emptyList()) }
    var adding by remember(startAdding) { mutableStateOf(startAdding) }
    var name by remember { mutableStateOf("") }
    var url by remember { mutableStateOf("") }
    var token by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val signIn by SignIns.result.collectAsState()

    suspend fun reload() {
        io { app.core.mcpServers() }.onSuccess { servers = it }.onFailure { error = it.friendly() }
    }

    LaunchedEffect(signIn) { reload() }

    fun act(label: String, block: () -> Unit) {
        busy = label
        error = null
        scope.launch {
            io(block).onFailure { error = it.friendly() }
            reload()
            busy = null
        }
    }

    Card {
        Text("Your connections", style = MaterialTheme.typography.titleMedium)
        Note(
            "Connect services that offer an MCP server, like your notes or task list. " +
                "RAIN talks to them straight from this phone.",
        )
        signIn?.let { Text(it, color = Rain.goInk) }

        servers.forEach { server ->
            HorizontalDivider(color = Rain.line)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(server.name, style = MaterialTheme.typography.titleSmall)
                Note(statusText(server))
                SwitchRow("On", server.enabled) { on ->
                    act(server.id) { app.core.setMcpServer(server.id, on, server.askFirst) }
                }
                SwitchRow("Ask before actions", server.askFirst) { ask ->
                    act(server.id) { app.core.setMcpServer(server.id, server.enabled, ask) }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (busy == server.id) {
                        Note("Working…")
                    } else {
                        if (server.status == ConnectionStatus.NeedsSignIn) {
                            PrimaryButton("Sign in", onClick = {
                                busy = server.id
                                error = null
                                scope.launch {
                                    io { app.core.startMcpSignIn(server.id) }
                                        .onSuccess { page ->
                                            SignIns.result.value = null
                                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)))
                                        }
                                        .onFailure { error = it.friendly() }
                                    busy = null
                                }
                            })
                        }
                        QuietButton("Check", onClick = { act(server.id) { app.core.checkMcpServer(server.id, host) } })
                        QuietButton("Remove", danger = true, onClick = { act(server.id) { app.core.removeMcpServer(server.id, host) } })
                    }
                }
            }
        }

        HorizontalDivider(color = Rain.line)
        if (adding) {
            OutlinedTextField(
                value = name, onValueChange = { name = it }, modifier = Modifier.fillMaxWidth(),
                label = { Text("Name") }, placeholder = { Text("Notes") }, singleLine = true, colors = fieldColors(),
            )
            OutlinedTextField(
                value = url, onValueChange = { url = it }, modifier = Modifier.fillMaxWidth(),
                label = { Text("Server address") }, placeholder = { Text("https://…/mcp") }, singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
                colors = fieldColors(),
            )
            OutlinedTextField(
                value = token, onValueChange = { token = it }, modifier = Modifier.fillMaxWidth(),
                label = { Text("Token (only if the service gave you one)") }, singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                colors = fieldColors(),
            )
            Note("Tokens go in this phone's secure store, never with your chats.")
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (busy == "add") {
                    Note("Connecting…")
                } else {
                    PrimaryButton("Connect", enabled = name.isNotBlank() && url.isNotBlank(), onClick = {
                        val n = name
                        val u = url
                        val t = token.ifBlank { null }
                        busy = "add"
                        error = null
                        scope.launch {
                            io { app.core.addMcpServer(n, u, t, host) }
                                .onSuccess { name = ""; url = ""; token = ""; adding = false }
                                .onFailure { error = it.friendly() }
                            reload()
                            busy = null
                        }
                    })
                    QuietButton("Cancel", onClick = { adding = false })
                }
            }
        } else {
            QuietButton("Add a connection", onClick = { adding = true })
        }
        ErrorLine(error)
    }
}

private fun statusText(server: McpServer): String = when (val status = server.status) {
    ConnectionStatus.Ready ->
        if (server.tools.isEmpty()) "Connected. It offers no tools."
        else "Connected. ${server.tools.size} tools: " + server.tools.take(6).joinToString(", ") +
            if (server.tools.size > 6) ", …" else ""
    ConnectionStatus.NeedsSignIn -> "Needs you to sign in."
    is ConnectionStatus.Failed -> "Couldn't connect: " + status.reason
    ConnectionStatus.NotChecked -> "Not checked yet."
}

/** The assistant's own browser: the sites it stays signed in to, and a way to sign out of each. */
@Composable
internal fun BrowserCard(name: String) {
    val context = LocalContext.current
    val sites by saneai.rain.Browser.sites.collectAsState()
    val logins by saneai.rain.Logins.saved.collectAsState()
    var cleared by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        saneai.rain.Browser.loadSites(context)
        saneai.rain.Logins.init(context)
    }
    Group {
        GroupRow(
            "$name's browser",
            if (cleared) "Cleared. Sites have forgotten you here."
            else "A real browser on this phone, apart from your own. Sign in once and it stays signed in, and save a login to fill it with a tap. $name asks before anything that books, pays, sends, posts or signs up, and never types passwords or cards.",
            RainIcons.Globe,
        ) {
            Pill("Clear all", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                saneai.rain.Browser.clear()
                cleared = true
            })
        }
        sites.forEach { site ->
            RowLine()
            GroupRow(site, "Remembers you here.", RainIcons.Globe) {
                Pill("Sign out", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                    saneai.rain.Browser.forget(context, site)
                })
            }
        }
        // Logins saved on this phone, sealed; only their site and name show here.
        logins.forEach { login ->
            RowLine()
            GroupRow(login.host, "Saved login" + if (login.user.isBlank()) "" else ": " + login.user, RainIcons.Key) {
                Pill("Remove", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                    saneai.rain.Logins.remove(login.host, login.user)
                })
            }
        }
    }
}

