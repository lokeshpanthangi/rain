package saneai.rain

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import kotlinx.coroutines.launch
import saneai.rain.ui.AskFirstDialog
import saneai.rain.ui.ChatController
import saneai.rain.ui.ChatPane
import saneai.rain.ui.CircleButton
import saneai.rain.ui.ConnectionsPage
import saneai.rain.ui.CurlMark
import saneai.rain.ui.GroupLabel
import saneai.rain.ui.HGap
import saneai.rain.ui.LeafDot
import saneai.rain.ui.MarkMotion
import saneai.rain.ui.MemoryScreen
import saneai.rain.ui.MessageBar
import saneai.rain.ui.Onboarding
import saneai.rain.ui.Pill
import saneai.rain.ui.PillKind
import saneai.rain.ui.Rain
import saneai.rain.ui.RainEase
import saneai.rain.ui.RainIcons
import saneai.rain.ui.RainTheme
import saneai.rain.ui.RoutinesScreen
import saneai.rain.ui.SettingsContent
import saneai.rain.ui.Wordmark
import saneai.rain.ui.io
import saneai.rain.ui.press
import saneai.rain.ui.whenText
import uniffi.rain_core.Conversation

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val app = application as RainApp
        handleSignIn(intent)
        setContent {
            val look by app.prefs.look.collectAsState()
            RainTheme(look) {
                val dark = Rain.c.isDark
                SideEffect {
                    WindowCompat.getInsetsController(window, window.decorView).apply {
                        isAppearanceLightStatusBars = !dark
                        isAppearanceLightNavigationBars = !dark
                    }
                }
                Root(app)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleSignIn(intent)
    }

    /** A connection's sign-in page sent the person back: finish signing in. */
    private fun handleSignIn(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme != "in.saneai.rain") return
        val app = application as RainApp
        SignIns.result.value = "Finishing sign-in…"
        Thread {
            val message = runCatching { app.core.finishMcpSignIn(data.toString(), AppTools(app)) }
                .fold(
                    onSuccess = { "Signed in to ${it.name}." },
                    onFailure = { it.message ?: "Sign-in didn't finish." },
                )
            SignIns.result.value = message
        }.start()
        setIntent(Intent(intent).setData(null))
    }
}

@Composable
private fun Root(app: RainApp) {
    val setUp by app.prefs.setUp.collectAsState()
    var name by remember { mutableStateOf("RAIN") }
    LaunchedEffect(Unit) { io { app.core.assistantName() }.onSuccess { name = it } }
    val reduced = saneai.rain.ui.LocalReducedMotion.current

    Box(Modifier.fillMaxSize().background(Rain.bg)) {
        AnimatedContent(
            targetState = setUp,
            transitionSpec = {
                if (reduced) fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                else (fadeIn(tween(360, easing = RainEase)) + slideInVertically(tween(360, easing = RainEase)) { 30 }) togetherWith
                    fadeOut(tween(200))
            },
            label = "setup",
        ) { done ->
            if (done) {
                Home(app, name) { name = it }
            } else {
                Onboarding(app, name, onName = { name = it }, onDone = { app.prefs.finishSetUp() })
            }
        }
        AskFirstDialog()
    }
}

private enum class Tab(val label: String) { Chat("Chat"), Routines("Routines") }
private enum class Page { None, Memory, Connections }

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Home(app: RainApp, name: String, onName: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    val chat = remember { ChatController(app, scope) }
    var tab by remember { mutableStateOf(Tab.Chat) }
    var page by remember { mutableStateOf(Page.None) }
    var drawer by remember { mutableStateOf(false) }
    var settings by remember { mutableStateOf(false) }
    val look by app.prefs.look.collectAsState()
    val asking by AppTools.asking.collectAsState()
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    val density = LocalDensity.current
    var topPx by remember { mutableIntStateOf(0) }
    var dockPx by remember { mutableIntStateOf(0) }
    val top = with(density) { topPx.toDp() }
    val bottom = with(density) { dockPx.toDp() }
    val keyboard = WindowInsets.isImeVisible

    LaunchedEffect(Unit) { chat.open(null) }

    BackHandler(enabled = settings || drawer || page != Page.None || tab != Tab.Chat) {
        when {
            settings -> settings = false
            drawer -> drawer = false
            page != Page.None -> page = Page.None
            else -> tab = Tab.Chat
        }
    }

    val title = when {
        page == Page.Memory -> "Memory"
        page == Page.Connections -> "Connections"
        tab == Tab.Routines -> "Routines"
        else -> chat.label
    }

    Box(Modifier.fillMaxSize().background(Rain.bg)) {
        // What the bars float over.
        AnimatedContent(
            targetState = Triple(page, tab, chat.space),
            transitionSpec = {
                if (reduced) fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                else (fadeIn(tween(360, easing = RainEase)) + slideInVertically(tween(360, easing = RainEase)) { it / 40 }) togetherWith
                    fadeOut(tween(160))
            },
            label = "screen",
        ) { (p, t, _) ->
            when {
                p == Page.Memory -> MemoryScreen(app, name, top, bottom + 16.dp)
                p == Page.Connections -> ConnectionsPage(app, top, bottom + 16.dp)
                t == Tab.Routines -> RoutinesScreen(app, name, top, bottom + 16.dp) { id ->
                    chat.open(id)
                    tab = Tab.Chat
                }
                else -> ChatPane(chat, app, name, top, bottom)
            }
        }

        // Soft fades so text slides under the bars, not into them.
        Box(
            Modifier
                .fillMaxWidth()
                .height(top + 12.dp)
                .background(Brush.verticalGradient(listOf(Rain.bg, Rain.bg, Color.Transparent))),
        )
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(bottom + 12.dp)
                .background(Brush.verticalGradient(listOf(Color.Transparent, Rain.bg, Rain.bg))),
        )

        TopBar(
            title = title,
            needs = if (asking != null) 1 else 0,
            busy = chat.busy,
            onDrawer = { drawer = true },
            onConnections = { page = Page.Connections },
            onSettings = { settings = true },
            modifier = Modifier.onSizeChanged { topPx = it.height },
        )

        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .imePadding()
                .navigationBarsPadding()
                .padding(start = 12.dp, end = 12.dp, bottom = 10.dp)
                .onSizeChanged { dockPx = it.height },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (page == Page.None && tab == Tab.Chat) MessageBar(chat, app, name)
            if (!keyboard) {
                NavRow(
                    tab = tab,
                    memory = page == Page.Memory,
                    onTab = { tab = it; page = Page.None },
                    onMemory = { page = if (page == Page.Memory) Page.None else Page.Memory },
                )
            }
        }

        Drawer(
            open = drawer,
            app = app,
            chat = chat,
            onClose = { drawer = false },
            onPick = { id ->
                drawer = false
                page = Page.None
                tab = Tab.Chat
                if (id == null) chat.open(null) else if (id.isEmpty()) chat.startNew() else chat.open(id)
            },
            onSettings = { drawer = false; settings = true },
        )

        Sheet(open = settings, onClose = { settings = false }) {
            SettingsContent(
                app = app,
                look = look,
                onLook = { app.prefs.setLook(it) },
                name = name,
                onName = onName,
                onConnections = { settings = false; page = Page.Connections },
                bottom = 40.dp,
            )
        }
    }
}

@Composable
private fun TopBar(
    title: String,
    needs: Int,
    busy: Boolean,
    onDrawer: () -> Unit,
    onConnections: () -> Unit,
    onSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(start = 12.dp, end = 12.dp, top = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        CircleButton(RainIcons.Menu, "Spaces", onDrawer)
        Row(
            Modifier
                .weight(1f)
                .height(56.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(28.dp))
                .padding(start = 8.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(40.dp).clip(CircleShape).background(Rain.s3), contentAlignment = Alignment.Center) {
                CurlMark(24.dp, motion = if (busy) MarkMotion.Thinking else MarkMotion.Still)
            }
            HGap(10.dp)
            Column(Modifier.weight(1f)) {
                Text(title, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (needs > 0) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        LeafDot(size = 7.dp)
                        Text(
                            if (needs == 1) "1 needs you" else "$needs need you",
                            color = Rain.goInk,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                            maxLines = 1,
                        )
                    }
                }
                // With nothing waiting, the title stands alone: a cut-off
                // "Nothing" read like an error on narrow phones.
            }
        }
        Row(
            Modifier
                .height(56.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(28.dp))
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CircleButton(RainIcons.Apps, "Connections", onConnections, size = 46.dp, edge = null, iconSize = 22.dp)
            CircleButton(RainIcons.Person, "Settings", onSettings, size = 46.dp, edge = null, iconSize = 22.dp)
        }
    }
}

@Composable
private fun NavRow(tab: Tab, memory: Boolean, onTab: (Tab) -> Unit, onMemory: () -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .height(68.dp)
                .clip(RoundedCornerShape(34.dp))
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(34.dp))
                .padding(6.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Tab.entries.forEach { t ->
                val here = t == tab && !memory
                Column(
                    Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .press(haptic = true) { onTab(t) }
                        .clip(RoundedCornerShape(28.dp))
                        .background(if (here) Rain.s3 else Rain.s1)
                        .then(if (here) Modifier.border(1.dp, Rain.line2, RoundedCornerShape(28.dp)) else Modifier),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    val icon: ImageVector = if (t == Tab.Chat) RainIcons.Chat else RainIcons.Routines
                    Icon(icon, null, tint = if (here) Rain.ink else Rain.muted, modifier = Modifier.size(22.dp))
                    Text(t.label, color = if (here) Rain.ink else Rain.muted, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                }
            }
        }
        CircleButton(
            RainIcons.Memory,
            "Memory",
            onMemory,
            size = 68.dp,
            fill = if (memory) Rain.s3 else Rain.s1,
            edge = if (memory) Rain.line2 else Rain.line,
        )
    }
}

/** Spaces: "Everything", then one per conversation, sliding in from the left. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Drawer(
    open: Boolean,
    app: RainApp,
    chat: ChatController,
    onClose: () -> Unit,
    onPick: (String?) -> Unit,
    onSettings: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    val mainChat by app.prefs.mainChat.collectAsState()
    var spaces by remember { mutableStateOf<List<Conversation>>(emptyList()) }
    var deleting by remember { mutableStateOf<Conversation?>(null) }

    suspend fun reload() {
        io { app.core.listConversations() }.onSuccess { list -> spaces = list.filter { it.id != mainChat } }
    }
    LaunchedEffect(open, mainChat) { if (open) reload() }

    AnimatedVisibility(open, enter = fadeIn(tween(if (reduced) 0 else 280)), exit = fadeOut(tween(if (reduced) 0 else 220))) {
        Box(
            Modifier
                .fillMaxSize()
                .background(Rain.scrim)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose),
        )
    }
    AnimatedVisibility(
        open,
        enter = slideInHorizontally(tween(if (reduced) 0 else 380, easing = RainEase)) { -it },
        exit = slideOutHorizontally(tween(if (reduced) 0 else 260, easing = RainEase)) { -it },
    ) {
        Column(
            Modifier
                .width(318.dp)
                .fillMaxHeight()
                .clip(RoundedCornerShape(topEnd = 30.dp, bottomEnd = 30.dp))
                .background(Rain.drawer)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(horizontal = 14.dp, vertical = 16.dp),
        ) {
            Row(Modifier.padding(start = 8.dp, bottom = 18.dp), verticalAlignment = Alignment.CenterVertically) {
                CurlMark(32.dp, motion = MarkMotion.Idle)
                HGap(12.dp)
                Wordmark(size = 30)
            }
            SpaceRow("Everything", "Your main space", chat.space == null) { onPick(null) }
            GroupLabel("Spaces")
            LazyColumn(Modifier.weight(1f)) {
                items(spaces, key = { it.id }) { space ->
                    Box(
                        Modifier.combinedClickable(
                            onClick = { onPick(space.id) },
                            onLongClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                deleting = space
                            },
                        ),
                    ) {
                        SpaceRow(space.title, whenText(space.updatedAt), chat.space == space.id, null)
                    }
                }
                item {
                    Pill(
                        "New space",
                        onClick = { onPick("") },
                        kind = PillKind.Outline,
                        icon = RainIcons.Plus,
                        height = 48.dp,
                        modifier = Modifier.padding(top = 12.dp),
                    )
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircleButton(RainIcons.Person, "Settings", onSettings)
                HGap(12.dp)
                Text("Hold a space to delete it", color = Rain.faint, fontSize = 13.sp)
            }
        }
    }

    deleting?.let { space ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            containerColor = Rain.s1,
            title = { Text("Delete \"${space.title}\"?", color = Rain.ink, fontWeight = FontWeight.Bold) },
            text = { Text("Its messages are removed from this phone. This can't be undone.", color = Rain.ink2) },
            confirmButton = {
                TextButton(onClick = {
                    deleting = null
                    scope.launch {
                        io { app.core.deleteConversation(space.id) }.onSuccess {
                            if (chat.space == space.id) chat.open(null)
                            reload()
                        }
                    }
                }) { Text("Delete", color = Rain.danger, fontWeight = FontWeight.Bold) }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text("Keep", color = Rain.ink) } },
        )
    }
}

@Composable
private fun SpaceRow(title: String, sub: String, here: Boolean, onClick: (() -> Unit)?) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(if (here) Rain.s2 else Color.Transparent)
            .then(if (onClick != null) Modifier.press(onClick = onClick) else Modifier)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(Rain.s3), contentAlignment = Alignment.Center) {
            Icon(RainIcons.Space, null, tint = Rain.ink, modifier = Modifier.size(20.dp))
        }
        HGap(12.dp)
        Column(Modifier.weight(1f)) {
            Text(title, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(sub, color = Rain.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** A sheet that rises from the bottom over a scrim, with a handle and Done. */
@Composable
private fun Sheet(open: Boolean, onClose: () -> Unit, content: @Composable () -> Unit) {
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    AnimatedVisibility(open, enter = fadeIn(tween(if (reduced) 0 else 280)), exit = fadeOut(tween(if (reduced) 0 else 220))) {
        Box(
            Modifier
                .fillMaxSize()
                .background(Rain.scrim)
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose),
        )
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(
            open,
            enter = slideInVertically(tween(if (reduced) 0 else 420, easing = RainEase)) { it },
            exit = slideOutVertically(tween(if (reduced) 0 else 280, easing = RainEase)) { it },
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .fillMaxHeight(0.93f)
                    .clip(RoundedCornerShape(topStart = 32.dp, topEnd = 32.dp))
                    .background(Rain.sheet2)
                    .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                    .imePadding(),
            ) {
                Box(Modifier.fillMaxWidth().padding(top = 10.dp), contentAlignment = Alignment.Center) {
                    Box(Modifier.size(width = 40.dp, height = 5.dp).clip(CircleShape).background(Rain.line2))
                }
                Row(
                    Modifier.fillMaxWidth().padding(start = 22.dp, end = 14.dp, top = 10.dp, bottom = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Settings", color = Rain.ink, fontWeight = FontWeight(800), fontSize = 28.sp, modifier = Modifier.weight(1f))
                    Pill("Done", onClose, kind = PillKind.Soft, height = 42.dp)
                }
                Box(Modifier.weight(1f)) { content() }
            }
        }
    }
}
