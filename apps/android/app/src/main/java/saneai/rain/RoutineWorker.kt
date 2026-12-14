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
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.rain_core.ReplyListener
import java.util.concurrent.TimeUnit

/**
 * Wakes about every 15 minutes (Android's shortest gap), runs the routines
 * whose time has come, and leaves a note for each answer.
 */
class RoutineWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val app = applicationContext as RainApp
        val core = app.core
        val now = System.currentTimeMillis() / 1000
        val name = runCatching { core.assistantName() }.getOrDefault("RAIN")
        for (routine in core.dueRoutines(now)) {
            runCatching {
                core.runRoutine(routine.id, Models.choice(app), Quiet, OnDeviceModel, AppTools.quiet(app))
            }.onSuccess { reply -> notify(name, routine.title, reply.text, routine.id.hashCode()) }
        }
        Result.success()
    }

    @SuppressLint("MissingPermission") // checked just below
    private fun notify(name: String, title: String, text: String, id: Int) {
        val context = applicationContext
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
            PackageManager.PERMISSION_GRANTED
        ) return
        val open = PendingIntent.getActivity(
            context, 0,
            Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setSubText(name)
            .setContentText(text.take(120))
            .setStyle(NotificationCompat.BigTextStyle().bigText(text.take(600)))
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
        NotificationManagerCompat.from(context).notify(id, note)
    }

    private object Quiet : ReplyListener {
        override fun onText(text: String): Boolean = true
    }

    companion object {
        const val CHANNEL = "routines"
        private const val WORK = "rain.routines"

        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<RoutineWorker>(15, TimeUnit.MINUTES).build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
