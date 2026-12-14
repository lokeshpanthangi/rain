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
            val intent = pending(app, reminder.id, reminder.text)
            if (exactAllowed(app)) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
            } else {
                // Without the exact-alarm permission the phone may be a few minutes late.
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent)
            }
        }
        store.edit().putStringSet(SCHEDULED, now).apply()
        if (upcoming.isNotEmpty() && !RoutineRunner.notesAllowed(app)) needsNotifications.value = true
        changed.value += 1
    }

    /** One alarm per reminder: the id in the address keeps them apart. */
    private fun pending(context: Context, id: String, text: String?): PendingIntent {
        val intent = Intent(context, ReminderReceiver::class.java)
            .setAction(FIRE)
            .setData(Uri.parse("rain://reminder/$id"))
        if (text != null) intent.putExtra("text", text)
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
    fun show(context: Context, id: String, text: String) {
        if (!RoutineRunner.notesAllowed(context)) return
        val name = runCatching { (context.applicationContext as RainApp).core.assistantName() }.getOrDefault("RAIN")
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(text)
            .setSubText(name)
            .setCategory(NotificationCompat.CATEGORY_REMINDER)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setContentIntent(RoutineRunner.openApp(context))
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(id.hashCode(), note)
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
        val text = intent.getStringExtra("text") ?: return
        Reminders.show(context, id, text)
    }
}
