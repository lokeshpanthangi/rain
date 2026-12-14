package saneai.rain.ui

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import saneai.rain.AppTools
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.RainApp
import uniffi.rain_core.Message
import uniffi.rain_core.ReplyListener
import uniffi.rain_core.Role

/** One line on screen: a saved message, or the reply still arriving. */
private data class Line(val key: String, val role: Role, val text: String, val live: Boolean = false)

/**
 * The chat on screen: which conversation, its messages, the reply that is
 * arriving, and the draft. One lives for the whole app, so the top bar, the
 * message bar and the list all read the same state.
 */
@Stable
class ChatController(private val app: RainApp, private val scope: CoroutineScope) {
    /** Null means "Everything", the main chat. */
    var space by mutableStateOf<String?>(null)
        private set
    var conversationId by mutableStateOf<String?>(null)
        private set
    var title by mutableStateOf("")
        private set
    var saved by mutableStateOf<List<Message>>(emptyList())
        private set
    var pending by mutableStateOf<String?>(null)
        private set
    var streaming by mutableStateOf<String?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    var loaded by mutableStateOf(false)
        private set
    var draft by mutableStateOf("")
    var error by mutableStateOf<String?>(null)

    private val tools = AppTools(app)
    private var loading: Job? = null

    /** Open "Everything" (null) or a space by its conversation id. */
    fun open(spaceId: String?) {
        if (busy) app.core.cancel()
        space = spaceId
        conversationId = spaceId ?: app.prefs.mainChat.value
        title = ""
        saved = emptyList()
        loaded = false
        error = null
        loading?.cancel()
        loading = scope.launch { reload() }
    }

    /** A new space: nothing is made until the first message. */
    fun startNew() {
        if (busy) app.core.cancel()
        loading?.cancel()
        space = ""
        conversationId = null
        title = ""
        saved = emptyList()
        loaded = true
        error = null
    }

    /** What the top bar calls this chat. */
    val label: String
        get() = when {
            space == null -> "Everything"
            title.isBlank() || conversationId == null -> "New space"
            else -> title
        }

    suspend fun reload() {
        val id = conversationId
        if (id == null) {
            loaded = true
            return
        }
        io {
            val chat = app.core.listConversations().firstOrNull { it.id == id }
            chat?.title to (if (chat != null) app.core.messages(id) else emptyList())
        }.onSuccess { (t, m) ->
            if (t == null && space == null) {
                // The main chat was deleted: start a fresh one on the next message.
                app.prefs.setMainChat(null)
                conversationId = null
            }
            title = t.orEmpty()
            saved = m
            loaded = true
        }.onFailure { error = it.friendly(); loaded = true }
    }

    fun send(text: String = draft) {
        val words = text.trim()
        if (words.isEmpty() || busy) return
        if (text == draft) draft = ""
        error = null
        busy = true
        pending = words
        streaming = ""
        app.voice.stopSpeaking()
        AppTools.clearActivity()
        scope.launch {
            val id = conversationId ?: io { app.core.createConversation().id }.getOrElse {
                error = it.friendly()
                pending = null
                streaming = null
                busy = false
                return@launch
            }.also { newId ->
                conversationId = newId
                if (space == null) app.prefs.setMainChat(newId) else space = newId
            }
            val listener = object : ReplyListener {
                private val sofar = StringBuilder()
                override fun onText(text: String): Boolean {
                    sofar.append(text)
                    val now = sofar.toString()
                    scope.launch(Dispatchers.Main) { streaming = now }
                    return true
                }
            }
            val result = io {
                app.core.sendMessage(id, words, Models.choice(app), listener, OnDeviceModel, tools)
            }
            withContext(Dispatchers.Main) {
                result.onFailure { error = it.friendly() }
                reload()
                pending = null
                streaming = null
                busy = false
                AppTools.clearActivity()
                if (result.isSuccess && app.prefs.readAloud.value) {
                    saved.lastOrNull { it.role == Role.ASSISTANT }?.let { app.voice.speak(it.id, it.text) }
                }
            }
        }
    }

    fun stop() = app.core.cancel()

    fun delete(onDone: () -> Unit) {
        val id = conversationId ?: return
        scope.launch {
            io { app.core.deleteConversation(id) }
                .onSuccess {
                    if (space == null) app.prefs.setMainChat(null)
                    open(null)
                    onDone()
                }
                .onFailure { error = it.friendly() }
        }
    }
}

private val suggestions = listOf(
    "Plan my day",
    "Draft a polite reply",
    "Remember that I'm vegetarian",
    "What's in the news today?",
)

/**
 * The messages, under the floating top bar and over the floating message
 * bar. [top] and [bottom] are the room those bars take.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ChatPane(chat: ChatController, app: RainApp, name: String, top: androidx.compose.ui.unit.Dp, bottom: androidx.compose.ui.unit.Dp) {
    val listState = rememberLazyListState()
    val doing by AppTools.doing.collectAsState()
    val asking by AppTools.asking.collectAsState()

    val lines = buildList {
        chat.saved.forEach { add(Line(it.id, it.role, it.text)) }
        chat.pending?.let { add(Line("pending", Role.USER, it, live = true)) }
        // One live row for the answer: it reads "is thinking" until the first
        // words arrive, then the same row becomes the reply. Never two rows.
        if (chat.busy || !chat.streaming.isNullOrEmpty()) {
            add(Line("streaming", Role.ASSISTANT, chat.streaming.orEmpty(), live = true))
        }
    }

    LaunchedEffect(lines.size, chat.streaming?.length) {
        if (lines.isNotEmpty()) listState.animateScrollToItem(lines.size - 1)
    }

    Box(Modifier.fillMaxSize()) {
        if (chat.loaded && lines.isEmpty() && !chat.busy) {
            EmptyChat(name, top, bottom) { chat.draft = it }
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = top + 8.dp, bottom = bottom + 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            items(lines.size, key = { lines[it].key }) { i ->
                val line = lines[i]
                val first = line.role == Role.ASSISTANT && (i == 0 || lines[i - 1].role != Role.ASSISTANT)
                // No fades in or out: a row that leaves is gone at once, so the
                // finished reply never sits on top of the live one.
                EnterOnce(line.live, Modifier.animateItem(fadeInSpec = null, fadeOutSpec = null)) {
                    if (line.key == "streaming" && line.text.isEmpty()) {
                        Thinking(if (asking != null) "Waiting for your yes" else doing ?: "$name is thinking")
                    } else {
                        Bubble(line, app, name, showName = first, streaming = line.key == "streaming")
                    }
                }
            }
            chat.error?.let { e -> item(key = "error") { ErrorLine(e) } }
        }
    }
}

/** The mock-up's message entry: rise 14 and settle, once, as it first shows. */
@Composable
private fun EnterOnce(animate: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val reduced = LocalReducedMotion.current
    val progress = remember { Animatable(if (animate && !reduced) 0f else 1f) }
    LaunchedEffect(Unit) { progress.animateTo(1f, tween(420, easing = RainEase)) }
    val rise = with(LocalDensity.current) { 14.dp.toPx() }
    Box(
        modifier.graphicsLayer {
            val p = progress.value
            alpha = p
            translationY = (1f - p) * rise
            scaleX = 0.98f + 0.02f * p
            scaleY = 0.98f + 0.02f * p
        },
    ) { content() }
}

@Composable
private fun EmptyChat(name: String, top: androidx.compose.ui.unit.Dp, bottom: androidx.compose.ui.unit.Dp, pick: (String) -> Unit) {
    Column(
        Modifier
            .fillMaxSize()
            .padding(top = top, bottom = bottom)
            .padding(horizontal = 28.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.Start,
    ) {
        CurlMark(56.dp, motion = MarkMotion.Idle)
        Gap(20.dp)
        Text("What should $name do?", style = androidx.compose.material3.MaterialTheme.typography.headlineMedium, color = Rain.ink)
        Gap(8.dp)
        Note("$name plans it, does the small steps, and stops for your yes before anything is sent, paid or deleted.")
        Gap(20.dp)
        Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            suggestions.forEach { s ->
                Box(
                    Modifier
                        .press { pick(s) }
                        .height(42.dp)
                        .clip(RoundedCornerShape(21.dp))
                        .background(Rain.s1)
                        .border(1.dp, Rain.line, RoundedCornerShape(21.dp))
                        .padding(horizontal = 16.dp),
                    contentAlignment = Alignment.Center,
                ) { Text(s, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 15.sp) }
            }
        }
    }
}

/** The Curl turning, and what is happening, with a soft shine across the words. */
@Composable
private fun Thinking(label: String) {
    // Same place and size as the name row above a reply, so the label turns
    // into the name without anything jumping.
    Row(
        Modifier.padding(start = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        CurlMark(22.dp, motion = MarkMotion.Thinking, label = "Thinking")
        Muse(label)
    }
}

@Composable
private fun Muse(text: String) {
    val reduced = LocalReducedMotion.current
    val c = Rain.c
    val shine = if (reduced) null else rememberInfiniteTransition(label = "muse").animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(2200, easing = LinearEasing), RepeatMode.Restart),
        label = "shine",
    )
    val width = 600f
    val x = (shine?.value ?: 0.5f) * width * 1.6f - width * 0.3f
    val brush = Brush.linearGradient(
        colors = listOf(c.muted, c.ink, c.muted),
        start = Offset(x - 120f, 0f),
        end = Offset(x + 120f, 0f),
        tileMode = TileMode.Clamp,
    )
    Text(
        buildAnnotatedString { withStyle(SpanStyle(brush = brush)) { append(text) } },
        fontWeight = FontWeight.Bold,
        fontSize = 15.sp,
        maxLines = 1,
    )
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Bubble(line: Line, app: RainApp, name: String, showName: Boolean, streaming: Boolean) {
    val mine = line.role == Role.USER
    val context = LocalContext.current
    val haptic = LocalHapticFeedback.current
    val speaking by app.voice.speaking.collectAsState()
    var menu by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), horizontalAlignment = if (mine) Alignment.End else Alignment.Start) {
        if (!mine && showName) {
            Row(
                Modifier.padding(start = 6.dp, bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                CurlMark(22.dp, motion = if (streaming) MarkMotion.Thinking else MarkMotion.Still)
                Text(name, color = Rain.muted, fontWeight = FontWeight.Bold, fontSize = 15.sp, maxLines = 1)
            }
        }
        Box {
            Box(
                Modifier
                    .widthIn(max = if (mine) 290.dp else 340.dp)
                    .clip(if (mine) RoundedCornerShape(24.dp, 24.dp, 8.dp, 24.dp) else RoundedCornerShape(26.dp))
                    .background(if (mine) Rain.s3 else Rain.s1)
                    .combinedClickable(
                        onClick = {},
                        onLongClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            menu = true
                        },
                    )
                    .padding(horizontal = 18.dp, vertical = if (mine) 12.dp else 16.dp),
            ) {
                Text(
                    buildAnnotatedString {
                        append(line.text)
                        if (streaming) withStyle(SpanStyle(color = Rain.ink)) { append(" ▍") }
                    },
                    color = Rain.ink,
                    fontSize = 17.sp,
                    lineHeight = 25.sp,
                )
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = Rain.s1) {
                DropdownMenuItem(
                    text = { Text("Copy", color = Rain.ink) },
                    leadingIcon = { Icon(RainIcons.Copy, null, tint = Rain.ink) },
                    onClick = {
                        menu = false
                        copy(context, line.text)
                    },
                )
                if (!mine && !streaming) {
                    val reading = speaking == line.key
                    DropdownMenuItem(
                        text = { Text(if (reading) "Stop reading" else "Read aloud", color = Rain.ink) },
                        leadingIcon = { Icon(if (reading) RainIcons.Stop else RainIcons.Speaker, null, tint = Rain.ink) },
                        onClick = {
                            menu = false
                            if (reading) app.voice.stopSpeaking() else app.voice.speak(line.key, line.text)
                        },
                    )
                }
            }
        }
    }
}

private fun copy(context: Context, text: String) {
    val clipboard = context.getSystemService(ClipboardManager::class.java)
    clipboard?.setPrimaryClip(ClipData.newPlainText("Message", text))
}

/**
 * The floating message bar: what you type, the mic, and one ink button that
 * sends, or with nothing typed, listens and sends what you say.
 */
@Composable
fun MessageBar(chat: ChatController, app: RainApp, name: String) {
    val context = LocalContext.current
    val haptic = LocalHapticFeedback.current
    val listening by app.voice.listening.collectAsState()
    val level by app.voice.level.collectAsState()
    var explainMic by remember { mutableStateOf(false) }
    var sendWhenDone by remember { mutableStateOf(false) }
    var beforeVoice by remember { mutableStateOf("") }

    fun startListening(send: Boolean) {
        sendWhenDone = send
        beforeVoice = chat.draft.trimEnd()
        chat.error = null
        app.voice.listen(
            onWords = { words -> chat.draft = listOf(beforeVoice, words).filter { it.isNotBlank() }.joinToString(" ") },
            onDone = { words ->
                if (words != null) {
                    chat.draft = listOf(beforeVoice, words).filter { it.isNotBlank() }.joinToString(" ")
                    if (sendWhenDone) chat.send()
                }
            },
            onError = { chat.error = it },
        )
    }

    var wantSend by remember { mutableStateOf(false) }
    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) startListening(wantSend) else chat.error = "$name can't hear you without the microphone. You can allow it in the phone's settings."
    }
    fun micAllowed() = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    fun listen(send: Boolean) {
        if (!app.voice.canListen()) {
            chat.error = "This phone has no speech recogniser turned on."
            return
        }
        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        wantSend = send
        if (micAllowed()) startListening(send) else explainMic = true
    }

    val hasInput = chat.draft.isNotBlank()
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 62.dp)
            .clip(RoundedCornerShape(31.dp))
            .background(Rain.s1)
            .border(1.dp, Rain.line, RoundedCornerShape(31.dp))
            .padding(start = 20.dp, end = 7.dp, top = 7.dp, bottom = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.weight(1f).padding(vertical = 8.dp)) {
            if (listening && chat.draft.isEmpty()) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Levels(level)
                    Text("Listening", color = Rain.muted, fontSize = 18.sp)
                }
            } else {
                if (chat.draft.isEmpty()) Text("Message", color = Rain.faint, fontSize = 18.sp)
                BasicTextField(
                    value = chat.draft,
                    onValueChange = { chat.draft = it },
                    textStyle = TextStyle(color = Rain.ink, fontSize = 18.sp, fontFamily = Atkinson, lineHeight = 24.sp),
                    cursorBrush = SolidColor(Rain.ink),
                    maxLines = 6,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
        if (!chat.busy) {
            CircleButton(
                icon = if (listening) RainIcons.Stop else RainIcons.Mic,
                label = if (listening) "Stop listening" else "Speak",
                onClick = { if (listening) app.voice.stopListening() else listen(send = false) },
                size = 46.dp,
                fill = if (listening) Rain.s3 else Rain.s1,
                edge = null,
                iconSize = 22.dp,
            )
            HGap(4.dp)
        }
        val (icon, label) = when {
            chat.busy -> RainIcons.Stop to "Stop"
            hasInput -> RainIcons.Up to "Send"
            else -> RainIcons.Wave to "Talk"
        }
        CircleButton(
            icon = icon,
            label = label,
            onClick = {
                when {
                    chat.busy -> chat.stop()
                    hasInput -> {
                        if (listening) app.voice.stopListening()
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        chat.send()
                    }
                    listening -> app.voice.stopListening()
                    else -> listen(send = true)
                }
            },
            size = 48.dp,
            fill = Rain.ink,
            edge = null,
            tint = Rain.bg,
            iconSize = 22.dp,
        )
    }

    if (explainMic) {
        AlertDialog(
            onDismissRequest = { explainMic = false },
            containerColor = Rain.s1,
            title = { Text("Let $name hear you?", color = Rain.ink, fontWeight = Heavy) },
            text = {
                Text(
                    "The mic is only on while you speak. The phone turns your words into text, on the phone itself " +
                        "where it can, and they go into the message box for you to send.",
                    color = Rain.ink2,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    explainMic = false
                    askMic.launch(Manifest.permission.RECORD_AUDIO)
                }) { Text("Allow the mic", color = Rain.ink, fontWeight = FontWeight.Bold) }
            },
            dismissButton = { TextButton(onClick = { explainMic = false }) { Text("Not now", color = Rain.muted) } },
        )
    }
}

/** Five bars that follow how loud the person is speaking. */
@Composable
private fun Levels(level: Float) {
    val reduced = LocalReducedMotion.current
    val wobble = if (reduced) null else rememberInfiniteTransition(label = "levels").animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse),
        label = "wobble",
    )
    Row(Modifier.height(22.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        listOf(0.5f, 0.85f, 1f, 0.7f, 0.45f).forEachIndexed { i, shape ->
            val w = wobble?.value ?: 0.5f
            val phase = if (i % 2 == 0) w else 1f - w
            val h = (0.25f + 0.75f * (level * shape * (0.7f + 0.3f * phase))).coerceIn(0.2f, 1f)
            Box(
                Modifier
                    .width(4.dp)
                    .fillMaxHeight(h)
                    .background(Rain.ink, CircleShape),
            )
        }
    }
}
