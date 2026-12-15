package saneai.rain.ui

import android.Manifest
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.semantics.selected
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.AppTools
import saneai.rain.Briefs
import saneai.rain.Browser
import saneai.rain.Phone
import saneai.rain.R
import saneai.rain.RainApp
import saneai.rain.SignIns
import saneai.rain.WEB_ACCESS
import uniffi.rain_core.AppKind
import uniffi.rain_core.AppLink
import uniffi.rain_core.CatalogAuth
import uniffi.rain_core.CatalogEntry
import uniffi.rain_core.ConnectionStatus
import uniffi.rain_core.connectionCatalog

/** The filters over the list, like the shelves in a shop. */
enum class Shelf(val label: String) {
    All("All"),
    Connected("Connected"),
    Mail("Mail and calendar"),
    Work("Work"),
    PhoneShelf("Phone"),
    Web("Web"),
}

/** One thing RAIN can connect to: a company's app with its real logo, or a part of this phone. */
@Immutable
data class Connector(
    val id: String,
    val name: String,
    val about: String,
    val shelf: Shelf,
    @DrawableRes val logos: List<Int> = emptyList(),
    val glyph: ImageVector? = null,
    val connected: Boolean = false,
    /** Shown under the name once connected, like the account. */
    val connectedLine: String? = null,
    /** Built in and ready; there's nothing to connect, only settings. */
    val builtIn: Boolean = false,
)

private val Logos = mapOf(
    "Notion" to R.drawable.logo_notion,
    "Linear" to R.drawable.logo_linear,
    "Todoist" to R.drawable.logo_todoist,
    "GitHub" to R.drawable.logo_github,
    "Zapier" to R.drawable.logo_zapier,
)

/** How many rows show before "Show more". */
private const val FIRST_ROWS = 6

/**
 * The Connections page: who's connected at the top, logos to pick from, a
 * filter row, the list with one button each, the connected ones with
 * custom connectors at the end, and search pinned at the bottom.
 */
@Composable
fun ConnectionsPage(app: RainApp, name: String, top: Dp, bottom: Dp, onTexts: () -> Unit) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val focus = LocalFocusManager.current
    val host = remember { AppTools(app) }
    val catalog = remember { runCatching { connectionCatalog() }.getOrDefault(emptyList()) }
    val signIn by SignIns.result.collectAsState()
    val texts by app.prefs.readTexts.collectAsState()
    val calendar by app.prefs.phoneCalendar.collectAsState()
    val sites by Browser.sites.collectAsState()
    val turnOnTexts = rememberTurnOnTexts(app)
    val askCalendar = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        app.prefs.setPhoneCalendar(ok)
        if (ok) Briefs.stale.value = true
    }

    var links by remember { mutableStateOf<List<AppLink>>(emptyList()) }
    var added by remember { mutableStateOf<Set<String>>(emptySet()) }
    var web by remember { mutableStateOf(true) }
    var shelf by remember { mutableStateOf(Shelf.All) }
    var query by remember { mutableStateOf("") }
    var open by remember { mutableStateOf<String?>(null) }
    var more by remember { mutableStateOf(false) }
    var custom by remember { mutableIntStateOf(0) } // 0 shut, 1 manage, 2 add
    var busy by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var reload by remember { mutableIntStateOf(0) }

    LaunchedEffect(signIn, reload) {
        io { app.core.appLinks() }.onSuccess { links = it }
        io { app.core.mcpServers().map { it.url }.toSet() }.onSuccess { added = it }
        io { app.core.setting(WEB_ACCESS) != "off" }.onSuccess { web = it }
        Browser.loadSites(context)
    }

    val textsOn = texts && Phone.textsAllowed(context)
    val calendarOn = calendar && Phone.calendarAllowed(context)
    val all = buildList {
        links.forEach { link ->
            add(
                Connector(
                    id = "app-${link.kind.name}",
                    name = if (link.kind == AppKind.GOOGLE) "Gmail and Google Calendar" else "Outlook",
                    about = if (link.available) "Mail and calendar for your day brief and when you ask." else "Not set up in this build yet.",
                    shelf = Shelf.Mail,
                    logos = if (link.kind == AppKind.GOOGLE) listOf(R.drawable.logo_gmail, R.drawable.logo_google_calendar) else listOf(R.drawable.logo_outlook),
                    connected = link.linked,
                    connectedLine = if (link.linked && link.account.isNotBlank()) "Connected as ${link.account}" else null,
                ),
            )
        }
        catalog.forEach { entry ->
            add(
                Connector(
                    id = "mcp-${entry.name}",
                    name = entry.name,
                    about = entry.detail,
                    shelf = Shelf.Work,
                    logos = listOfNotNull(Logos[entry.name]),
                    glyph = RainIcons.Apps,
                    connected = entry.url.isNotBlank() && entry.url in added,
                ),
            )
        }
        if (Phone.readsTexts) add(Connector("texts", "Texts", "Groups your SMS and adds up spending from bank and UPI texts. Never sends.", Shelf.PhoneShelf, glyph = RainIcons.Texts, connected = textsOn))
        add(Connector("calendar", "Phone calendar", "Today's events from every calendar on this phone, for your day brief.", Shelf.PhoneShelf, glyph = RainIcons.Calendar, connected = calendarOn))
        add(Connector("web", "Web search", "Search the web and read pages. No key needed.", Shelf.Web, glyph = RainIcons.Search, connected = web, builtIn = true))
        add(
            Connector(
                "browser", "Browser", "$name's own browser. Sign in once and it stays signed in.", Shelf.Web,
                glyph = RainIcons.Globe, connected = true, builtIn = true,
                connectedLine = if (sites.isEmpty()) null else "Signed in on ${sites.size} site" + if (sites.size == 1) "" else "s",
            ),
        )
    }
    val connected = all.filter { it.connected && !it.builtIn }
    val words = query.trim().lowercase()
    val shown = all.filter { c ->
        (shelf == Shelf.All || (shelf == Shelf.Connected && c.connected) || c.shelf == shelf) &&
            (words.isEmpty() || c.name.lowercase().contains(words) || c.about.lowercase().contains(words))
    }
    val rows = if (more || words.isNotEmpty() || shelf != Shelf.All) shown else shown.take(FIRST_ROWS)

    fun signInTo(kind: AppKind) {
        busy = "app-${kind.name}"
        error = null
        scope.launch {
            io { app.core.startAppSignIn(kind) }
                .onSuccess { page ->
                    SignIns.result.value = null
                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)))
                }
                .onFailure { error = it.friendly() }
            busy = null
        }
    }

    fun addCatalog(entry: CatalogEntry, url: String, key: String?) {
        busy = "mcp-${entry.name}"
        error = null
        scope.launch {
            io { app.core.addMcpServer(entry.name, url, key, host) }
                .onSuccess { server ->
                    if (entry.auth is CatalogAuth.SignIn && server.status == ConnectionStatus.NeedsSignIn) {
                        io { app.core.startMcpSignIn(server.id) }.onSuccess { page ->
                            SignIns.result.value = null
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(page)))
                        }.onFailure { error = it.friendly() }
                    }
                    open = null
                }
                .onFailure { error = it.friendly() }
            reload++
            busy = null
        }
    }

    fun connect(c: Connector) {
        focus.clearFocus()
        when {
            c.id.startsWith("app-") -> {
                val link = links.firstOrNull { "app-${it.kind.name}" == c.id }
                if (link != null && link.available) signInTo(link.kind)
            }
            c.id.startsWith("mcp-") -> {
                val entry = catalog.firstOrNull { "mcp-${it.name}" == c.id }
                if (entry != null && entry.auth is CatalogAuth.SignIn) {
                    addCatalog(entry, entry.url, null)
                } else {
                    open = c.id
                }
            }
            c.id == "texts" -> { turnOnTexts(); open = "texts" }
            c.id == "calendar" -> if (Phone.calendarAllowed(context)) {
                app.prefs.setPhoneCalendar(true)
                Briefs.stale.value = true
            } else {
                askCalendar.launch(Manifest.permission.READ_CALENDAR)
            }
            else -> open = c.id
        }
    }

    val list = rememberLazyListState()
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize(),
            state = list,
            contentPadding = PaddingValues(top = top + 18.dp, bottom = bottom + 84.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item(key = "head") { ConnectedPill(connected, Modifier.padding(horizontal = 16.dp)) }
            item(key = "chips") {
                LogoChips(all.filter { !it.builtIn }) { c ->
                    shelf = Shelf.All
                    query = ""
                    more = true
                    open = c.id
                    scope.launch {
                        val at = all.indexOfFirst { it.id == c.id }
                        if (at >= 0) list.animateScrollToItem(at + 4)
                    }
                }
            }
            item(key = "shelves") { Shelves(shelf) { shelf = it; open = null; focus.clearFocus() } }
            item(key = "start") {
                Text(
                    if (shelf == Shelf.All && words.isEmpty()) "Start here" else shelf.label,
                    color = Rain.ink, fontWeight = Heavy, fontSize = 18.sp,
                    modifier = Modifier.padding(start = 18.dp, top = 6.dp),
                )
            }
            if (rows.isEmpty()) {
                item(key = "none") {
                    Note(
                        if (words.isNotEmpty()) "Nothing called “${query.trim()}”. Add it as a custom connector below." else "Nothing connected here yet.",
                        Modifier.padding(horizontal = 18.dp),
                    )
                }
            }
            rows.forEach { c ->
                item(key = c.id) {
                    Column(Modifier.padding(horizontal = 16.dp)) {
                        ConnectorRow(
                            c,
                            busy = busy == c.id,
                            onConnect = { connect(c) },
                            onOpen = { open = if (open == c.id) null else c.id },
                        )
                        if (open == c.id) {
                            Column(
                                Modifier.fillMaxWidth().padding(start = 64.dp, top = 6.dp, bottom = 6.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Details(
                                    c, app, name, links, catalog,
                                    onTexts = onTexts,
                                    onUnlink = { kind ->
                                        busy = c.id
                                        scope.launch {
                                            io { app.core.unlinkApp(kind, host) }.onFailure { error = it.friendly() }
                                            Briefs.stale.value = true
                                            reload++
                                            busy = null
                                        }
                                    },
                                    onAdd = { entry, url, key -> addCatalog(entry, url, key) },
                                )
                            }
                        }
                    }
                }
            }
            if (!more && shelf == Shelf.All && words.isEmpty() && shown.size > FIRST_ROWS) {
                item(key = "more") {
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                        Pill("Show more", { more = true }, kind = PillKind.Soft, height = 40.dp, padH = 18.dp)
                    }
                }
            }
            item(key = "notes") {
                Column(Modifier.padding(horizontal = 18.dp)) {
                    signIn?.let { Note(it) }
                    ErrorLine(error)
                    Note("Everything you connect works from this phone. Anything that sends, changes or deletes waits for your yes.")
                }
            }
            item(key = "yours") {
                Group(Modifier.padding(horizontal = 16.dp)) {
                    connected.forEach { c ->
                        GroupRowWith(c.name, c.connectedLine ?: "Connected", { Tile(c, 40.dp) }, onClick = { open = c.id; shelf = Shelf.Connected })
                        RowLine()
                    }
                    GroupRowWith("Manage connections", null, { GlyphTile(RainIcons.Apps, 40.dp) }, onClick = { custom = if (custom == 1) 0 else 1 }) {
                        Icon(RainIcons.Forward, null, tint = Rain.muted, modifier = Modifier.size(20.dp))
                    }
                    RowLine()
                    GroupRowWith("Add custom connector", null, { GlyphTile(RainIcons.Plus, 40.dp) }, onClick = { custom = if (custom == 2) 0 else 2 })
                }
            }
            if (custom != 0) {
                item(key = "custom-$custom") {
                    Box(Modifier.padding(horizontal = 16.dp)) { ConnectionsCard(app, startAdding = custom == 2) }
                }
            }
        }
        SearchBar(
            query, { query = it; if (it.isNotBlank()) open = null }, { focus.clearFocus() },
            Modifier
                .align(Alignment.BottomCenter)
                .padding(start = 16.dp, end = 16.dp, bottom = bottom + 8.dp),
        )
    }
}

/** "3 connected", with the first few logos stacked. */
@Composable
private fun ConnectedPill(connected: List<Connector>, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
        Row(
            Modifier
                .clip(RoundedCornerShape(50))
                .background(Rain.s2)
                .padding(start = 10.dp, end = 16.dp, top = 8.dp, bottom = 8.dp)
                .semantics { contentDescription = "${connected.size} connected" },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val stack = connected.flatMap { c -> c.logos.map { it to c } }.take(3)
            stack.forEachIndexed { i, (logo, _) ->
                Box(
                    Modifier
                        .offset(x = (-6 * i).dp)
                        .size(28.dp)
                        .clip(RoundedCornerShape(8.dp))
                        .background(Color.White)
                        .border(1.dp, Rain.line, RoundedCornerShape(8.dp)),
                    contentAlignment = Alignment.Center,
                ) { Image(painterResource(logo), null, Modifier.size(18.dp)) }
            }
            Text(
                "${connected.size} connected",
                color = Rain.ink, fontWeight = Heavy, fontSize = 16.sp,
                modifier = Modifier.padding(start = if (stack.isEmpty()) 6.dp else (8 - 6 * (stack.size - 1)).coerceAtLeast(2).dp),
            )
        }
    }
}

/** Two rows of logo chips that scroll sideways; tapping one opens it in the list. */
@Composable
private fun LogoChips(items: List<Connector>, onPick: (Connector) -> Unit) {
    val half = (items.size + 1) / 2
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(items.take(half), items.drop(half)).forEach { line ->
            Row(
                Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                line.forEach { c ->
                    Row(
                        Modifier
                            .clip(RoundedCornerShape(50))
                            .background(Rain.s1)
                            .border(1.dp, Rain.line, RoundedCornerShape(50))
                            .press(onClick = { onPick(c) })
                            .padding(start = 6.dp, end = 16.dp, top = 6.dp, bottom = 6.dp)
                            .semantics { contentDescription = "Logo ${c.name}" },
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Tile(c, 32.dp)
                        Text(c.name.substringBefore(" and "), color = Rain.ink, fontSize = 16.sp, maxLines = 1)
                    }
                }
            }
        }
    }
}

@Composable
private fun Shelves(shelf: Shelf, onPick: (Shelf) -> Unit) {
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Shelf.entries.forEach { s ->
            val on = s == shelf
            Box(
                Modifier
                    .clip(RoundedCornerShape(50))
                    .background(if (on) Rain.ink else Color.Transparent)
                    .press(onClick = { onPick(s) })
                    .semantics { contentDescription = "Show ${s.label}"; selected = on }
                    .heightIn(min = 40.dp)
                    .padding(horizontal = 16.dp, vertical = 9.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(s.label, color = if (on) Rain.bg else Rain.ink2, fontSize = 16.sp, fontWeight = if (on) Heavy else null)
            }
        }
    }
}

/** A logo on a white tile, the way app icons sit; or the phone's own glyph. */
@Composable
private fun Tile(c: Connector, size: Dp) {
    if (c.logos.isEmpty()) {
        GlyphTile(c.glyph ?: RainIcons.Apps, size)
        return
    }
    val shape = RoundedCornerShape(size * 0.28f)
    Box(
        Modifier.size(size).clip(shape).background(Color.White).border(1.dp, Rain.line, shape),
        contentAlignment = Alignment.Center,
    ) {
        if (c.logos.size == 1) {
            Image(painterResource(c.logos[0]), null, Modifier.size(size * 0.56f))
        } else {
            // Two logos share the tile, the second tucked under the first.
            Image(painterResource(c.logos[0]), null, Modifier.size(size * 0.46f).offset(x = -size * 0.12f, y = -size * 0.1f))
            Image(painterResource(c.logos[1]), null, Modifier.size(size * 0.4f).offset(x = size * 0.16f, y = size * 0.14f))
        }
    }
}

@Composable
private fun GlyphTile(glyph: ImageVector, size: Dp) {
    val shape = RoundedCornerShape(size * 0.28f)
    Box(Modifier.size(size).clip(shape).background(Rain.s2), contentAlignment = Alignment.Center) {
        Icon(glyph, null, tint = Rain.ink, modifier = Modifier.size(size * 0.5f))
    }
}

@Composable
private fun ConnectorRow(c: Connector, busy: Boolean, onConnect: () -> Unit, onOpen: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .press(onClick = onOpen)
            .heightIn(min = 72.dp)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Tile(c, 50.dp)
        Column(Modifier.weight(1f)) {
            Text(c.name, color = Rain.ink, fontWeight = Heavy, fontSize = 17.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                c.connectedLine ?: c.about,
                color = Rain.muted, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
        when {
            busy -> Note("…")
            c.connected || c.builtIn -> Pill(
                if (c.builtIn) "Open" else "Connected", onOpen,
                Modifier.semantics { contentDescription = "Manage ${c.name}" },
                kind = PillKind.Soft, height = 38.dp, padH = 14.dp,
            )
            else -> Pill(
                "Connect", onConnect,
                Modifier.semantics { contentDescription = "Connect ${c.name}" },
                kind = PillKind.Outline, height = 38.dp, padH = 14.dp,
            )
        }
    }
}

/** What opens under a row: sign-out, a key to paste, the phone's switches, the browser's sites. */
@Composable
private fun Details(
    c: Connector,
    app: RainApp,
    name: String,
    links: List<AppLink>,
    catalog: List<CatalogEntry>,
    onTexts: () -> Unit,
    onUnlink: (AppKind) -> Unit,
    onAdd: (CatalogEntry, String, String?) -> Unit,
) {
    val context = LocalContext.current
    when {
        c.id.startsWith("app-") -> {
            val link = links.firstOrNull { "app-${it.kind.name}" == c.id } ?: return
            Note("$name reads mail and calendar only, for your day brief and when you ask. Sign-in keys stay in this phone's secure store.")
            if (link.linked) Pill("Disconnect", { onUnlink(link.kind) }, kind = PillKind.Danger, height = 40.dp, padH = 16.dp)
        }
        c.id.startsWith("mcp-") -> {
            val entry = catalog.firstOrNull { "mcp-${it.name}" == c.id } ?: return
            if (c.connected) {
                Note("Connected. Turn it off, sign in again or remove it under Manage connections.")
                return
            }
            val auth = entry.auth
            if (auth is CatalogAuth.SignIn) {
                Note("You'll sign in on ${entry.name}'s own page.")
                return
            }
            var value by remember { mutableStateOf("") }
            val (hint, help) = when (auth) {
                is CatalogAuth.Token -> auth.hint to auth.helpUrl
                is CatalogAuth.Address -> auth.hint to auth.helpUrl
                else -> "" to ""
            }
            Note(hint)
            Field(
                value, { value = it },
                if (auth is CatalogAuth.Address) "Server address" else "Key",
                secret = auth !is CatalogAuth.Address,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill("Connect", {
                    if (auth is CatalogAuth.Address) onAdd(entry, value.trim(), null) else onAdd(entry, entry.url, value.trim())
                }, enabled = value.isNotBlank(), height = 40.dp, padH = 16.dp)
                if (help.isNotBlank()) {
                    Pill("Where to get it", {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(help)))
                    }, kind = PillKind.Outline, height = 40.dp, padH = 16.dp)
                }
            }
        }
        c.id == "texts" -> {
            if (c.connected) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Pill("Open texts", onTexts, height = 40.dp, padH = 16.dp)
                    Pill("Turn off", { app.prefs.setReadTexts(false) }, kind = PillKind.Outline, height = 40.dp, padH = 16.dp)
                }
            } else {
                Pill("Set up", onTexts, height = 40.dp, padH = 16.dp)
            }
            Note("$name only reads texts, on this phone. Texts with codes are skipped.")
        }
        c.id == "calendar" -> {
            Note("$name only reads the calendar, on this phone.")
            if (c.connected) Pill("Turn off", { app.prefs.setPhoneCalendar(false) }, kind = PillKind.Outline, height = 40.dp, padH = 16.dp)
        }
        c.id == "web" -> InternetCard(app)
        c.id == "browser" -> BrowserCard(name)
    }
}

/** A group row whose icon is any small picture, like a logo tile. */
@Composable
private fun GroupRowWith(
    title: String,
    sub: String?,
    picture: @Composable () -> Unit,
    onClick: () -> Unit,
    end: @Composable () -> Unit = {},
) {
    Row(
        Modifier
            .fillMaxWidth()
            .semantics { contentDescription = title }
            .press(onClick = onClick)
            .heightIn(min = 64.dp)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        picture()
        Column(Modifier.weight(1f)) {
            Text(title, color = Rain.ink, fontSize = 17.sp, fontWeight = Heavy)
            if (sub != null) Text(sub, color = Rain.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        end()
    }
}

/** Search, pinned above the tab bar. */
@Composable
private fun SearchBar(query: String, onQuery: (String) -> Unit, onDone: () -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(50))
            .background(Rain.s2)
            .border(1.dp, Rain.line, RoundedCornerShape(50))
            .heightIn(min = 54.dp)
            .padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(RainIcons.Search, null, tint = Rain.muted, modifier = Modifier.size(22.dp))
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text("Search connections", color = Rain.muted, fontSize = 17.sp)
            BasicTextField(
                value = query,
                onValueChange = onQuery,
                singleLine = true,
                textStyle = TextStyle(color = Rain.ink, fontSize = 17.sp),
                cursorBrush = SolidColor(Rain.ink),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Text, imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { onDone() }),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Search connections" },
            )
        }
        if (query.isNotEmpty()) {
            Icon(
                RainIcons.Close, "Clear search", tint = Rain.muted,
                modifier = Modifier.size(22.dp).press(onClick = { onQuery(""); onDone() }),
            )
        }
    }
}

/**
 * The places one brief line came from, as small marks: real logos for
 * Google Calendar and Outlook, this app's own glyphs for the rest. Several
 * when the same thing arrived from several places and was kept as one line.
 */
@Composable
internal fun SourceMarks(sources: List<String>) {
    if (sources.isEmpty()) return
    Row(
        Modifier
            .padding(end = 6.dp)
            .semantics { contentDescription = "From " + sources.joinToString(", ") },
        horizontalArrangement = Arrangement.spacedBy(3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        sources.distinct().take(4).forEach { source ->
            val logo = when (source) {
                "Google Calendar" -> R.drawable.logo_google_calendar
                "Gmail" -> R.drawable.logo_gmail
                "Outlook" -> R.drawable.logo_outlook
                else -> null
            }
            val shape = RoundedCornerShape(5.dp)
            if (logo != null) {
                Box(
                    Modifier.size(18.dp).clip(shape).background(Color.White).border(1.dp, Rain.line, shape),
                    contentAlignment = Alignment.Center,
                ) { Image(painterResource(logo), null, Modifier.size(12.dp)) }
            } else {
                val glyph = when (source) {
                    "Mail" -> RainIcons.Mail
                    "Texts" -> RainIcons.Texts
                    "Phone calendar" -> RainIcons.Calendar
                    else -> RainIcons.Tasks
                }
                Box(Modifier.size(18.dp).clip(shape).background(Rain.s2), contentAlignment = Alignment.Center) {
                    Icon(glyph, null, tint = Rain.ink2, modifier = Modifier.size(12.dp))
                }
            }
        }
    }
}
