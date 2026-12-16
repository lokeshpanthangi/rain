package saneai.rain

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import java.util.TimeZone
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * One-off reminders. The core keeps them; this puts each one on the
 * phone's alarm clock so the notification shows on time, app open or not.
 *
 * [sync] is the only way alarms change: it reads every reminder still to
 * come, sets an alarm for each and cancels alarms for any that are gone.
 * It runs when the model sets or cancels one, when the person removes one,
 * at app start and after the phone restarts.
 */
object Reminders {
    const val CHANNEL = "reminders"
    private const val FIRE = "saneai.rain.REMINDER"
    const val DONE = "saneai.rain.REMINDER_DONE"
    private const val SCHEDULED = "reminders.scheduled"
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val lock = Mutex()

    /** Set when a reminder was made but notifications aren't allowed yet. */
    val needsNotifications = MutableStateFlow(false)

    /** Bumped after each sync so the Routines page can show the new list. */
    val changed = MutableStateFlow(0)

    fun channel(context: Context) {
        val channel = NotificationChannel(CHANNEL, "Reminders", NotificationManager.IMPORTANCE_HIGH).apply {
            description = "Reminders you asked for, at the time you set."
        }
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    fun sync(app: RainApp) {
        scope.launch { lock.withLock { syncNow(app) } }
    }

    private fun syncNow(app: RainApp) {
        val upcoming = runCatching { app.core.reminders() }.getOrElse { return }
        val alarms = app.getSystemService(AlarmManager::class.java)
        val store = app.getSharedPreferences("reminders", Context.MODE_PRIVATE)
        val before = store.getStringSet(SCHEDULED, emptySet()).orEmpty()
        val now = upcoming.map { it.id }.toSet()
        for (gone in before - now) alarms.cancel(pending(app, gone, null))
        for (reminder in upcoming) {
            val at = reminder.dueAt * 1000
            val intent = pending(app, reminder.id, reminder.text, reminder.everyMinutes != null)
            if (exactAllowed(app)) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
            } else {
                // Without the exact-alarm permission the phone may be a few minutes late.
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
            }
        }
        store.edit().putStringSet(SCHEDULED, now).apply()
        val lines = app.getSharedPreferences(LINES, Context.MODE_PRIVATE)
        lines.edit().apply { lines.all.keys.filter { it !in now }.forEach { remove(it) } }.apply()
        writeLines(app, upcoming.filter { !lines.contains(it.id) })
        if (upcoming.isNotEmpty() && !RoutineRunner.notesAllowed(app)) needsNotifications.value = true
        changed.value += 1
    }

    private const val LINES = "reminder_lines"

    /**
     * Ask the model for each new reminder's short line ("Time for your lunch")
     * well before it rings, and keep it for the alarm. Done apart from the
     * alarms, so a reminder never waits on a model; without a line the
     * reminder's own words show.
     */
    private fun writeLines(app: RainApp, missing: List<uniffi.rain_core.Reminder>) {
        // Only those ringing in the next few hours, and one writer at a time:
        // setting many reminders at once used to start a model call for
        // each, all together, and the service turned them away. The rest
        // get theirs at a later sync (each reminder that rings syncs again).
        val soon = System.currentTimeMillis() / 1000 + LINE_AHEAD_SECONDS
        val due = missing.filter { it.dueAt <= soon }.sortedBy { it.dueAt }.take(LINES_PER_SYNC)
        if (due.isEmpty() || !writing.compareAndSet(false, true)) return
        scope.launch {
            try {
                val lines = app.getSharedPreferences(LINES, Context.MODE_PRIVATE)
                for (reminder in due) {
                    val line = runCatching {
                        app.core.reminderLine(reminder.text, reminder.dueAt, Models.choice(app), OnDeviceModel)
                    }.getOrNull() ?: continue
                    lines.edit().putString(reminder.id, line).apply()
                }
            } finally {
                writing.set(false)
            }
        }
    }

    private const val LINE_AHEAD_SECONDS = 6 * 3_600L
    private const val LINES_PER_SYNC = 4
    private val writing = java.util.concurrent.atomic.AtomicBoolean(false)

    /** One alarm per reminder: the id in the address keeps them apart. */
    private fun pending(context: Context, id: String, text: String?, repeats: Boolean = false): PendingIntent {
        val intent = Intent(context, ReminderReceiver::class.java)
            .setAction(FIRE)
            .setData(Uri.parse("rain://reminder/$id"))
        if (text != null) intent.putExtra("text", text)
        if (repeats) intent.putExtra("repeats", true)
        return PendingIntent.getBroadcast(
            context, 0, intent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    /** Whether reminders can ring on the minute (Android 12+ asks the person). */
    fun exactAllowed(context: Context): Boolean =
        Build.VERSION.SDK_INT < 31 || context.getSystemService(AlarmManager::class.java).canScheduleExactAlarms()

    fun askExact(context: Context) {
        if (Build.VERSION.SDK_INT < 31) return
        runCatching {
            context.startActivity(
                Intent(android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
    }

    @SuppressLint("MissingPermission") // checked first
    fun show(context: Context, id: String, text: String, repeats: Boolean = false) {
        if (!RoutineRunner.notesAllowed(context)) return
        val app = context.applicationContext as RainApp
        val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
        val line = context.getSharedPreferences(LINES, Context.MODE_PRIVATE).getString(id, null)
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(line ?: text)
            .apply { if (line != null) setContentText(text) }
            .setSubText(name)
            .setDefaults(NotificationCompat.DEFAULT_ALL)
            .setCategory(NotificationCompat.CATEGORY_REMINDER)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setContentIntent(RoutineRunner.openApp(context))
            .setAutoCancel(true)
            .apply {
                // One that comes back until it's done: Done stops every go to come.
                if (repeats) {
                    val stop = PendingIntent.getBroadcast(
                        context, 1,
                        Intent(context, ReminderReceiver::class.java).setAction(DONE).setData(Uri.parse("rain://reminder/$id")),
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                    )
                    addAction(0, "Done", stop)
                }
            }
            .build()
        NotificationManagerCompat.from(context).notify(id.hashCode(), note)
        // With replies read aloud, the reminder is spoken too.
        if (app.prefs.readAloud.value) app.voice.speak("reminder-$id", line ?: text)
    }
}

/** Tells the core where the phone is, so "tomorrow at 9" means the person's 9. */
fun RainApp.syncClock() {
    val zone = TimeZone.getDefault()
    runCatching { core.setClock(zone.id, zone.getOffset(System.currentTimeMillis()) / 60_000) }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.data?.lastPathSegment ?: return
        val app = context.applicationContext as RainApp
        if (intent.action == Reminders.DONE) {
            runCatching { app.core.finishReminder(id) }
            NotificationManagerCompat.from(context).cancel(id.hashCode())
            Reminders.sync(app)
            return
        }
        val text = intent.getStringExtra("text") ?: return
        val repeats = intent.getBooleanExtra("repeats", false)
        Reminders.show(context, id, text, repeats)
        // A repeating one is set again for its next go.
        if (repeats) Reminders.sync(app)
        if ((context.applicationContext as RainApp).prefs.readAloud.value) {
            // Keep the app awake long enough for the phone's voice to say it.
            val done = goAsync()
            android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ done.finish() }, 9_000)
        }
    }
}
