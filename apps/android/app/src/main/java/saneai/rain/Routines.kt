package saneai.rain

import android.Manifest
import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.rain_core.ReplyListener

/**
 * Runs the routines whose time has come and leaves a note for each answer.
 * The worker calls this, after an alarm or every 15 minutes; the lock makes sure a
 * routine never runs twice at once.
 */
object RoutineRunner {
    const val CHANNEL = "routines"
    /** The morning brief's note. */
    const val BRIEF_CHANNEL = "brief"
    /** Messages the assistant starts on its own: heads-ups, meals, trips, the heartbeat. */
    const val CHECK_IN_CHANNEL = "check_ins"
    /** The intent extra that says which page a note opens: "brief" or "chat:<id>". */
    const val OPEN = "open"
    private val lock = Mutex()

    suspend fun runDue(app: RainApp) = lock.withLock {
        withContext(Dispatchers.IO) {
            app.syncClock()
            val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
            runRoutines(app, System.currentTimeMillis() / 1000, name)
            morningBrief(app)
            wake(app, name)
            Places.syncFences(app)
            RainWidget.refresh(app)
        }
    }

    /**
     * Runs each routine due at [now], out of sight: a notify one sends its line,
     * an agent one Mira's result, and each note opens that routine's own chat.
     * A run with nothing to say sends nothing.
     */
    internal fun runRoutines(app: RainApp, now: Long, name: String) {
        val core = app.core
        for (routine in runCatching { core.dueRoutines(now) }.getOrDefault(emptyList())) {
            runCatching {
                core.runRoutine(routine.id, Models.choice(app), Quiet, OnDeviceModel, AppTools.forRoutine(app, routine.id))
            }.onSuccess { reply ->
                notify(app, CHANNEL, name, routine.title, reply.text, routine.id.hashCode(), "chat:${reply.conversationId}")
            }
        }
    }

    /** At the person's brief time, read mail, calendars and texts for today's list. Mira writes the morning message herself, in [wake]. */
    private fun morningBrief(app: RainApp) {
        val core = app.core
        if (!runCatching { core.briefDue() }.getOrDefault(false)) return
        runCatching { core.refreshBrief(Models.choice(app), OnDeviceModel, AppTools.quiet(app)) }
    }

    /**
     * Wake Mira if a reason is due (morning, an event coming up, a meal, a
     * trip, the heartbeat). She writes in her own words in the check-ins
     * chat; the note goes out only when RAIN isn't open.
     */
    private fun wake(app: RainApp, name: String) {
        val nudge = runCatching {
            app.core.wakeMira(Models.choice(app), Quiet, OnDeviceModel, AppTools.quiet(app), Phone.today(app))
        }.getOrNull() ?: return
        said(app, name, CHECK_IN_CHANNEL, nudge.text, nudge.conversationId, nudge.id.hashCode())
    }

    /** Mira wrote on her own: the open chat shows it, and a note when RAIN isn't in front. */
    fun said(app: RainApp, name: String, channel: String, text: String, conversationId: String, id: Int) {
        Jobs.chats.tryEmit(conversationId)
        if (Jobs.visible) return
        notify(app, channel, name, name, text, id, "chat:$conversationId")
        if (app.prefs.readAloud.value) app.voice.speak("said-$id", text)
    }


    /** Seconds since 1970 when the next routine is due, or null with none on. */
    fun nextDue(app: RainApp): Long? =
        runCatching { app.core.routines().filter { it.enabled }.minOfOrNull { it.nextRunAt } }.getOrNull()

    @SuppressLint("MissingPermission") // checked just below
    fun notify(context: Context, channel: String, name: String, title: String, text: String, id: Int, open: String) {
        if (!notesAllowed(context)) return
        val note = NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setLargeIcon(RoutineRunner.face(context))
            .setContentTitle(title)
            .setSubText(name)
            .setContentText(text.take(120))
            .setStyle(NotificationCompat.BigTextStyle().bigText(text.take(600)))
            .setContentIntent(openApp(context, open, id))
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(id, note)
    }

    @Volatile private var faceCache: Bitmap? = null

    /**
     * The Companion on its tile, carried by every note. Some phones (Xiaomi's
     * HyperOS) show their own saved copy of an app's icon beside a note, and
     * can keep an old one after an update; with this picture the note shows
     * the Companion whatever the phone saved.
     */
    fun face(context: Context): Bitmap? = faceCache ?: runCatching {
        ContextCompat.getDrawable(context, R.mipmap.ic_rain_round)?.toBitmap(192, 192)
    }.getOrNull()?.also { faceCache = it }

    fun notesAllowed(context: Context): Boolean =
        Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    fun openApp(context: Context, open: String? = null, request: Int = 0): PendingIntent = PendingIntent.getActivity(
        context, request,
        Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
            .apply { if (open != null) putExtra(OPEN, open) },
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private object Quiet : ReplyListener {
        override fun onText(text: String): Boolean = true
    }
}

/** The ring behind RAIN's mark in the notification shade: charcoal ink. */
const val NOTE_INK: Int = 0xFF161814.toInt()
