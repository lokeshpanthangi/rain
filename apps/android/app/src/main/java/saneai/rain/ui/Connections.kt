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
            "Claude searches with Anthropic's own search. Other models read pages from this phone, " +
                "and search when you add a Brave Search key.",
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
fun ConnectionsCard(app: RainApp) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val host = remember { AppTools(app) }
    var servers by remember { mutableStateOf<List<McpServer>>(emptyList()) }
    var adding by remember { mutableStateOf(false) }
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

/** The Connections page: mail and calendar, this phone, ready-made apps, any MCP server, the internet. */
@Composable
fun ConnectionsPage(app: RainApp, name: String, top: Dp, bottom: Dp, onTexts: () -> Unit) {
    PageList(top, bottom) {
        item { Note("Everything you connect works from this phone. Anything that sends, changes or deletes waits for your yes.") }
        item { GroupLabel("Mail and calendar") }
        item { MailAndCalendar(app, name) }
        item { GroupLabel("This phone") }
        item { ThisPhone(app, name, onTexts) }
        item { GroupLabel("Apps") }
        item { AppCatalog(app) }
        item { ConnectionsCard(app) }
        item { InternetCard(app) }
        item { GroupLabel("Browser") }
        item { BrowserCard(name) }
    }
}

/** The assistant's own browser: what it is, and a way to forget every sign-in in it. */
@Composable
private fun BrowserCard(name: String) {
    var cleared by remember { mutableStateOf(false) }
    Group {
        GroupRow(
            "$name's browser",
            if (cleared) "Cleared. Sites have forgotten you here."
            else "A real browser on this phone, apart from your own. $name asks before anything that books, pays, sends, posts or signs up, and never types passwords or cards.",
            RainIcons.Globe,
        ) {
            Pill("Clear", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                saneai.rain.Browser.clear()
                cleared = true
            })
        }
    }
}

/** Google and Microsoft: one sign-in each brings in mail and calendar. */
@Composable
private fun MailAndCalendar(app: RainApp, name: String) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val host = remember { AppTools(app) }
    var links by remember { mutableStateOf<List<AppLink>>(emptyList()) }
    var busy by remember { mutableStateOf<AppKind?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val signIn by SignIns.result.collectAsState()

    LaunchedEffect(signIn) { io { app.core.appLinks() }.onSuccess { links = it }.onFailure { error = it.friendly() } }

    Group {
        links.forEachIndexed { i, link ->
            if (i > 0) RowLine()
            val sub = when {
                link.linked && link.account.isNotBlank() -> "Connected as ${link.account}"
                link.linked -> "Connected"
                !link.available -> "Not set up in this build yet"
                else -> link.detail
            }
            GroupRow(link.name, sub, if (link.kind == AppKind.GOOGLE) RainIcons.Mail else RainIcons.Calendar) {
                when {
                    busy == link.kind -> Note("…")
                    link.linked -> Pill("Disconnect", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                        busy = link.kind
                        scope.launch {
                            io { app.core.unlinkApp(link.kind, host) }.onFailure { error = it.friendly() }
                            io { app.core.appLinks() }.onSuccess { links = it }
                            Briefs.stale.value = true
                            busy = null
                        }
                    })
                    link.available -> Pill("Connect", height = 38.dp, padH = 14.dp, onClick = {
                        busy = link.kind
                        error = null
                        scope.launch {
                            io { app.core.startAppSignIn(link.kind) }
                                .onSuccess { page ->
                                    SignIns.result.value = null
                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)))
                                }
                                .onFailure { error = it.friendly() }
                            busy = null
                        }
                    })
                }
            }
        }
    }
    signIn?.let { Note(it, Modifier.padding(start = 18.dp, top = 8.dp)) }
    ErrorLine(error)
    Note("$name reads mail and calendar only, for your day brief and when you ask. Sign-in keys stay in this phone's secure store.", Modifier.padding(start = 18.dp, top = 8.dp))
}

/** Texts and the phone's own calendar. Each asks the phone's permission only when turned on. */
@Composable
private fun ThisPhone(app: RainApp, name: String, onTexts: () -> Unit) {
    val context = LocalContext.current
    val texts by app.prefs.readTexts.collectAsState()
    val calendar by app.prefs.phoneCalendar.collectAsState()
    val turnOnTexts = rememberTurnOnTexts(app)
    val askCalendar = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        app.prefs.setPhoneCalendar(ok)
        if (ok) Briefs.stale.value = true
    }
    val textsOn = texts && Phone.textsAllowed(context)
    val calendarOn = calendar && Phone.calendarAllowed(context)
    Group {
        ToggleRow(
            "Read my texts",
            textsOn,
            { want -> if (want) turnOnTexts() else app.prefs.setReadTexts(false) },
            sub = "Groups your SMS and adds up spending from bank and UPI texts. Never sends. Texts with codes are skipped.",
            icon = RainIcons.Texts,
        )
        if (textsOn) {
            RowLine()
            GroupRow("Open texts", "Spending and grouped texts", RainIcons.Rupee, onClick = onTexts) {
                Icon(RainIcons.Forward, null, tint = Rain.muted, modifier = Modifier.size(20.dp))
            }
        }
        RowLine()
        ToggleRow(
            "Phone calendar",
            calendarOn,
            { want ->
                when {
                    !want -> app.prefs.setPhoneCalendar(false)
                    Phone.calendarAllowed(context) -> { app.prefs.setPhoneCalendar(true); Briefs.stale.value = true }
                    else -> askCalendar.launch(Manifest.permission.READ_CALENDAR)
                }
            },
            sub = "Today's events from every calendar on this phone go into your day brief.",
            icon = RainIcons.Calendar,
        )
    }
    Note("$name only reads these, and only on this phone.", Modifier.padding(start = 18.dp, top = 8.dp))
}

/** Ready-made apps: one tap to add, then sign in or paste a key. */
@Composable
private fun AppCatalog(app: RainApp) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val host = remember { AppTools(app) }
    val catalog = remember { runCatching { connectionCatalog() }.getOrDefault(emptyList()) }
    var added by remember { mutableStateOf<Set<String>>(emptySet()) }
    var open by remember { mutableStateOf<String?>(null) }
    var token by remember { mutableStateOf("") }
    var address by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    val signIn by SignIns.result.collectAsState()

    LaunchedEffect(signIn, busy) {
        if (busy == null) io { app.core.mcpServers().map { it.url }.toSet() }.onSuccess { added = it }
    }

    fun add(entry: CatalogEntry, url: String, key: String?) {
        busy = entry.name
        error = null
        scope.launch {
            io { app.core.addMcpServer(entry.name, url, key, host) }
                .onSuccess { server ->
                    open = null; token = ""; address = ""
                    if (entry.auth is CatalogAuth.SignIn && server.status == ConnectionStatus.NeedsSignIn) {
                        io { app.core.startMcpSignIn(server.id) }.onSuccess { page ->
                            SignIns.result.value = null
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)))
                        }.onFailure { error = it.friendly() }
                    }
                }
                .onFailure { error = it.friendly() }
            busy = null
        }
    }

    Group {
        catalog.forEachIndexed { i, entry ->
            if (i > 0) RowLine()
            val isAdded = entry.url.isNotBlank() && entry.url in added
            GroupRow(entry.name, if (isAdded) "Added. Manage it under Your connections." else entry.detail, RainIcons.Apps) {
                when {
                    isAdded -> Icon(RainIcons.Check, null, tint = Rain.ink, modifier = Modifier.size(20.dp))
                    busy == entry.name -> Note("…")
                    else -> Pill("Add", kind = PillKind.Outline, height = 38.dp, padH = 14.dp, onClick = {
                        when (entry.auth) {
                            is CatalogAuth.SignIn -> add(entry, entry.url, null)
                            else -> open = if (open == entry.name) null else entry.name
                        }
                    })
                }
            }
            if (open == entry.name) {
                val auth = entry.auth
                val (hint, help) = when (auth) {
                    is CatalogAuth.Token -> auth.hint to auth.helpUrl
                    is CatalogAuth.Address -> auth.hint to auth.helpUrl
                    else -> "" to ""
                }
                Column(Modifier.padding(horizontal = 18.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Note(hint)
                    if (auth is CatalogAuth.Address) {
                        OutlinedTextField(
                            value = address, onValueChange = { address = it }, modifier = Modifier.fillMaxWidth(),
                            label = { Text("Server address") }, singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, autoCorrectEnabled = false),
                            colors = fieldColors(),
                        )
                    } else {
                        OutlinedTextField(
                            value = token, onValueChange = { token = it }, modifier = Modifier.fillMaxWidth(),
                            label = { Text("Key") }, singleLine = true,
                            visualTransformation = PasswordVisualTransformation(),
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                            colors = fieldColors(),
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        PrimaryButton(
                            "Connect",
                            enabled = if (auth is CatalogAuth.Address) address.isNotBlank() else token.isNotBlank(),
                            onClick = {
                                if (auth is CatalogAuth.Address) add(entry, address.trim(), null)
                                else add(entry, entry.url, token.trim())
                            },
                        )
                        if (help.isNotBlank()) {
                            QuietButton("Where to get it", onClick = {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(help)))
                            })
                        }
                    }
                }
            }
        }
    }
    signIn?.let { Note(it, Modifier.padding(start = 18.dp, top = 8.dp)) }
    ErrorLine(error)
}
