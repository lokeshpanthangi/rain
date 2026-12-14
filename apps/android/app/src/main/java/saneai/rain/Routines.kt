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
 * Both the 15-minute worker and Always on call this; the lock makes sure a
 * routine never runs twice at once.
 */
object RoutineRunner {
    const val CHANNEL = "routines"
    private val lock = Mutex()

    suspend fun runDue(app: RainApp) = lock.withLock {
        withContext(Dispatchers.IO) {
            app.syncClock()
            val core = app.core
            val now = System.currentTimeMillis() / 1000
            val name = runCatching { core.assistantName() }.getOrDefault("RAIN")
            for (routine in runCatching { core.dueRoutines(now) }.getOrDefault(emptyList())) {
                runCatching {
                    core.runRoutine(routine.id, Models.choice(app), Quiet, OnDeviceModel, AppTools.quiet(app))
                }.onSuccess { reply -> notify(app, name, routine.title, reply.text, routine.id.hashCode()) }
            }
        }
    }

    /** Seconds since 1970 when the next routine is due, or null with none on. */
    fun nextDue(app: RainApp): Long? =
        runCatching { app.core.routines().filter { it.enabled }.minOfOrNull { it.nextRunAt } }.getOrNull()

    @SuppressLint("MissingPermission") // checked just below
    private fun notify(context: Context, name: String, title: String, text: String, id: Int) {
        if (!notesAllowed(context)) return
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setSubText(name)
            .setContentText(text.take(120))
            .setStyle(NotificationCompat.BigTextStyle().bigText(text.take(600)))
            .setContentIntent(openApp(context))
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(id, note)
    }

    fun notesAllowed(context: Context): Boolean =
        Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    fun openApp(context: Context): PendingIntent = PendingIntent.getActivity(
        context, 0,
        Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
        PendingIntent.FLAG_IMMUTABLE,
    )

    private object Quiet : ReplyListener {
        override fun onText(text: String): Boolean = true
    }
}
