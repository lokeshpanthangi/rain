package saneai.rain

import android.Manifest
import android.annotation.SuppressLint
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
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
    /** Messages the assistant starts on its own. */
    const val CHECK_IN_CHANNEL = "check_ins"
    /** The intent extra that says which page a note opens: "brief" or "chat:<id>". */
    const val OPEN = "open"
    private val lock = Mutex()

    suspend fun runDue(app: RainApp) = lock.withLock {
        withContext(Dispatchers.IO) {
            app.syncClock()
            val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
            runRoutines(app, System.currentTimeMillis() / 1000, name)
            morningBrief(app, name)
            checkIn(app, name)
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

    /** At the person's brief time, read mail, calendars and texts, then say what today holds. */
    private fun morningBrief(app: RainApp, name: String) {
        val core = app.core
        if (!runCatching { core.briefDue() }.getOrDefault(false)) return
        runCatching { core.refreshBrief(Models.choice(app), OnDeviceModel, AppTools.quiet(app)) }
        val brief = runCatching { core.dayBrief(Phone.today(app)) }.getOrNull() ?: return
        val open = brief.items.filter { !it.done }
        val lines = open.take(5).joinToString("\n") { "• " + it.title }
        val text = if (lines.isEmpty()) brief.summary else brief.summary + "\n" + lines
        notify(app, BRIEF_CHANNEL, name, brief.greeting, text, BRIEF_NOTE, "brief")
    }

    /** Let the model decide whether to write first, from the person's own day. */
    private fun checkIn(app: RainApp, name: String) {
        val nudge = runCatching {
            app.core.nudgeCheck(Models.choice(app), OnDeviceModel, AppTools.quiet(app), Phone.today(app))
        }.getOrNull() ?: return
        notify(app, CHECK_IN_CHANNEL, name, name, nudge.text, nudge.id.hashCode(), "chat:${nudge.conversationId}")
    }

    private const val BRIEF_NOTE = 4_242

    /** Seconds since 1970 when the next routine is due, or null with none on. */
    fun nextDue(app: RainApp): Long? =
        runCatching { app.core.routines().filter { it.enabled }.minOfOrNull { it.nextRunAt } }.getOrNull()

    @SuppressLint("MissingPermission") // checked just below
    fun notify(context: Context, channel: String, name: String, title: String, text: String, id: Int, open: String) {
        if (!notesAllowed(context)) return
        val note = NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setSubText(name)
            .setContentText(text.take(120))
            .setStyle(NotificationCompat.BigTextStyle().bigText(text.take(600)))
            .setContentIntent(openApp(context, open, id))
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(id, note)
    }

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
