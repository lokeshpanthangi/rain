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
        // Lines written ahead by older versions are no longer used.
        app.getSharedPreferences(LINES, Context.MODE_PRIVATE).edit().clear().apply()
        if (upcoming.isNotEmpty() && !RoutineRunner.notesAllowed(app)) needsNotifications.value = true
        changed.value += 1
    }

    private const val LINES = "reminder_lines"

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

    /**
     * Show a reminder. [said] is what Mira wrote for it when it rang; without
     * it (no model, no network) the reminder's own words show, so a
     * reminder is never lost.
     */
    @SuppressLint("MissingPermission") // checked first
    fun show(context: Context, id: String, text: String, repeats: Boolean = false, said: String? = null, conversationId: String? = null) {
        val app = context.applicationContext as RainApp
        val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
        if (conversationId != null) Jobs.chats.tryEmit(conversationId)
        // Open in front of them, Mira's words are already in the chat.
        if (said != null && Jobs.visible) return
        if (!RoutineRunner.notesAllowed(context)) return
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setLargeIcon(RoutineRunner.face(context))
            .setContentTitle(if (said != null) name else text)
            .apply {
                if (said != null) {
                    setContentText(said.take(120))
                    setStyle(NotificationCompat.BigTextStyle().bigText(said.take(600)))
                }
            }
            .setSubText(name)
            .setDefaults(NotificationCompat.DEFAULT_ALL)
            .setCategory(NotificationCompat.CATEGORY_REMINDER)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setContentIntent(RoutineRunner.openApp(context, conversationId?.let { "chat:$it" }, id.hashCode()))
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
        if (app.prefs.readAloud.value) app.voice.speak("reminder-$id", said ?: text)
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
        // Mira says it herself: the work runs as soon as Android allows.
        ReminderWorker.start(context, id, text, repeats)
        // A repeating one is set again for its next go.
        if (repeats) Reminders.sync(app)
    }
}

/**
 * A reminder rang: wake Mira to tell the person in her own words. If she
 * can't answer within a minute, or at all, the reminder shows as written.
 */
class ReminderWorker(context: Context, params: androidx.work.WorkerParameters) :
    androidx.work.CoroutineWorker(context, params) {
    override suspend fun doWork(): androidx.work.ListenableWorker.Result {
        val app = applicationContext as RainApp
        val id = inputData.getString("id") ?: return androidx.work.ListenableWorker.Result.success()
        val text = inputData.getString("text") ?: return androidx.work.ListenableWorker.Result.success()
        val repeats = inputData.getBoolean("repeats", false)
        app.syncClock()
        val nudge = kotlinx.coroutines.withTimeoutOrNull(60_000L) {
            kotlinx.coroutines.withContext(Dispatchers.IO) {
                runCatching {
                    app.core.remindWithMira(text, Models.choice(app), Quiet, OnDeviceModel, AppTools.quiet(app), Phone.today(app))
                }.getOrNull()
            }
        }
        Reminders.show(app, id, text, repeats, said = nudge?.text, conversationId = nudge?.conversationId)
        return androidx.work.ListenableWorker.Result.success()
    }

    override suspend fun getForegroundInfo(): androidx.work.ForegroundInfo {
        val note = NotificationCompat.Builder(applicationContext, RoutineRunner.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setLargeIcon(RoutineRunner.face(applicationContext))
            .setContentTitle("Getting your reminder ready")
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .build()
        return androidx.work.ForegroundInfo(7003, note)
    }

    private object Quiet : uniffi.rain_core.ReplyListener {
        override fun onText(text: String): Boolean = true
    }

    companion object {
        fun start(context: Context, id: String, text: String, repeats: Boolean) {
            val request = androidx.work.OneTimeWorkRequestBuilder<ReminderWorker>()
                .setExpedited(androidx.work.OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .setInputData(androidx.work.workDataOf("id" to id, "text" to text, "repeats" to repeats))
                .build()
            androidx.work.WorkManager.getInstance(context)
                .enqueueUniqueWork("rain.reminder.$id", androidx.work.ExistingWorkPolicy.KEEP, request)
        }
    }
}
