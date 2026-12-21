package saneai.rain

import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import uniffi.rain_core.AppSetting
import uniffi.rain_core.GeoPoint
import uniffi.rain_core.BrowserCommand
import uniffi.rain_core.BrowserPage
import uniffi.rain_core.CodeResult
import uniffi.rain_core.CodeRun
import uniffi.rain_core.TextMessage
import uniffi.rain_core.ToolApproval
import uniffi.rain_core.ToolHost
import uniffi.rain_core.webSearchSecretName

/** The setting that turns web search and page reading on or off. */
const val WEB_ACCESS = "web_access"

/** An action waiting for the person's yes or no. */
class AskFirst(val request: ToolApproval) {
    internal val answer = CompletableFuture<Boolean>()
    fun allow() = answer.complete(true)
    fun refuse() = answer.complete(false)
}

/**
 * What the core asks of the app while it uses tools: the secure store, the
 * person's yes for actions, and what's happening now. One for the screens;
 * routines in the background use [quiet], which never allows an action.
 */
class AppTools(
    private val app: RainApp,
    private val background: Boolean = false,
    /** A background job: it asks for a yes like the chat, but has no browser of its own. */
    private val job: Boolean = false,
    /** A routine's run in the background: it can ask for a yes, with a notification. */
    private val routine: String? = null,
) : ToolHost {
    override fun secret(name: String): String? = app.keys.get(name)

    override fun saveSecret(name: String, value: String?) = app.keys.put(name, value)

    override fun approve(request: ToolApproval): Boolean {
        if (background && routine == null) return false
        val ask = AskFirst(request)
        if (routine != null) {
            // Never push aside a card the person is answering now.
            if (!pending.compareAndSet(null, ask)) return false
        } else {
            pending.value = ask
        }
        // Waiting on the person while RAIN isn't open: one note, which
        // opens straight to the card and goes once it's answered.
        if (routine != null || job || !Jobs.visible) Approvals.note(app, request, routine)
        return try {
            // No answer in five minutes counts as no.
            ask.answer.get(5, TimeUnit.MINUTES)
        } catch (_: Exception) {
            false
        } finally {
            pending.compareAndSet(ask, null)
            Approvals.clear(app)
        }
    }

    override fun onActivity(text: String) {
        if (!background && !job) activity.value = text
    }

    override fun remindersChanged() {
        Reminders.sync(app)
        Wake.arm(app)
    }

    /** A real alarm in the phone's Clock app. Not from a routine: the phone won't open
     *  another app from the background, so those use a reminder instead. */
    override fun setAlarm(hour: UByte, minute: UByte, label: String): Boolean {
        if (background || job) return false
        val intent = android.content.Intent(android.provider.AlarmClock.ACTION_SET_ALARM)
            .putExtra(android.provider.AlarmClock.EXTRA_HOUR, hour.toInt())
            .putExtra(android.provider.AlarmClock.EXTRA_MINUTES, minute.toInt())
            .putExtra(android.provider.AlarmClock.EXTRA_MESSAGE, label)
            .putExtra(android.provider.AlarmClock.EXTRA_SKIP_UI, true)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        return runCatching { app.startActivity(intent) }.isSuccess
    }

    override fun canReadTexts(): Boolean = Phone.canReadTexts(app)

    override fun textMessages(since: Long, limit: UInt): List<TextMessage> =
        if (Phone.canReadTexts(app)) Phone.texts(app, since, limit.toInt()) else emptyList()

    // Only with the person there to watch and take over, never in the background.
    override fun hasBrowser(): Boolean = !background && !job

    // Long work from the chat goes to a background job; a routine or a job doesn't start more.
    override fun canRunJobs(): Boolean = !background && !job

    override fun startJob(id: String): Boolean {
        if (background || job) return false
        JobWorker.start(app, id)
        return true
    }

    override fun jobChanged(id: String) = Jobs.changed()

    override fun chatChanged(conversationId: String) = Jobs.reported(app, conversationId)

    /** Opens a sign-in page the person asked for in chat, in their own browser. */
    override fun openLink(url: String): Boolean {
        if (background || job || !url.startsWith("https://")) return false
        return runCatching {
            app.startActivity(
                android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url))
                    .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }.isSuccess
    }

    /** The app's own settings, for Mira to read and change when the person asks in chat. */
    override fun appSettings(): List<AppSetting> {
        val onOff = listOf("on", "off")
        fun yes(b: Boolean) = if (b) "on" else "off"
        val list = mutableListOf(
            AppSetting("look", "Look", app.prefs.look.value.name.lowercase(), saneai.rain.ui.Look.entries.map { it.name.lowercase() }),
            AppSetting("text_size", "Text size", app.prefs.size.value.name.lowercase(), saneai.rain.ui.UiSize.entries.map { it.name.lowercase() }),
            AppSetting("read_aloud", "Read replies aloud", yes(app.prefs.readAloud.value), onOff),
            AppSetting("reply_suggestions", "Reply suggestions", yes(app.prefs.suggest.value), onOff),
            AppSetting("online_speech", "Online speech", yes(app.prefs.speechOnline.value), onOff),
        )
        if (Updates.available) list += AppSetting("update_by_itself", "Update by itself", yes(Updates.auto(app)), onOff)
        return list
    }

    override fun setAppSetting(key: String, value: String): String? {
        if (background || job) return "Settings change only when the person asks in chat."
        val v = value.trim().lowercase()
        val on = when (v) {
            "on", "yes", "true", "1", "enable", "enabled" -> true
            "off", "no", "false", "0", "disable", "disabled" -> false
            else -> null
        }
        when (key) {
            "look" -> {
                val look = when (v) {
                    "light", "day" -> saneai.rain.ui.Look.LIGHT
                    "dark", "night", "black" -> saneai.rain.ui.Look.DARK
                    "phone", "system", "auto", "default" -> saneai.rain.ui.Look.PHONE
                    else -> return "Look takes light, dark or phone."
                }
                app.prefs.setLook(look)
            }
            "text_size" -> {
                val size = when (v) {
                    "small", "smaller" -> saneai.rain.ui.UiSize.SMALL
                    "default", "normal", "medium" -> saneai.rain.ui.UiSize.DEFAULT
                    "large", "big", "bigger" -> saneai.rain.ui.UiSize.LARGE
                    else -> return "Text size takes small, default or large."
                }
                app.prefs.setSize(size)
            }
            "read_aloud" -> app.prefs.setReadAloud(on ?: return "Give on or off.")
            "reply_suggestions" -> app.prefs.setSuggest(on ?: return "Give on or off.")
            "online_speech" -> app.prefs.setSpeechOnline(on ?: return "Give on or off.")
            "update_by_itself" -> if (Updates.available) Updates.setAuto(app, on ?: return "Give on or off.") else return "This build doesn't update itself."
            else -> return "\"$key\" isn't one of the app's settings."
        }
        return null
    }

    override fun browser(command: BrowserCommand): BrowserPage = Browser.run(app, command)

    override fun runCode(run: CodeRun): CodeResult = CodeBox.run(app, run)

    // A routine running in the background reads the last known place only.
    override fun location(): GeoPoint? = Places.here(app, fresh = !background && !job)

    override fun routeReady() {
        Maps.load(app)
        if (!background) Maps.showing.value = true
    }

    companion object {
        private val pending = MutableStateFlow<AskFirst?>(null)
        private val activity = MutableStateFlow<String?>(null)

        /** The action the chat should ask about now, if any. */
        val asking: StateFlow<AskFirst?> = pending.asStateFlow()

        /** What RAIN is doing now, like "Reading saneai.in". */
        val doing: StateFlow<String?> = activity.asStateFlow()

        fun clearActivity() {
            activity.value = null
        }

        fun quiet(app: RainApp) = AppTools(app, background = true)

        /** For a routine's run: quiet, but it can stop for the person's yes. */
        fun forRoutine(app: RainApp, id: String) = AppTools(app, background = true, routine = id)

        /** Where the person's Brave Search key is kept. */
        val searchKey: String by lazy { webSearchSecretName() }
    }
}

/** The note that says something waits for the person's yes. */
object Approvals {
    private const val NOTE = 7399

    @android.annotation.SuppressLint("MissingPermission") // checked in notesAllowed
    fun note(app: RainApp, request: ToolApproval, routine: String?) {
        if (!RoutineRunner.notesAllowed(app)) return
        // A routine's card is about that routine, and opens its chat.
        val mine = routine?.let { id -> runCatching { app.core.routines().find { it.id == id } }.getOrNull() }
        val task = mine?.title ?: request.action
        val open = mine?.conversationId?.let { "chat:$it" }
        val name = runCatching { app.core.assistantName() }.getOrDefault("Mira")
        val note = androidx.core.app.NotificationCompat.Builder(app, RoutineRunner.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setLargeIcon(RoutineRunner.face(app))
            .setContentTitle("Needs your approval: $task")
            .setSubText(name)
            .setContentText(request.action + ". Open RAIN to answer; it waits up to five minutes.")
            .setContentIntent(RoutineRunner.openApp(app, open, NOTE))
            .setAutoCancel(true)
            .build()
        androidx.core.app.NotificationManagerCompat.from(app).notify(NOTE, note)
    }

    fun clear(app: RainApp) {
        androidx.core.app.NotificationManagerCompat.from(app).cancel(NOTE)
    }
}

/** The answer to a connection's sign-in, for Settings to show. */
object SignIns {
    val result = MutableStateFlow<String?>(null)
}

/** The page a tapped note asked for: "brief", "tasks" or "chat:<id>". */
object Opens {
    val target = MutableStateFlow<String?>(null)

    /** Words shared into RAIN from another app, waiting for the chat box. */
    val shared = MutableStateFlow<String?>(null)

    /** Photos and files shared into RAIN, waiting for a new chat. */
    val files = MutableStateFlow<List<android.net.Uri>?>(null)

    /** Opened from the assistant gesture: start listening once the chat is up. */
    val listen = MutableStateFlow(false)
}

/** Something the brief reads changed (an app was connected): read again. */
object Briefs {
    val stale = MutableStateFlow(false)
}
