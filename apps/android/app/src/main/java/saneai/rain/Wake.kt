package saneai.rain

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import java.util.Calendar

/**
 * How RAIN gets time on the phone without staying on: nothing runs in the
 * background between jobs and no notification sits in the shade.
 *
 * - Reminders: one exact alarm each ([Reminders]).
 * - Routines, the morning brief and Mira's own reasons to write (a few
 *   minutes before an event, a meal, the evening before a trip): one exact
 *   alarm for whichever comes next. When it rings, Android starts the work ([RoutineWorker.now]),
 *   which runs what is due and sets the next alarm.
 * - Mira's heartbeat and anything missed: the 15-minute worker
 *   ([RoutineWorker.schedule]). When the phone is idle Android may hold it
 *   back a while, so a check-in can come a few minutes late.
 *
 * Alarms don't survive a restart or an app update, so [BootReceiver] sets
 * them again.
 */
object Wake {
    private const val RING = "saneai.rain.WAKE"

    /** Set the one alarm for the next routine or brief, or clear it with none. */
    @SuppressLint("MissingPermission") // exact only where the phone allows it
    fun arm(app: RainApp) {
        val alarms = app.getSystemService(AlarmManager::class.java)
        val next = next(app)
        if (next == null) {
            alarms.cancel(ring(app))
            return
        }
        val at = next.coerceAtLeast(System.currentTimeMillis() + 5_000L)
        if (Reminders.exactAllowed(app)) {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, ring(app))
        } else {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, ring(app))
        }
    }

    /** Milliseconds since 1970 of the next routine, morning brief, or reason for Mira to wake. */
    private fun next(app: RainApp): Long? {
        val routine = RoutineRunner.nextDue(app)?.times(1000)
        val brief = runCatching { app.core.nudgeSettings() }.getOrNull()
            ?.takeIf { it.briefEnabled }
            ?.let { nextClock(it.briefAt) }
        val mira = runCatching { app.core.nextWakeAt(Phone.today(app)) }.getOrNull()?.times(1000)
        return listOfNotNull(routine, brief, mira).minOrNull()
    }

    /** The next time the clock shows "HH:MM", today or tomorrow. */
    private fun nextClock(hhmm: String): Long? {
        val parts = hhmm.split(":")
        val h = parts.getOrNull(0)?.toIntOrNull() ?: return null
        val m = parts.getOrNull(1)?.toIntOrNull() ?: 0
        val at = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, h)
            set(Calendar.MINUTE, m)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        // A minute's grace: the brief's own check decides whether today's is done.
        if (at.timeInMillis < System.currentTimeMillis() - 60_000L) at.add(Calendar.DAY_OF_YEAR, 1)
        return at.timeInMillis
    }

    private fun ring(context: Context): PendingIntent = PendingIntent.getBroadcast(
        context, 3,
        Intent(context, WakeReceiver::class.java).setAction(RING),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** The old Always on note and its channel, from before this way of waking. */
    fun clearOld(context: Context) {
        context.getSystemService(NotificationManager::class.java).apply {
            cancel(7001)
            deleteNotificationChannel("always_on")
        }
    }
}

/** The alarm rang: hand the work to Android, which runs it and sets the next one. */
class WakeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        RoutineWorker.now(context)
    }
}

/** Sets the alarms again after the phone restarts or RAIN is updated. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val app = context.applicationContext as RainApp
        Reminders.sync(app)
        RoutineWorker.schedule(app)
        RoutineWorker.now(app)
        // Android forgets every place circle when the phone restarts.
        val done = goAsync()
        kotlin.concurrent.thread(name = "rain-fences") {
            try {
                Places.syncFences(app, force = true)
            } finally {
                done.finish()
            }
        }
    }
}
