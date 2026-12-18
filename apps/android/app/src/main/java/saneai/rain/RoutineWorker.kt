package saneai.rain

import android.content.Context
import androidx.core.app.NotificationCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * Runs the routines, brief and check-in whose time has come, then sets the
 * next alarm. Started by that alarm ([now]) and about every 15 minutes
 * (Android's shortest gap) as the catch-all ([schedule]).
 */
class RoutineWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as RainApp
        RoutineRunner.runDue(app)
        Wake.arm(app)
        return Result.success()
    }

    /** Only Android 11 and older show this, and only while a job runs right after an alarm. */
    override suspend fun getForegroundInfo(): ForegroundInfo {
        val note = NotificationCompat.Builder(applicationContext, RoutineRunner.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setLargeIcon(RoutineRunner.face(applicationContext))
            .setContentTitle("Getting your scheduled task ready")
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .build()
        return ForegroundInfo(NOTE, note)
    }

    companion object {
        private const val WORK = "rain.routines"
        private const val NOW = "rain.now"
        private const val NOTE = 7002

        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<RoutineWorker>(15, TimeUnit.MINUTES).build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.KEEP, request)
        }

        /** Run now, as soon as Android allows, after any run already going: after an alarm, a restart, or a new routine. */
        fun now(context: Context) {
            val request = OneTimeWorkRequestBuilder<RoutineWorker>()
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork(NOW, ExistingWorkPolicy.APPEND_OR_REPLACE, request)
        }
    }
}
