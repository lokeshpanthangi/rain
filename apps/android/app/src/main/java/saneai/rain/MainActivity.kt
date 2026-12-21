package saneai.rain

import androidx.compose.ui.semantics.contentDescription
import kotlin.math.roundToInt
import androidx.compose.ui.unit.IntOffset
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.animation.core.Animatable
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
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
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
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
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.text.TextStyle
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.first
import androidx.compose.runtime.snapshotFlow
import saneai.rain.ui.AskFirstDialog
import saneai.rain.ui.BrowserSheet
import saneai.rain.ui.BriefScreen
import saneai.rain.ui.BillsScreen
import saneai.rain.ui.TripsScreen
import saneai.rain.ui.TasksScreen
import saneai.rain.ui.TextsScreen
import saneai.rain.ui.ChatController
import saneai.rain.ui.ChatPane
import saneai.rain.ui.CircleButton
import saneai.rain.ui.agentGlow
import saneai.rain.ui.ConnectionsPage
import saneai.rain.ui.RainMark
import saneai.rain.ui.GroupLabel
import saneai.rain.ui.HGap
import saneai.rain.ui.LeafDot
import saneai.rain.ui.Mood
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
    /** Android's sheet asking whether RAIN may read the one sign-in text that came. */
    private val smsConsent = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == android.app.Activity.RESULT_OK) SmsConsent.result(result.data)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val app = application as RainApp
        SmsConsent.launcher = smsConsent
        handleSignIn(intent)
        handleOpen(intent)
        handleShare(intent)
        handleAssist(intent)
        Browser.warm(this)
        Browser.attachActivity(this)
        setContent {
            val look by app.prefs.look.collectAsState()
            val size by app.prefs.size.collectAsState()
            RainTheme(look, size) {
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

    override fun onDestroy() {
        Browser.activityGone(this)
        super.onDestroy()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleSignIn(intent)
        handleOpen(intent)
        handleShare(intent)
        handleAssist(intent)
    }

    override fun onPause() {
        super.onPause()
        Jobs.visible = false
    }

    override fun onResume() {
        super.onResume()
        Jobs.visible = true
        Phone.checkAssistantRole(application as RainApp)
        // Keeps the place circles near where the phone is; at most every three hours.
        kotlin.concurrent.thread(name = "rain-fences") { Places.syncFences(application as RainApp) }
    }

    /** Opened from the phone's assistant gesture: a fresh chat, listening if the mic is allowed. */
    private fun handleAssist(intent: Intent?) {
        if (intent?.action != Intent.ACTION_ASSIST) return
        Opens.target.value = "assist"
        // Listen at once only when the phone itself chose RAIN as its
        // assistant; another app sending the same intent just opens a chat.
        Opens.listen.value = Phone.isDefaultAssistant(this)
        setIntent(Intent(intent).setAction(Intent.ACTION_MAIN))
    }

    /** Words shared from another app (a text, a link): put them in the chat box. */
    private fun handleShare(intent: Intent?) {
        if (intent?.action != Intent.ACTION_SEND && intent?.action != Intent.ACTION_SEND_MULTIPLE) return
        // Photos and files: they go on a new chat's message, read on the phone.
        val streams = buildList {
            if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
                streamList(intent)?.let { addAll(it) }
            } else {
                stream(intent)?.let { add(it) }
            }
        }.filter { it.scheme == "content" && it.authority != "$packageName.files" }
        if (streams.isNotEmpty()) {
            Opens.files.value = streams.take(8)
            val words = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
            if (words.isNotEmpty()) Opens.shared.value = words.take(8000)
            setIntent(Intent(intent).setAction(Intent.ACTION_MAIN))
            return
        }
        if (intent.action != Intent.ACTION_SEND) return
        val words = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.trim().orEmpty()
        val text = listOf(subject, words).filter { it.isNotEmpty() }.distinct().joinToString("\n")
        if (text.isNotEmpty()) Opens.shared.value = text.take(8000)
        setIntent(Intent(intent).setAction(Intent.ACTION_MAIN))
    }

    @Suppress("DEPRECATION")
    private fun stream(intent: Intent): android.net.Uri? =
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            intent.getParcelableExtra(Intent.EXTRA_STREAM, android.net.Uri::class.java)
        } else {
            intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }

    @Suppress("DEPRECATION")
    private fun streamList(intent: Intent): List<android.net.Uri>? =
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, android.net.Uri::class.java)
        } else {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
        }

    /** A note was tapped: open the page it's about. */
    private fun handleOpen(intent: Intent?) {
        val open = intent?.getStringExtra(RoutineRunner.OPEN) ?: return
        // "assist" belongs to the home-button gesture alone.
        if (open != "assist") Opens.target.value = open
        intent.removeExtra(RoutineRunner.OPEN)
    }

    /** A sign-in page sent the person back: finish signing in. */
    private fun handleSignIn(intent: Intent?) {
        val data = intent?.data ?: return
        val app = application as RainApp
        val url = data.toString()
        val ours = data.scheme == "in.saneai.rain" || data.scheme?.startsWith("com.googleusercontent.apps.") == true
        if (!ours) return
        SignIns.result.value = "Finishing sign-in…"
        Thread {
            val host = AppTools(app)
            val message = if (runCatching { app.core.isAppSignIn(url) }.getOrDefault(false)) {
                runCatching { app.core.finishAppSignIn(url, host) }.fold(
                    onSuccess = { link ->
                        Briefs.stale.value = true
                        "Connected ${link.name}" + if (link.account.isNotBlank()) " as ${link.account}." else "."
                    },
                    onFailure = { it.message ?: "Sign-in didn't finish." },
                )
            } else {
                runCatching { app.core.finishMcpSignIn(url, host) }.fold(
                    onSuccess = { "Signed in to ${it.name}." },
                    onFailure = { it.message ?: "Sign-in didn't finish." },
                )
            }
            SignIns.result.value = message
        }.start()
        setIntent(Intent(intent).setData(null))
    }
}

@Composable
private fun Root(app: RainApp) {
    val setUp by app.prefs.setUp.collectAsState()
    var name by remember { mutableStateOf("RAIN") }
    // Read again after each reply: Mira can change her own name when asked.
    val writing by Work.replies.collectAsState()
    LaunchedEffect(writing) { io { app.core.assistantName() }.onSuccess { name = it } }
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
        saneai.rain.ui.SecretDialog()
        BrowserSheet(name)
        saneai.rain.ui.MapSheet(app)
    }
}

/**
 * The four places under the bars, in the order they sit side by side:
 * moving to one further right slides in from the right, and back from the left.
 */
private enum class Screen(val label: String) {
    Chat("Chat"),
    Today("Today"),
    Tasks("Tasks"),
    Routines("Scheduled"),
    Memory("Memory"),
    Skills("Skills"),
    Connections("Connections"),
    Texts("Texts"),
    Bills("Bills"),
    Trips("Trips"),
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Home(app: RainApp, name: String, onName: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    // The chat lives with the app, not this screen: a reply goes on with RAIN closed.
    val chat = remember { app.chat ?: ChatController(app, app.scope).also { app.chat = it } }
    var screen by rememberSaveable { mutableStateOf(Screen.Chat) }
    var drawer by rememberSaveable { mutableStateOf(false) }
    // True while the person reads back up the chat: the tabs step aside.
    var readingBack by remember { mutableStateOf(false) }
    // The day the Today page shows (null is today), and its calendar.
    var briefDay by remember { mutableStateOf<java.time.LocalDate?>(null) }
    var pickingDay by remember { mutableStateOf(false) }
    LaunchedEffect(screen, chat.conversationId) { readingBack = false }
    var settings by rememberSaveable { mutableStateOf(false) }
    var adding by rememberSaveable { mutableStateOf(false) }
    val context = androidx.compose.ui.platform.LocalContext.current
    val browserWorking by Browser.working.collectAsState()
    val browserActive by Browser.active.collectAsState()
    val browserHeld by Browser.held.collectAsState()
    // Mira is using the browser: acting now, or mid-reply with a page open.
    val browsing = browserWorking || (chat.busy && browserActive && !browserHeld)
    LaunchedEffect(chat.color) { Browser.space.value = chat.color }
    val pick = saneai.rain.ui.rememberAttachers(chat)
    // The open space outlives a restart of the screen, like the tab does.
    var openSpace by rememberSaveable { mutableStateOf<String?>(null) }
    val look by app.prefs.look.collectAsState()
    val asking by AppTools.asking.collectAsState()
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    val density = LocalDensity.current
    var topPx by remember { mutableIntStateOf(0) }
    var dockPx by remember { mutableIntStateOf(0) }
    val top = with(density) { topPx.toDp() }
    val bottom = with(density) { dockPx.toDp() }
    val keyboard = WindowInsets.isImeVisible

    LaunchedEffect(Unit) { if (openSpace.isNullOrEmpty()) chat.open(null) else chat.open(openSpace) }
    LaunchedEffect(chat.space) { openSpace = chat.space }

    // A tapped note names the page it's about.
    val target by Opens.target.collectAsState()
    LaunchedEffect(target) {
        val open = target ?: return@LaunchedEffect
        Opens.target.value = null
        drawer = false
        settings = false
        when {
            open == "brief" -> screen = Screen.Today
            open == "tasks" -> screen = Screen.Tasks
            open == "bills" -> screen = Screen.Bills
            open == "trips" -> screen = Screen.Trips
            open == "update" -> saneai.rain.Updates.later.value = false
            open == "ask" -> {
                // A reply under way in the open chat keeps going in parallel.
                chat.startNew()
                screen = Screen.Chat
            }
            // The assistant gesture never stops work under way: it shows it instead.
            open == "assist" -> {
                if (!chat.busy) chat.startNew()
                screen = Screen.Chat
            }
            open.startsWith("chat:") -> {
                chat.open(open.removePrefix("chat:"))
                screen = Screen.Chat
            }
        }
    }

    // Background jobs: their cards follow them, and a report shows as it lands.
    LaunchedEffect(Unit) { Jobs.tick.collect { chat.loadJobs() } }
    LaunchedEffect(Unit) { Jobs.chats.collect { id -> if (id == chat.conversationId) chat.refresh(id) } }
    // RAINMO every 5 minutes runs only while RAIN is open; Android wakes background work every 15 at most.
    LaunchedEffect(Unit) {
        while (true) {
            kotlinx.coroutines.delay(5 * 60 * 1000L)
            if (Jobs.visible && Rainmo.everyMinutes(app) == 5) Rainmo.pass(app)
        }
    }

    // Something shared from another app lands in the chat box, for the person to add to and send.
    val shared by Opens.shared.collectAsState()
    LaunchedEffect(shared) {
        val words = shared ?: return@LaunchedEffect
        Opens.shared.value = null
        drawer = false
        settings = false
        screen = Screen.Chat
        chat.edit(if (chat.draft.isBlank()) words else chat.draft.trimEnd() + "\n\n" + words)
    }

    // Photos or files shared from another app start a new chat with them attached.
    val sharedFiles by Opens.files.collectAsState()
    LaunchedEffect(sharedFiles) {
        val uris = sharedFiles ?: return@LaunchedEffect
        Opens.files.value = null
        drawer = false
        settings = false
        screen = Screen.Chat
        chat.startNew()
        chat.attach(app, uris)
    }

    // The person handed the browser back mid-task: the assistant carries on by itself.
    LaunchedEffect(Unit) {
        Browser.handedBack.collect {
            snapshotFlow { chat.busy }.first { !it }
            chat.send("I've handed the browser back. Carry on from where you stopped.")
        }
    }

    // A reminder was set but notifications are off: ask once, right then.
    val needsNotes by Reminders.needsNotifications.collectAsState()
    val askNotes = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    LaunchedEffect(needsNotes) {
        if (needsNotes) {
            Reminders.needsNotifications.value = false
            if (android.os.Build.VERSION.SDK_INT >= 33) askNotes.launch(android.Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    BackHandler(enabled = settings || drawer || pickingDay || screen != Screen.Chat) {
        when {
            pickingDay -> pickingDay = false
            settings -> settings = false
            drawer -> drawer = false
            screen == Screen.Texts -> screen = Screen.Connections
            screen == Screen.Bills || screen == Screen.Trips -> screen = Screen.Today
            else -> screen = Screen.Chat
        }
    }

    Box(Modifier.fillMaxSize().background(Rain.bg)) {
        // What the bars float over. The chat's key is the chat the person
        // opened, not its id, so the first message in a new space doesn't
        // swap the screen out from under the reply.
        AnimatedContent(
            targetState = screen to chat.opened,
            transitionSpec = {
                val (from, fromChat) = initialState
                val (to, toChat) = targetState
                when {
                    reduced -> fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                    from == to && fromChat != toChat ->
                        fadeIn(tween(260, 60, RainEase)) togetherWith fadeOut(tween(140))
                    else -> {
                        val dir = if (to.ordinal > from.ordinal) 1 else -1
                        (fadeIn(tween(280, 70, RainEase)) + slideInHorizontally(tween(380, easing = RainEase)) { dir * it / 8 }) togetherWith
                            (fadeOut(tween(150)) + slideOutHorizontally(tween(380, easing = RainEase)) { -dir * it / 12 })
                    }
                }.using(SizeTransform(clip = false))
            },
            contentKey = { (s, opened) -> if (s == Screen.Chat) "chat-$opened" else s.name },
            label = "screen",
        ) { (s, _) ->
            when (s) {
                Screen.Chat -> ChatPane(chat, app, name, top, bottom, onReadingBack = { readingBack = it })
                Screen.Routines -> RoutinesScreen(app, name, top, bottom) { id ->
                    chat.open(id)
                    screen = Screen.Chat
                }
                Screen.Today -> BriefScreen(
                    app, name, top, bottom,
                    day = briefDay,
                    onDay = { briefDay = it },
                    onConnections = { screen = Screen.Connections },
                    onTasks = { screen = Screen.Tasks },
                    onTexts = { screen = Screen.Texts },
                    onBills = { screen = Screen.Bills },
                    onTrips = { screen = Screen.Trips },
                    onRoutineChat = { id ->
                        chat.open(id)
                        screen = Screen.Chat
                    },
                )
                Screen.Tasks -> TasksScreen(app, name, top, bottom)
                Screen.Memory -> MemoryScreen(app, name, top, bottom)
                Screen.Skills -> saneai.rain.ui.SkillsScreen(app, name, top, bottom, chat.conversationId)
                Screen.Connections -> ConnectionsPage(app, name, top, bottom, onTexts = { screen = Screen.Texts })
                Screen.Texts -> TextsScreen(app, name, top, bottom)
                Screen.Bills -> BillsScreen(app, name, top, bottom)
                Screen.Trips -> TripsScreen(app, name, top, bottom)
            }
        }

        // Behind each bar: solid right up to its edge, so nothing shows in
        // the gaps between the pills, then a short fade into the page.
        BarBackdrop(top, fromTop = true)
        BarBackdrop(bottom, fromTop = false, modifier = Modifier.align(Alignment.BottomCenter))

        // The Today calendar slides down from under the top bar.
        saneai.rain.ui.DayCalendar(
            app = app,
            open = pickingDay && screen == Screen.Today,
            top = top,
            shown = briefDay ?: java.time.LocalDate.now(),
            onPick = { picked ->
                pickingDay = false
                briefDay = picked.takeIf { it != java.time.LocalDate.now() }
            },
            onClose = { pickingDay = false },
        )

        TopBar(
            title = when (screen) {
                Screen.Chat -> chat.label
                Screen.Today -> briefDay?.let { saneai.rain.ui.shortDay(it) } ?: screen.label
                else -> screen.label
            },
            // On Today the pill opens the calendar, and shows its icon.
            calendar = screen == Screen.Today,
            onTitle = { if (screen == Screen.Today) pickingDay = !pickingDay else drawer = true },
            needs = if (asking != null) 1 else 0,
            busy = chat.busy,
            onDrawer = { drawer = true },
            onConnections = { screen = if (screen == Screen.Connections) Screen.Chat else Screen.Connections },
            onSettings = { settings = true },
            modifier = Modifier.onSizeChanged { topPx = it.height },
        )

        // A newer RAIN on saneai.in: Update available, with Install.
        saneai.rain.ui.UpdateBanner(app, Modifier.align(Alignment.TopCenter).padding(top = top + 6.dp))

        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                // Measured with the keyboard, the gesture bar and the margin
                // under it, so pages end above everything the dock covers.
                .onSizeChanged { dockPx = it.height }
                .imePadding()
                .navigationBarsPadding()
                .padding(start = 12.dp, end = 12.dp, bottom = 10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            AnimatedVisibility(
                visible = screen == Screen.Chat,
                enter = if (reduced) EnterTransition.None else fadeIn(tween(220, 80)) + expandVertically(tween(300, easing = RainEase), expandFrom = Alignment.Bottom),
                exit = if (reduced) ExitTransition.None else fadeOut(tween(120)) + shrinkVertically(tween(260, easing = RainEase), shrinkTowards = Alignment.Bottom),
            ) { MessageBar(chat, app, name, onAdd = { adding = true }) }
            AnimatedVisibility(
                visible = !keyboard && !(screen == Screen.Chat && readingBack),
                enter = if (reduced) EnterTransition.None else fadeIn(tween(200)) + expandVertically(tween(260, easing = RainEase), expandFrom = Alignment.Top),
                exit = if (reduced) ExitTransition.None else fadeOut(tween(120)) + shrinkVertically(tween(240, easing = RainEase), shrinkTowards = Alignment.Top),
            ) {
                NavRow(
                    screen = screen,
                    onPick = { pickingDay = false; screen = it },
                    browsing = browsing,
                    glow = saneai.rain.ui.glowColor(chat.color),
                    onBrowser = { Browser.openForPerson(context) },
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
                screen = Screen.Chat
                if (id == null) chat.open(null) else if (id.isEmpty()) chat.startNew() else chat.open(id)
            },
            onSettings = { drawer = false; settings = true },
            onMemory = { drawer = false; screen = Screen.Memory },
        )

        saneai.rain.ui.AddSheet(
            open = adding,
            onClose = { adding = false },
            pick = pick,
            rows = listOf(
                saneai.rain.ui.AddRow(saneai.rain.ui.RainIcons.Apps, "Connections", "Mail, calendar and the apps $name can use") { screen = Screen.Connections },
                saneai.rain.ui.AddRow(saneai.rain.ui.RainIcons.Skills, "Skills", "Steps $name follows for jobs you ask for again") { screen = Screen.Skills },
                saneai.rain.ui.AddRow(saneai.rain.ui.RainIcons.Routines, "Scheduled", "Nudges and work $name does on a schedule") { screen = Screen.Routines },
                saneai.rain.ui.AddRow(saneai.rain.ui.RainIcons.Chat, "New chat", "Start fresh in this space") { screen = Screen.Chat; chat.startNew() },
            ),
        )

        Sheet(open = settings, onClose = { settings = false }) {
            SettingsContent(
                app = app,
                look = look,
                onLook = { app.prefs.setLook(it) },
                name = name,
                onName = onName,
                onConnections = { settings = false; screen = Screen.Connections },
                bottom = 40.dp,
            )
        }
    }
}

/** The page colour behind a floating bar of [height], fading out toward the page. */
@Composable
private fun BarBackdrop(height: Dp, fromTop: Boolean, modifier: Modifier = Modifier) {
    // Shorter than the room pages leave under the bars, so nothing at rest sits in it.
    val fade = 16.dp
    Column(modifier.fillMaxWidth()) {
        if (!fromTop) Box(Modifier.fillMaxWidth().height(fade).background(Brush.verticalGradient(listOf(Color.Transparent, Rain.bg))))
        Box(Modifier.fillMaxWidth().height(height).background(Rain.bg))
        if (fromTop) Box(Modifier.fillMaxWidth().height(fade).background(Brush.verticalGradient(listOf(Rain.bg, Color.Transparent))))
    }
}

@Composable
private fun TopBar(
    title: String,
    needs: Int,
    busy: Boolean,
    onDrawer: () -> Unit,
    calendar: Boolean = false,
    onTitle: () -> Unit = onDrawer,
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
        // The title opens Spaces too, as the menu button does; on Today it
        // opens the calendar.
        Row(
            Modifier
                .weight(1f)
                .height(56.dp)
                .clip(RoundedCornerShape(28.dp))
                .press(onClick = onTitle)
                .then(if (calendar) Modifier.semantics { contentDescription = "$title, pick a day" } else Modifier)
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(28.dp))
                .padding(start = 20.dp, end = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (calendar) {
                Icon(RainIcons.Calendar, null, tint = Rain.ink, modifier = Modifier.padding(end = 10.dp).size(20.dp))
            }
            // Just the space's name: no RAIN mark in the pill (Nani, Dec 15).
            Column(Modifier.weight(1f)) {
                // Shrinks a step or two before it cuts off, so "Connections"
                // or a space's name still reads with large text.
                BasicText(
                    title,
                    style = TextStyle(color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 16.sp),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = 16.sp, stepSize = 1.sp),
                )
                if (needs > 0) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        LeafDot(size = 7.dp)
                        // Shrinks before it cuts, like the title, so large
                        // text never leaves a half sentence like "1 needs".
                        BasicText(
                            if (needs == 1) "1 needs you" else "$needs need you",
                            style = TextStyle(color = Rain.goInk, fontWeight = FontWeight.Bold, fontSize = 13.sp),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            autoSize = TextAutoSize.StepBased(minFontSize = 10.sp, maxFontSize = 13.sp, stepSize = 0.5.sp),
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

/**
 * Chat, Today, Tasks and Routines in one pill, Memory in its own circle. The light patch
 * behind the chosen tab slides to the tab you pick.
 */
private fun tabIcon(t: Screen) = when (t) {
    Screen.Today -> RainIcons.Sun
    Screen.Tasks -> RainIcons.Tasks
    Screen.Routines -> RainIcons.Routines
    else -> RainIcons.Chat
}

@Composable
private fun NavRow(screen: Screen, onPick: (Screen) -> Unit, browsing: Boolean, glow: Color, onBrowser: () -> Unit) {
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    val tabs = listOf(Screen.Chat, Screen.Today, Screen.Tasks, Screen.Routines)
    val chosen = tabs.indexOf(screen)
    val slide by animateFloatAsState(
        targetValue = chosen.coerceAtLeast(0).toFloat(),
        animationSpec = if (reduced) tween(0) else spring(dampingRatio = 0.82f, stiffness = Spring.StiffnessMediumLow),
        label = "tab",
    )
    val patch by animateFloatAsState(
        targetValue = if (chosen >= 0) 1f else 0f,
        animationSpec = tween(if (reduced) 0 else 200),
        label = "patch",
    )
    Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
        BoxWithConstraints(
            Modifier
                .weight(1f)
                .height(68.dp)
                .clip(RoundedCornerShape(34.dp))
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(34.dp))
                .padding(6.dp),
        ) {
            val part = maxWidth / tabs.size
            Box(
                Modifier
                    .offset(x = part * slide)
                    .width(part)
                    .fillMaxHeight()
                    .graphicsLayer { alpha = patch }
                    .clip(RoundedCornerShape(28.dp))
                    .background(Rain.s3)
                    .border(1.dp, Rain.line2, RoundedCornerShape(28.dp)),
            )
            Row(Modifier.fillMaxSize()) {
                tabs.forEach { t ->
                    val here = t == screen
                    val tint by animateColorAsState(if (here) Rain.ink else Rain.muted, tween(if (reduced) 0 else 200), label = "tint")
                    Column(
                        Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(RoundedCornerShape(28.dp))
                            // Read out as a tab: the click's own role would otherwise win.
                            .press(role = Role.Tab, haptic = true) { onPick(t) }
                            .semantics {
                                selected = here
                                contentDescription = t.label
                            },
                        verticalArrangement = Arrangement.Center,
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        // Icons only (Nani, Dec 15); the name is read out.
                        Icon(tabIcon(t), null, tint = tint, modifier = Modifier.size(26.dp))
                    }
                }
            }
        }
        // The browser: open it to use it yourself, or watch Mira. It glows
        // in the space's colour while Mira is using it.
        Box(
            Modifier
                .agentGlow(browsing, glow, corner = 34.dp)
                .height(68.dp)
                .clip(RoundedCornerShape(34.dp))
                .background(Rain.s1)
                .then(if (browsing) Modifier else Modifier.border(1.dp, Rain.line, RoundedCornerShape(34.dp)))
                .press(haptic = true) { onBrowser() }
                .semantics(mergeDescendants = true) {
                    contentDescription = if (browsing) "Browser, in use now" else "Browser"
                    role = Role.Button
                }
                .width(68.dp),
            contentAlignment = Alignment.Center,
        ) {
            Icon(RainIcons.Globe, null, tint = Rain.ink, modifier = Modifier.size(26.dp))
        }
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
    onMemory: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val reduced = saneai.rain.ui.LocalReducedMotion.current
    val mainChat by app.prefs.mainChat.collectAsState()
    var spaces by remember { mutableStateOf<List<Conversation>>(emptyList()) }
    var deleting by remember { mutableStateOf<Conversation?>(null) }
    var styling by remember { mutableStateOf<Conversation?>(null) }
    var main by remember { mutableStateOf<Conversation?>(null) }

    suspend fun reload() {
        io { app.core.listConversations() }.onSuccess { list ->
            spaces = list.filter { it.id != mainChat }
            main = list.firstOrNull { it.id == mainChat }
        }
    }
    LaunchedEffect(open, mainChat) { if (open) reload() }

    // The drawer follows a finger dragging it to the left and closes past a
    // third of its width or on a quick flick; otherwise it springs back.
    val panelPx = with(LocalDensity.current) { 318.dp.toPx() }
    val dragX = remember { Animatable(0f) }
    LaunchedEffect(open) { if (open) dragX.snapTo(0f) }
    val drag = rememberDraggableState { delta ->
        scope.launch { dragX.snapTo((dragX.value + delta).coerceIn(-panelPx, 0f)) }
    }
    val swipeToClose = Modifier.draggable(
        drag,
        Orientation.Horizontal,
        enabled = open,
        onDragStopped = { velocity ->
            if (dragX.value < -panelPx * 0.33f || velocity < -900f) {
                dragX.animateTo(-panelPx, tween(if (reduced) 0 else 180, easing = RainEase))
                onClose()
            } else {
                dragX.animateTo(0f, spring(dampingRatio = 0.85f, stiffness = 500f))
            }
        },
    )
    AnimatedVisibility(open, enter = fadeIn(tween(if (reduced) 0 else 280)), exit = fadeOut(tween(if (reduced) 0 else 220))) {
        Box(
            Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = 1f + dragX.value / panelPx }
                .background(Rain.scrim)
                .then(swipeToClose)
                .semantics { contentDescription = "Close the side menu" }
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
                .offset { IntOffset(dragX.value.roundToInt(), 0) }
                .then(swipeToClose)
                .semantics { contentDescription = "Side menu" }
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
                RainMark(32.dp, mood = Mood.Ready)
                HGap(12.dp)
                Wordmark(size = 30)
            }
            Box(
                Modifier.combinedClickable(
                    onClick = { onPick(null) },
                    onLongClick = {
                        main?.let {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            styling = it.copy(title = "Everything")
                        }
                    },
                ),
            ) {
                SpaceRow("Everything", "Your main space", chat.space == null, null, saneai.rain.ui.spaceShade(main?.color)?.dot)
            }
            GroupLabel("Spaces")
            LazyColumn(Modifier.weight(1f)) {
                items(spaces, key = { it.id }) { space ->
                    Box(
                        Modifier.combinedClickable(
                            onClick = { onPick(space.id) },
                            onLongClick = {
                                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                styling = space
                            },
                        ),
                    ) {
                        SpaceRow(space.title, whenText(space.updatedAt), chat.space == space.id, null, saneai.rain.ui.spaceShade(space.color)?.dot)
                    }
                }
            }
            Row(Modifier.padding(top = 12.dp, bottom = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill("Memory", onClick = onMemory, kind = PillKind.Outline, icon = RainIcons.Memory, height = 46.dp, padH = 14.dp, modifier = Modifier.weight(1f))
                // Skills open from the + menu by the chat box (Nani, Dec 19).
                Pill("New space", onClick = { onPick("") }, kind = PillKind.Outline, icon = RainIcons.Plus, height = 46.dp, padH = 14.dp, modifier = Modifier.weight(1f))
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircleButton(RainIcons.Person, "Settings", onSettings)
                HGap(12.dp)
                Text("Hold a space to rename, colour or delete it", color = Rain.faint, fontSize = 13.sp)
            }
        }
    }

    styling?.let { space ->
        var picked by remember(space.id) { mutableStateOf(space.color) }
        var name by remember(space.id) { mutableStateOf(space.title) }
        val renamable = space.id != mainChat
        val close = {
            val fresh = name.trim()
            styling = null
            if (renamable && fresh.isNotEmpty() && fresh != space.title) {
                scope.launch { io { app.core.renameConversation(space.id, fresh) }.onSuccess { reload() } }
            }
            Unit
        }
        AlertDialog(
            onDismissRequest = close,
            containerColor = Rain.s1,
            title = {
                if (renamable) {
                    OutlinedTextField(
                        value = name,
                        onValueChange = { name = it.take(80) },
                        label = { Text("Name") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { close() }),
                        textStyle = LocalTextStyle.current.copy(color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 20.sp),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = Rain.ink2,
                            unfocusedBorderColor = Rain.line,
                            focusedLabelColor = Rain.ink2,
                            unfocusedLabelColor = Rain.faint,
                            cursorColor = Rain.ink,
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    Text(space.title, color = Rain.ink, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Your messages in this space take its colour.", color = Rain.ink2)
                    saneai.rain.ui.SpaceSwatches(picked) { c ->
                        picked = c
                        if (chat.conversationId == space.id) {
                            chat.paint(c)
                            scope.launch { reload() }
                        } else {
                            scope.launch { io { app.core.setConversationColor(space.id, c) }.onSuccess { reload() } }
                        }
                    }
                }
            },
            confirmButton = { TextButton(onClick = close) { Text("Done", color = Rain.ink, fontWeight = FontWeight.Bold) } },
            dismissButton = {
                if (renamable) {
                    TextButton(onClick = { styling = null; deleting = space }) { Text("Delete space", color = Rain.danger) }
                }
            },
        )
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
private fun SpaceRow(title: String, sub: String, here: Boolean, onClick: (() -> Unit)?, tint: Color? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(22.dp))
            .background(if (here) Rain.s2 else Color.Transparent)
            .then(if (onClick != null) Modifier.press(onClick = onClick) else Modifier)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(tint ?: Rain.s3), contentAlignment = Alignment.Center) {
            Icon(RainIcons.Space, null, tint = if (tint != null) Color(0xFF161814) else Rain.ink, modifier = Modifier.size(20.dp))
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
                // Clipped, so nothing scrolled up passes over the title.
                Box(Modifier.weight(1f).clipToBounds()) { content() }
            }
        }
    }
}
