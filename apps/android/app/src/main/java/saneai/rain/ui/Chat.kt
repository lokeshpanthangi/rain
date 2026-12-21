package saneai.rain.ui

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.size
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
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
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import saneai.rain.Opens
import saneai.rain.AppTools
import saneai.rain.Models
import saneai.rain.OnDeviceModel
import saneai.rain.syncClock
import saneai.rain.RainApp
import saneai.rain.Work
import saneai.rain.Jobs
import uniffi.rain_core.ReplyListener
import uniffi.rain_core.Attachment
import saneai.rain.Attachments
import uniffi.rain_core.Role
import uniffi.rain_core.Remembered
import uniffi.rain_core.Job as HelperJob
import uniffi.rain_core.JobStatus
import java.util.concurrent.atomic.AtomicBoolean

/**
 * One message on screen. [key] never changes while the message is shown:
 * a message you just sent keeps the key it was given, even after the core
 * saves it and gives it an id, so the list never swaps one row for another.
 */
@Immutable
data class Line(
    val key: String,
    val role: Role,
    val text: String,
    /** The saved message's id, once it has one. Used for reading aloud. */
    val id: String? = null,
    /** The reply that is still arriving. */
    val live: Boolean = false,
    /** Files and photos the person sent with it. */
    val attachments: List<Attachment> = emptyList(),
    /** A reply as its bubbles, in order. Empty: split [text] as it arrives. */
    val parts: List<String> = emptyList(),
    /** Notes this reply saved to memory, for the line under it. */
    val remembered: List<Remembered> = emptyList(),
) {
    /** The bubbles to show: a live reply splits where the model marks a new message. */
    val bubbles: List<String>
        get() = parts.ifEmpty { splitLive(text) }
}

/** Splits text still arriving on the model's "[[next]]" marks, at most three bubbles, hiding a half-typed mark at the end. */
fun splitLive(text: String): List<String> {
    val all = text.replace(PARTIAL_MARK, "").split(NEXT_MARK).map { it.trim() }.filter { it.isNotEmpty() }
    if (all.isEmpty()) return listOf(text.trim())
    return if (all.size > 3) all.take(2) + all.drop(2).joinToString("\n\n") else all
}

private val NEXT_MARK = Regex("""\s*\[\[?\s*next\s*\]\]?\s*""", RegexOption.IGNORE_CASE)
private val PARTIAL_MARK = Regex("""\[\[?[a-z]{0,4}$""", RegexOption.IGNORE_CASE)

/**
 * The chat on screen: which conversation, its lines, and the draft. One
 * lives for the whole app, so the top bar, the message bar and the list all
 * read the same state.
 */
@Stable
class ChatController(private val app: RainApp, private val scope: CoroutineScope) {
    /** Null means "Everything", the main chat; "" is a new space not yet made. */
    var space by mutableStateOf<String?>(null)
        private set
    var conversationId by mutableStateOf<String?>(null)
        private set
    var title by mutableStateOf("")
        private set
    /** The space's colour name, for its messages; null is the plain look. */
    var color by mutableStateOf<String?>(null)
        private set

    /** Goes up each time the person opens another chat, so the screen can cross-fade. */
    var opened by mutableIntStateOf(0)
        private set

    val lines = mutableStateListOf<Line>()

    /**
     * A reply being written in one chat. It keeps going when the person
     * opens another chat or space, and shows again when they come back.
     */
    private class Run(val words: String, val mineKey: String, val replyKey: String) {
        var text by mutableStateOf("")
    }

    /**
     * Replies being written now, by chat. Several chats can run at once, and
     * one chat can have more: a message sent while a reply is written goes
     * to that reply, or waits its turn.
     */
    private val runs = mutableStateMapOf<String, List<Run>>()

    /** Chats where a message went to a reply already being written. */
    private val mixed = mutableSetOf<String>()

    private fun addRun(id: String, run: Run) {
        runs[id] = runs[id].orEmpty() + run
    }

    private fun dropRun(id: String, run: Run) {
        val left = runs[id].orEmpty() - run
        if (left.isEmpty()) runs.remove(id) else runs[id] = left
    }

    /** Background jobs in this chat that haven't finished, for their cards. */
    val jobs = mutableStateListOf<HelperJob>()

    /** A first message is making its new space right now. */
    private var making by mutableStateOf(false)

    /** This chat has a reply being written. Other chats may too. */
    val busy: Boolean
        get() = conversationId?.let { runs[it].orEmpty().isNotEmpty() } ?: making

    /** How many chats have a reply being written now. */
    val running: Int
        get() = runs.size
    var loaded by mutableStateOf(false)
        private set
    var draft by mutableStateOf("")
        private set
    var error by mutableStateOf<String?>(null)
    /** Files and photos waiting to go with the next message. */
    val pending = mutableStateListOf<Attachment>()
    /** Files being copied and read right now. */
    var adding by mutableIntStateOf(0)
        private set

    /** Copy and read files the person picked, then hold them for the next message. */
    fun attach(context: android.content.Context, uris: List<android.net.Uri>) {
        if (uris.isEmpty()) return
        val room = 8 - pending.size
        if (room <= 0) {
            error = "Up to 8 files go with one message."
            return
        }
        adding += 1
        scope.launch {
            val got = io { uris.take(room).mapNotNull { Attachments.take(context, it) } }.getOrDefault(emptyList())
            adding -= 1
            if (got.size < minOf(uris.size, room)) error = "Some of those files couldn't be opened."
            if (uris.size > room) error = "Up to 8 files go with one message, so the rest were left out."
            pending += got
        }
    }

    /** A photo the camera just took. */
    fun attachPhoto(context: android.content.Context, file: java.io.File) {
        adding += 1
        scope.launch {
            val got = io { Attachments.fromCamera(context, file) }.getOrNull()
            adding -= 1
            if (got == null) error = "The photo couldn't be read." else pending += got
        }
    }

    fun unattach(item: Attachment) {
        pending.remove(item)
        Attachments.discard(listOf(item))
    }

    /** Short replies the person can tap after the last answer. */
    val suggestions = mutableStateListOf<String>()
    /** The answer the chips were written for: they show under it and nowhere else. */
    var suggestedFor by mutableStateOf<String?>(null)
        private set
    private var suggesting: Job? = null

    private val tools = AppTools(app)
    private var loading: Job? = null
    private var typing: Job? = null
    private var sent = 0

    /** Open "Everything" (null) or a space by its conversation id. */
    fun open(spaceId: String?) {
        reset()
        space = spaceId
        conversationId = spaceId ?: app.prefs.mainChat.value
        loading = scope.launch { load() }
    }

    /** A new space: nothing is made until the first message. */
    fun startNew() {
        reset()
        space = ""
        conversationId = null
        loaded = true
    }

    private fun reset() {
        suggesting?.cancel()
        suggestions.clear()
        // A reply under way in this chat keeps going: only the screen moves on.
        making = false
        loading?.cancel()
        title = ""
        color = null
        lines.clear()
        loaded = false
        error = null
        opened++
    }

    /** Colour this space. A new space takes it when its first message makes it. */
    fun paint(name: String?) {
        color = name
        val id = conversationId ?: return
        scope.launch { io { app.core.setConversationColor(id, name) }.onFailure { error = it.friendly() } }
    }

    /** What the top bar calls this chat. */
    val label: String
        get() = when {
            space == null -> "Everything"
            title.isBlank() || conversationId == null -> "New space"
            else -> title
        }

    private suspend fun load() {
        val id = conversationId ?: run { loaded = true; return }
        io {
            // A routine's own chat isn't in the list, so read it by its id.
            val chat = app.core.conversation(id)
            Triple(chat?.title, chat?.color, if (chat != null) app.core.messages(id) else emptyList())
        }.onSuccess { (t, c, m) ->
            color = c
            if (t == null && space == null) {
                // The main chat was deleted: start a fresh one on the next message.
                app.prefs.setMainChat(null)
                conversationId = null
            }
            title = t.orEmpty()
            lines.clear()
            m.forEach { lines += it.toLine(it.id) }
            // Back to a chat whose reply is still being written: show it arriving.
            val going = runs[id].orEmpty()
            going.forEach { run ->
                if (m.none { it.role == Role.USER && it.text.trim() == run.words }) {
                    lines += Line(run.mineKey, Role.USER, run.words)
                }
                if (run.text.isNotEmpty() || run === going.first()) {
                    lines += Line(run.replyKey, Role.ASSISTANT, run.text, live = true)
                }
            }
            loadJobs(id)
        }.onFailure { error = it.friendly() }
        loaded = true
    }

    private fun uniffi.rain_core.Message.toLine(key: String) = Line(
        key, role, text, id = id, attachments = attachments,
        parts = if (role == Role.ASSISTANT) parts else emptyList(),
        remembered = remembered,
    )

    /** Read this chat's background jobs again. */
    fun loadJobs(id: String? = conversationId) {
        id ?: return
        scope.launch {
            val got = io { app.core.jobs(id) }.getOrNull() ?: return@launch
            if (conversationId == id) {
                jobs.clear()
                // Oldest first; a finished one's report is in the chat instead.
                jobs.addAll(got.filter { it.status != JobStatus.DONE }.reversed())
            }
        }
    }

    /** New messages that nobody waited on, like a job's report: show the chat as saved. */
    fun refresh(id: String? = conversationId) {
        id ?: return
        if (runs[id].orEmpty().isNotEmpty()) return
        scope.launch {
            val saved = io { app.core.messages(id) }.getOrNull() ?: return@launch
            if (conversationId != id || runs[id].orEmpty().isNotEmpty()) return@launch
            val keys = lines.mapNotNull { l -> l.id?.let { it to l.key } }.toMap()
            lines.clear()
            saved.forEach { lines += it.toLine(keys[it.id] ?: it.id) }
            loadJobs(id)
        }
    }

    fun stopJob(job: HelperJob) {
        scope.launch {
            io { app.core.stopJob(job.id) }.onFailure { error = it.friendly() }
            loadJobs()
        }
    }

    fun restartJob(job: HelperJob) {
        scope.launch {
            io { app.core.restartJob(job.id) }
                .onSuccess { saneai.rain.JobWorker.start(app, job.id) }
                .onFailure { error = it.friendly() }
            loadJobs()
        }
    }

    /** Take back a note a reply saved. */
    fun forgetRemembered(line: Line, note: Remembered) {
        scope.launch {
            io { app.core.deleteMemory(note.id) }.onSuccess {
                update(line.key) { it.copy(remembered = it.remembered - note) }
            }.onFailure { error = it.friendly() }
        }
    }

    /** The person typed: their words win over any words still being typed in. */
    fun edit(text: String) {
        typing?.cancel()
        draft = text
    }

    /**
     * Move the draft to [target] a few letters a frame, the way dictated
     * words or a picked suggestion should arrive, then run [then]. Where the
     * recogniser changed its mind about earlier words, those are taken back
     * first. With reduced motion the words land at once.
     */
    /** What the box is typing toward, so Send never sends half a word. */
    private var typingTarget: String? = null

    /** Send what's in the box, including words still being typed in. */
    fun sendNow() {
        val full = typingTarget ?: draft
        typing?.cancel()
        typingTarget = null
        draft = full
        send()
    }

    fun typeTo(target: String, reduced: Boolean, then: (() -> Unit)? = null) {
        typing?.cancel()
        typingTarget = target
        if (reduced) {
            draft = target
            then?.invoke()
            return
        }
        typing = scope.launch {
            while (draft != target) {
                val keep = draft.commonPrefixWith(target).length
                draft = if (keep < draft.length) {
                    draft.substring(0, keep)
                } else {
                    // Faster when far behind, so speech never waits on the animation.
                    val step = maxOf(1, (target.length - keep) / 6)
                    target.substring(0, minOf(target.length, keep + step))
                }
                delay(18)
            }
            typingTarget = null
            then?.invoke()
        }
    }

    fun send(text: String = draft) {
        val words = text.trim()
        if ((words.isEmpty() && pending.isEmpty()) || adding > 0) return
        // While a new space is being made, the next message waits for it.
        if (conversationId == null && making) return
        val files = pending.toList()
        pending.clear()
        typing?.cancel()
        if (text == draft) draft = ""
        error = null
        suggesting?.cancel()
        suggestions.clear()
        sent++
        val mine = Line("sent-u-$sent", Role.USER, words, attachments = files)
        val reply = Line("sent-a-$sent", Role.ASSISTANT, "", live = true)
        val run = Run(words, mine.key, reply.key)
        // A reply is being written here: this message goes to it, just above
        // its words, and gets bubbles of its own only if it waits its turn.
        val following = conversationId?.let { runs[it].orEmpty().isNotEmpty() } == true
        if (following) {
            val at = lines.indexOfFirst { it.live }
            if (at >= 0) lines.add(at, mine) else lines += mine
        } else {
            lines += mine
            lines += reply
            app.voice.stopSpeaking()
            if (runs.isEmpty()) AppTools.clearActivity()
        }
        // Where this message was sent from, in case the person moves on
        // before its new space is made.
        val view = opened
        val main = space == null
        val paint = color
        val known = conversationId
        if (known != null) addRun(known, run) else making = true
        // Keeps RAIN running, with a live pill, while this reply is written.
        Work.replyStarted(app)
        scope.launch {
            try { write(known, words, files, run, mine, reply, view, main, paint, following) } finally { Work.replyEnded(app) }
        }
    }

    private suspend fun write(
        known: String?,
        words: String,
        files: List<Attachment>,
        run: Run,
        mine: Line,
        reply: Line,
        view: Int,
        main: Boolean,
        paint: String?,
        following: Boolean,
    ) {
        val id = known ?: io { app.core.createConversation().id }.getOrElse {
            if (opened == view) {
                error = it.friendly()
                lines.remove(reply)
                lines.remove(mine)
                pending += files
                making = false
            }
            return
        }.also { newId ->
            addRun(newId, run)
            paint?.let { c -> io { app.core.setConversationColor(newId, c) } }
            if (main) app.prefs.setMainChat(newId)
            if (opened == view) {
                conversationId = newId
                if (!main) space = newId
                making = false
            }
        }
        val result = io {
            app.syncClock()
            app.core.sendMessage(id, words, Models.choice(app), Streamer(run), OnDeviceModel, tools, files)
        }
        val shown = conversationId == id
        settle(id, run, result.getOrNull(), result.exceptionOrNull(), shown)
        dropRun(id, run)
        if (runs.isEmpty()) AppTools.clearActivity()
        // The last reply here is done: show the chat in saved order, so a
        // message sent mid-reply sits above the answer that took it in.
        if (following) mixed += id
        if (runs[id].isNullOrEmpty() && mixed.remove(id)) refresh(id)
        loadJobs(id)
        val answer = lines.lastOrNull { it.key == reply.key }
        if (shown && conversationId == id && result.isSuccess && app.prefs.readAloud.value && answer?.id != null) {
            app.voice.speak(answer.id, answer.text)
        }
        if (result.isSuccess && app.prefs.suggest.value) suggest(id)
        // Written with RAIN closed: the answer comes as a note.
        if (!Jobs.visible && result.isSuccess) {
            io { app.core.messages(id).lastOrNull() }.getOrNull()?.let { last ->
                Work.replied(app, id, last.parts.firstOrNull() ?: last.text)
            }
        }
    }

    private fun suggest(id: String) {
        suggesting = scope.launch {
            val got = io { app.core.replySuggestions(id, Models.choice(app), OnDeviceModel) }.getOrNull().orEmpty()
            // They stay while the person types, and go once a newer message is here.
            if (!busy && conversationId == id && runs[id].isNullOrEmpty()) {
                suggestions.clear()
                suggestions += got
                suggestedFor = lines.lastOrNull()?.takeIf { it.role == Role.ASSISTANT }?.key
            }
        }
    }

    /**
     * Passes the words to the screen as they come. Replies can arrive a few
     * letters at a time; only the newest text is handed over, once a frame,
     * instead of one screen update per piece.
     */
    private inner class Streamer(private val run: Run) : ReplyListener {
        private val sofar = StringBuilder()
        @Volatile private var latest = ""
        private val queued = AtomicBoolean(false)

        override fun onText(text: String): Boolean {
            sofar.append(text)
            // RAIN dropped what came so far (a try it checked and sent back,
            // or a long reply being made short): start the bubble again.
            val restart = sofar.lastIndexOf(RESTART)
            if (restart >= 0) sofar.delete(0, restart + RESTART.length)
            // The note on which tools earlier replies used is for the model alone.
            latest = sofar.toString().replace(NOTE, "").trimEnd()
            if (queued.compareAndSet(false, true)) {
                scope.launch(Dispatchers.Main) {
                    queued.set(false)
                    run.text = latest
                    // A message that waited its turn shows its reply once words come.
                    if (lines.none { it.key == run.replyKey } && lines.any { it.key == run.mineKey }) {
                        lines += Line(run.replyKey, Role.ASSISTANT, "", live = true)
                    }
                    // Only touches the screen while this chat is the one open.
                    update(run.replyKey) { it.copy(text = latest) }
                }
            }
            return true
        }
    }

    private companion object {
        /** Sent by the core when the words so far are to be dropped. */
        const val RESTART = "[[restart]]"
        /** A "[Tools used…]" or "[Note for you…]" note, finished or still arriving. */
        val NOTE = Regex("""\[(tools used|note for you)[^\]]*(\]|$)""", RegexOption.IGNORE_CASE)
    }

    private fun update(key: String, change: (Line) -> Line) {
        val i = lines.indexOfFirst { it.key == key }
        if (i >= 0) lines[i] = change(lines[i])
    }

    /**
     * The reply is over. Read what the core saved and give the two lines
     * their ids and final words, in place, under the same keys.
     */
    private suspend fun settle(id: String, run: Run, reply: uniffi.rain_core.Message?, failure: Throwable?, shown: Boolean) {
        val saved = io { app.core.messages(id) }.getOrNull()
        // The person may have opened another chat meanwhile: then this one
        // is shown fresh from what was saved when they come back.
        if (conversationId != id) return
        if (shown) failure?.let { error = it.friendly() }
        // The name and colour, which Mira may have just changed when asked.
        io { app.core.conversation(id) }.getOrNull()?.let { c ->
            title = c.title
            color = c.color
        }
        val user = saved?.lastOrNull { it.role == Role.USER && it.text.trim() == run.words }
            ?: saved?.lastOrNull { it.role == Role.USER }
        val answer = reply ?: saved?.lastOrNull()?.takeIf { it.role == Role.ASSISTANT && failure == null }
        update(run.mineKey) { if (user != null) it.copy(id = user.id) else it }
        if (answer != null && lines.any { it.id == answer.id && it.key != run.replyKey }) {
            // Another reply already shows this answer: it took this message in.
            lines.removeAll { it.key == run.replyKey }
        } else if (answer != null) {
            if (lines.none { it.key == run.replyKey }) lines += Line(run.replyKey, Role.ASSISTANT, "")
            update(run.replyKey) {
                it.copy(
                    text = answer.text, id = answer.id, live = false, attachments = answer.attachments,
                    parts = answer.parts, remembered = answer.remembered,
                )
            }
        } else {
            val i = lines.indexOfFirst { it.key == run.replyKey }
            if (i >= 0) {
                if (lines[i].text.isBlank()) lines.removeAt(i) else lines[i] = lines[i].copy(live = false)
            }
        }
    }

    /** Stop the reply in this chat only. Replies in other chats go on. */
    fun stop() {
        val id = conversationId ?: return
        app.core.cancelConversation(id)
    }

    fun delete(onDone: () -> Unit) {
        val id = conversationId ?: return
        app.core.cancelConversation(id)
        scope.launch {
            io {
                val files = app.core.messages(id).flatMap { it.attachments }
                app.core.deleteConversation(id)
                Attachments.discard(files)
            }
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
 *
 * The list is laid out from the bottom up, so a reply that grows keeps its
 * last line in view on its own, with no scrolling on every word.
 */
@Composable
fun ChatPane(
    chat: ChatController,
    app: RainApp,
    name: String,
    top: Dp,
    bottom: Dp,
    onReadingBack: (Boolean) -> Unit = {},
) {
    val listState = rememberLazyListState()
    // Reading back through older messages tucks the tabs away so only the
    // message bar stays; any move toward the newest, or reaching it, brings
    // them back. Read from the finger, not the list, so the dock changing
    // height can't flip it back and forth.
    val atNewest by remember { derivedStateOf { !listState.canScrollBackward } }
    LaunchedEffect(atNewest) { if (atNewest) onReadingBack(false) }
    val readBack = remember {
        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source == NestedScrollSource.UserInput) {
                    // Reversed list: the finger moving down shows older messages.
                    if (available.y > 6f && listState.canScrollForward) onReadingBack(true) else if (available.y < -6f) onReadingBack(false)
                }
                return Offset.Zero
            }
        }
    }
    val doing by AppTools.doing.collectAsState()
    val asking by AppTools.asking.collectAsState()
    val reduced = LocalReducedMotion.current
    // One copy of the list per change, newest first. The keys below are read
    // later, while the list lays out, so they must come from this copy and
    // not from the live list, which may have been cleared in the meantime
    // (opening another space, starting a new chat).
    val shown = chat.lines.asReversed().toList()
    val count = shown.size

    // A new message: bring the bottom into view. Words arriving don't scroll.
    LaunchedEffect(count) {
        if (count > 0 && listState.firstVisibleItemIndex > 0) listState.animateScrollToItem(0)
    }

    Box(Modifier.fillMaxSize().nestedScroll(readBack)) {
        LazyColumn(
            state = listState,
            reverseLayout = true,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = top + 20.dp, bottom = bottom + 16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp, Alignment.Bottom),
        ) {
            // Replies to tap, right under the last answer; they go as soon as
            // one is tapped or another message is sent. First here, so at the bottom of the reversed list.
            val chips = chat.suggestions.toList()
            // They stay while the person types; a newer message takes them away.
            if (chips.isNotEmpty() && !chat.busy && shown.firstOrNull()?.let { it.role == Role.ASSISTANT && it.key == chat.suggestedFor } == true) {
                item(key = "suggested-replies", contentType = "suggestions") {
                    // One under another, like steps, so each reads whole.
                    Column(
                        Modifier
                            .animateItem(fadeInSpec = if (reduced) null else tween(260, easing = RainEase), fadeOutSpec = null)
                            .fillMaxWidth()
                            .padding(start = 4.dp, end = 48.dp)
                            .semantics { contentDescription = "Suggested replies" },
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        chips.forEach { words -> ReplyStep(words) { chat.send(words) } }
                    }
                }
            }
            // Background jobs, under the newest messages while they work.
            chat.jobs.toList().asReversed().forEach { job ->
                item(key = "job-${job.id}", contentType = "job") {
                    Box(Modifier.animateItem(fadeInSpec = if (reduced) null else tween(260, easing = RainEase), fadeOutSpec = null)) {
                        JobCard(job, name, onStop = { chat.stopJob(job) }, onRestart = { chat.restartJob(job) })
                    }
                }
            }
            itemsIndexed(shown, key = { _, line -> line.key }, contentType = { _, line -> line.role }) { _, line ->
                Box(
                    Modifier.animateItem(
                        fadeInSpec = if (reduced) null else tween(320, easing = RainEase),
                        placementSpec = if (reduced) null else spring(stiffness = Spring.StiffnessMediumLow, visibilityThreshold = IntOffset.VisibilityThreshold),
                        fadeOutSpec = null,
                    ),
                ) {
                    if (line.role == Role.USER) {
                        Mine(line, spaceShade(chat.color))
                    } else {
                        Reply(
                            line = line,
                            app = app,
                            status = if (asking != null) "Waiting for your yes" else doing ?: "$name is thinking",
                            mood = if (asking != null) Mood.Waiting else if (doing != null) Mood.Working else Mood.Thinking,
                            onForget = { note -> chat.forgetRemembered(line, note) },
                        )
                    }
                }
            }
        }
        if (chat.loaded && count == 0) EmptyChat(chat, name, top, bottom)
    }
}

/** A suggested reply: a soft outlined step that wraps to two lines at most. */
@Composable
private fun ReplyStep(words: String, onClick: () -> Unit) {
    val c = Rain.c
    val shape = RoundedCornerShape(20.dp)
    Box(
        Modifier
            .press(onClick = onClick)
            .heightIn(min = 44.dp)
            .clip(shape)
            .background(c.s1)
            .border(1.dp, c.line, shape)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        Text(words, color = c.ink, fontWeight = Heavy, fontSize = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun EmptyChat(chat: ChatController, name: String, top: Dp, bottom: Dp) {
    val reduced = LocalReducedMotion.current
    // Between the two bars, centred when it fits; with large text or a short
    // screen it scrolls instead of sliding under the message bar.
    BoxWithConstraints(Modifier.fillMaxSize().padding(top = top, bottom = bottom)) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .heightIn(min = maxHeight)
                .padding(horizontal = 24.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.Center,
        ) {
            RainMark(56.dp, mood = Mood.Ready)
            Gap(20.dp)
            Text("What should $name do?", style = MaterialTheme.typography.headlineMedium, color = Rain.ink)
            Gap(8.dp)
            Note("$name plans it, does the small steps, and stops for your yes before anything is sent, paid or deleted.")
            Gap(20.dp)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                suggestions.forEach { s ->
                    Box(
                        Modifier
                            .press(haptic = true) { chat.typeTo(s, reduced) }
                            .heightIn(min = 44.dp)
                            .clip(RoundedCornerShape(22.dp))
                            .background(Rain.s1)
                            .border(1.dp, Rain.line, RoundedCornerShape(22.dp))
                            .padding(horizontal = 16.dp, vertical = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) { Text(s, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 15.sp) }
                }
            }
        }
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

/** What the person sent: a bubble on the right. */
@Composable
private fun Mine(line: Line, fill: SpaceShade?) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (line.attachments.isNotEmpty()) AttachedRow(line.attachments, onRemove = null)
        if (line.text.isNotBlank()) {
            MessageMenu(line, app = null) { open ->
                Box(
                    Modifier
                        .widthIn(max = 300.dp)
                        .clip(RoundedCornerShape(24.dp, 24.dp, 8.dp, 24.dp))
                        .background(fill?.bubble ?: Rain.s3)
                        .then(open)
                        .padding(horizontal = 18.dp, vertical = 12.dp),
                ) { Text(line.text, color = fill?.ink ?: Rain.ink, fontSize = 17.sp, lineHeight = 25.sp) }
            }
        }
    }
}

/** Photos as small pictures and files as named tiles; [onRemove] adds a cross to each. */
@Composable
fun AttachedRow(list: List<Attachment>, onRemove: ((Attachment) -> Unit)?) {
    Row(
        Modifier.horizontalScroll(rememberScrollState()).semantics { contentDescription = "Attached files" },
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        list.forEach { item -> AttachedTile(item, onRemove) }
    }
}

@Composable
private fun AttachedTile(item: Attachment, onRemove: ((Attachment) -> Unit)?) {
    val photo = item.mime.startsWith("image/")
    val context = LocalContext.current
    // In a sent message or a reply, a tap opens the file in the phone's own app.
    val open = if (onRemove == null) {
        Modifier.clickable(onClickLabel = "Open ${item.name}") { openFile(context, item) }
    } else {
        Modifier
    }
    Box(open) {
        if (photo) {
            val picture by produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, item.path) {
                value = io { Attachments.thumbnail(item.path, 240)?.asImageBitmap() }.getOrNull()
            }
            Box(
                Modifier
                    .size(84.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(Rain.s3)
                    .border(1.dp, Rain.line, RoundedCornerShape(18.dp)),
            ) {
                picture?.let {
                    androidx.compose.foundation.Image(
                        it, item.name,
                        contentScale = androidx.compose.ui.layout.ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        } else {
            Row(
                Modifier
                    .height(56.dp)
                    .widthIn(max = 220.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(Rain.s3)
                    .border(1.dp, Rain.line, RoundedCornerShape(18.dp))
                    .padding(start = 12.dp, end = if (onRemove != null) 30.dp else 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(RainIcons.Copy, null, tint = Rain.muted, modifier = Modifier.size(20.dp))
                Column {
                    Text(item.name, color = Rain.ink, fontSize = 14.sp, fontWeight = Heavy, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(kindOf(item), color = Rain.muted, fontSize = 12.sp, maxLines = 1)
                }
            }
        }
        if (onRemove != null) {
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(4.dp)
                    .size(24.dp)
                    .clip(CircleShape)
                    .background(Rain.ink)
                    .clickable { onRemove(item) }
                    .semantics { contentDescription = "Remove ${item.name}" },
                contentAlignment = Alignment.Center,
            ) { Icon(RainIcons.Close, null, tint = Rain.bg, modifier = Modifier.size(14.dp)) }
        }
    }
}

/**
 * Opens a file with the app the person picks, read only. When no app on the
 * phone opens that type, the share sheet comes up so they can send it on.
 */
fun openFile(context: android.content.Context, item: Attachment) {
    val file = java.io.File(item.path)
    if (!file.exists()) {
        android.widget.Toast.makeText(context, "That file is no longer on this phone", android.widget.Toast.LENGTH_SHORT).show()
        return
    }
    val uri = runCatching {
        androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".files", file)
    }.getOrNull() ?: return
    val view = android.content.Intent(android.content.Intent.ACTION_VIEW)
        .setDataAndType(uri, item.mime)
        .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION or android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
    val opened = runCatching { context.startActivity(view) }.isSuccess
    if (!opened) shareFile(context, item)
}

/** Sends a file on through the share sheet. */
fun shareFile(context: android.content.Context, item: Attachment) {
    val file = java.io.File(item.path)
    val uri = runCatching {
        androidx.core.content.FileProvider.getUriForFile(context, context.packageName + ".files", file)
    }.getOrNull() ?: return
    val send = android.content.Intent(android.content.Intent.ACTION_SEND)
        .setType(item.mime)
        .putExtra(android.content.Intent.EXTRA_STREAM, uri)
        .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION)
    runCatching {
        context.startActivity(
            android.content.Intent.createChooser(send, item.name).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }
}

private fun kindOf(item: Attachment): String {
    val ext = item.name.substringAfterLast('.', "").uppercase()
    val read = if (item.text.isNullOrBlank()) "" else " · read"
    return (if (ext.isNotEmpty() && ext.length <= 5) ext else "File") + read
}

/**
 * A reply: just the words, with no name or mark above them (Nani, Dec 16).
 * While nothing has come yet, the Companion and what is happening show
 * in the reply's place; they fold away as the words open.
 */
@Composable
private fun Reply(line: Line, app: RainApp, status: String, mood: Mood = Mood.Thinking, onForget: ((Remembered) -> Unit)? = null) {
    val waiting = line.live && line.text.isEmpty()
    val reduced = LocalReducedMotion.current
    Column(Modifier.fillMaxWidth()) {
        AnimatedVisibility(
            visible = waiting,
            enter = if (reduced) EnterTransition.None else fadeIn(tween(240)),
            exit = if (reduced) ExitTransition.None else fadeOut(tween(160)) + shrinkVertically(tween(240, easing = RainEase), shrinkTowards = Alignment.Top),
        ) {
            Row(
                Modifier.padding(start = 6.dp, bottom = 8.dp).height(24.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RainMark(22.dp, mood = mood)
                Muse(status)
            }
        }
        AnimatedVisibility(
            visible = !waiting,
            enter = if (reduced) EnterTransition.None else fadeIn(tween(240)) + expandVertically(tween(280, easing = RainEase), expandFrom = Alignment.Top),
            exit = ExitTransition.None,
        ) {
            // Short messages, one under another, like texts from a friend.
            val bubbles = line.bubbles
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                bubbles.forEachIndexed { i, words ->
                    val last = i == bubbles.lastIndex
                    MessageMenu(line, app, words) { open ->
                        Box(
                            Modifier
                                .widthIn(max = 360.dp)
                                .clip(RoundedCornerShape(if (last) 26.dp else 22.dp))
                                .background(Rain.s1)
                                .then(open)
                                .padding(horizontal = 18.dp, vertical = 14.dp),
                        ) {
                            MarkdownText(
                                text = words,
                                ink = Rain.ink,
                                muted = Rain.muted,
                                codeBg = Rain.s2,
                                link = Rain.ink,
                                tail = if (line.live && last) " ▍" else "",
                            )
                        }
                    }
                }
            }
        }
        // Files Mira made in this reply: tap to open, under the words.
        if (line.attachments.isNotEmpty() && !line.live) {
            Box(Modifier.padding(start = 4.dp, top = 8.dp)) { AttachedRow(line.attachments, onRemove = null) }
        }
        // What this reply saved to memory, each with a way to take it back.
        if (line.remembered.isNotEmpty() && !line.live && onForget != null) {
            Column(Modifier.padding(start = 8.dp, top = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                line.remembered.forEach { note -> RememberedRow(note) { onForget(note) } }
            }
        }
    }
}

/** "Remembered: …" under a reply, with Undo. */
@Composable
private fun RememberedRow(note: Remembered, onUndo: () -> Unit) {
    Row(
        Modifier.semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(RainIcons.Memory, null, tint = Rain.muted, modifier = Modifier.size(16.dp))
        Text(
            "Remembered: ${note.text}",
            color = Rain.muted,
            fontSize = 14.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        Text(
            "Undo",
            color = Rain.ink,
            fontSize = 14.sp,
            fontWeight = Heavy,
            modifier = Modifier
                .clip(RoundedCornerShape(12.dp))
                .clickable(onClickLabel = "Forget this note") { onUndo() }
                .heightIn(min = 44.dp)
                .padding(horizontal = 10.dp, vertical = 12.dp),
        )
    }
}

/** A background job in this chat: what it's for, what it's doing, and Stop or Start again. */
@Composable
private fun JobCard(job: HelperJob, name: String, onStop: () -> Unit, onRestart: () -> Unit) {
    val c = Rain.c
    val shape = RoundedCornerShape(22.dp)
    val going = job.status == JobStatus.STARTING || job.status == JobStatus.RUNNING
    Column(
        Modifier
            .fillMaxWidth()
            .padding(end = 32.dp)
            .clip(shape)
            .background(c.s1)
            .border(1.dp, c.line, shape)
            .padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            if (going) RainMark(20.dp, mood = Mood.Working)
            Column(Modifier.weight(1f)) {
                Text(job.goal, color = c.ink, fontWeight = Heavy, fontSize = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                val line = when (job.status) {
                    JobStatus.STARTING -> "$name is getting started in the background"
                    JobStatus.RUNNING -> job.step.ifBlank { "$name is working on it in the background" }
                    JobStatus.STOPPED -> "Stopped. $name kept what it found so far."
                    JobStatus.FAILED -> job.result?.takeIf { it.isNotBlank() } ?: "This couldn't finish."
                    JobStatus.DONE -> "Done"
                }
                Text(line, color = c.muted, fontSize = 14.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            val (label, act) = if (going) "Stop" to onStop else "Start again" to onRestart
            Text(
                label,
                color = c.ink,
                fontWeight = Heavy,
                fontSize = 15.sp,
                modifier = Modifier
                    .clip(RoundedCornerShape(14.dp))
                    .clickable(onClickLabel = "$label: ${job.goal}") { act() }
                    .heightIn(min = 44.dp)
                    .padding(horizontal = 12.dp, vertical = 12.dp),
            )
        }
    }
}

/**
 * Long-press on a message for Copy, and on a finished reply, Read aloud.
 * [content] gets the modifier that opens the menu.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageMenu(line: Line, app: RainApp?, words: String = line.text, content: @Composable (Modifier) -> Unit) {
    val context = LocalContext.current
    val haptic = LocalHapticFeedback.current
    var menu by remember { mutableStateOf(false) }
    val speaking = app?.voice?.speaking?.collectAsState()?.value
    Box {
        content(
            Modifier.combinedClickable(
                onClickLabel = null,
                onLongClickLabel = "Message options",
                onClick = {},
                onLongClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    menu = true
                },
            ),
        )
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = Rain.s1) {
            DropdownMenuItem(
                text = { Text("Copy", color = Rain.ink) },
                leadingIcon = { Icon(RainIcons.Copy, null, tint = Rain.ink) },
                onClick = {
                    menu = false
                    copy(context, words)
                },
            )
            val id = line.id
            if (app != null && id != null && !line.live) {
                val reading = speaking == id
                DropdownMenuItem(
                    text = { Text(if (reading) "Stop reading" else "Read aloud", color = Rain.ink) },
                    leadingIcon = { Icon(if (reading) RainIcons.Stop else RainIcons.Speaker, null, tint = Rain.ink) },
                    onClick = {
                        menu = false
                        if (reading) app.voice.stopSpeaking() else app.voice.speak(id, line.text)
                    },
                )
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
 * sends, or with nothing typed, listens and sends what you say. Spoken words
 * are typed into the box as they are heard, a few letters a frame.
 */
@Composable
fun MessageBar(chat: ChatController, app: RainApp, name: String, onAdd: () -> Unit) {
    val context = LocalContext.current
    val haptic = LocalHapticFeedback.current
    val reduced = LocalReducedMotion.current
    val listening by app.voice.listening.collectAsState()
    val level by app.voice.level.collectAsState()
    var explainMic by remember { mutableStateOf(false) }
    // A one-tap fix shown beside a mic problem, when there is one.
    var micFix by remember { mutableStateOf(false) }

    // Listening goes on through pauses until Stop or Send; Send sends at once.
    fun startListening() {
        val before = chat.draft.trimEnd()
        fun join(words: String) = listOf(before, words).filter { it.isNotBlank() }.joinToString(" ")
        chat.error = null
        micFix = false
        app.voice.listen(
            onWords = { words -> chat.typeTo(join(words), reduced) },
            onError = { message, offerOnline -> chat.error = message; micFix = offerOnline },
        )
    }

    val askMic = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) startListening() else chat.error = "$name can't hear you without the microphone. You can allow it in the phone's settings."
    }
    fun micAllowed() = ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    fun listen() {
        if (!app.voice.canListen()) {
            chat.error = "This phone has no speech recogniser turned on. You can turn one on in the phone's settings."
            return
        }
        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
        if (micAllowed()) startListening() else explainMic = true
    }

    // Opened from the assistant gesture: listen straight away, but never ask for the mic unprompted.
    val listenAsked by Opens.listen.collectAsState()
    LaunchedEffect(listenAsked) {
        if (!listenAsked) return@LaunchedEffect
        Opens.listen.value = false
        if (!chat.busy && !listening && micAllowed() && app.voice.canListen()) startListening()
    }

    val hasInput = chat.draft.isNotBlank() || chat.pending.isNotEmpty()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // While Mira has a page open, the glowing Browser button says so; no strip here.
        // Problems show right above the box, where the eyes already are.
        AnimatedVisibility(
            visible = chat.error != null,
            enter = fadeIn(tween(200)) + expandVertically(tween(240, easing = RainEase)),
            exit = fadeOut(tween(160)) + shrinkVertically(tween(200, easing = RainEase)),
        ) {
            var shown by remember { mutableStateOf("") }
            chat.error?.let { shown = it }
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(Rain.s1)
                    .border(1.dp, Rain.line, RoundedCornerShape(20.dp))
                    .padding(start = 16.dp, top = 6.dp, bottom = 6.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(shown, color = Rain.danger, fontSize = 14.sp, lineHeight = 19.sp, modifier = Modifier.weight(1f))
                if (micFix) {
                    Pill(
                        "Allow online",
                        {
                            app.prefs.setSpeechOnline(true)
                            chat.error = null
                            micFix = false
                            startListening()
                        },
                        kind = PillKind.Outline,
                        height = 36.dp,
                        padH = 14.dp,
                        modifier = Modifier.padding(start = 6.dp),
                    )
                }
                CircleButton(RainIcons.Close, "Dismiss", { chat.error = null; micFix = false }, size = 36.dp, edge = null, iconSize = 18.dp)
            }
        }
        // What goes with the next message, with a cross on each to take it off.
        AnimatedVisibility(
            visible = chat.pending.isNotEmpty() || chat.adding > 0,
            enter = fadeIn(tween(200)) + expandVertically(tween(240, easing = RainEase)),
            exit = fadeOut(tween(140)) + shrinkVertically(tween(180, easing = RainEase)),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                AttachedRow(chat.pending.toList(), onRemove = { chat.unattach(it) })
                if (chat.adding > 0) Text("Reading…", color = Rain.muted, fontSize = 14.sp)
            }
        }
        Row(
            Modifier
                .fillMaxWidth()
                .heightIn(min = 62.dp)
                .clip(RoundedCornerShape(31.dp))
                .background(Rain.s1)
                .border(1.dp, Rain.line, RoundedCornerShape(31.dp))
                .padding(start = 7.dp, end = 7.dp, top = 7.dp, bottom = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CircleButton(
                icon = RainIcons.Plus,
                label = "Add to chat",
                onClick = onAdd,
                size = 46.dp,
                fill = Rain.s1,
                edge = null,
                iconSize = 22.dp,
            )
            HGap(6.dp)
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
                        onValueChange = chat::edit,
                        textStyle = TextStyle(color = Rain.ink, fontSize = 18.sp, fontFamily = Atkinson, lineHeight = 24.sp),
                        cursorBrush = SolidColor(Rain.ink),
                        maxLines = 6,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            if (!chat.busy || !hasInput) {
                CircleButton(
                    icon = if (listening) RainIcons.Stop else RainIcons.Mic,
                    label = if (listening) "Stop listening" else "Speak",
                    onClick = { if (listening) app.voice.stopListening() else listen() },
                    size = 46.dp,
                    fill = if (listening) Rain.s3 else Rain.s1,
                    edge = null,
                    iconSize = 22.dp,
                )
                HGap(4.dp)
            }
            // Words typed while a reply is written send at once: they go to that reply.
            val stops = chat.busy && !hasInput
            val (icon, label) = if (stops) RainIcons.Stop to "Stop" else RainIcons.Up to "Send"
            CircleButton(
                icon = icon,
                label = label,
                onClick = {
                    when {
                        stops -> chat.stop()
                        hasInput -> {
                            if (listening) app.voice.stopListening()
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            chat.sendNow()
                        }
                    }
                },
                size = 48.dp,
                fill = if (stops || hasInput) Rain.ink else Rain.s3,
                edge = null,
                tint = if (stops || hasInput) Rain.bg else Rain.faint,
                iconSize = 22.dp,
            )
        }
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
