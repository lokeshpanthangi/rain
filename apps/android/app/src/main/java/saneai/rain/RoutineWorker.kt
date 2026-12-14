package saneai.rain

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.util.concurrent.TimeUnit

/**
 * Wakes about every 15 minutes (Android's shortest gap) and runs the
 * routines whose time has come. With Always on, the service runs them on
 * time and this is the back-up.
 */
class RoutineWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        RoutineRunner.runDue(applicationContext as RainApp)
        return Result.success()
    }

    companion object {
        private const val WORK = "rain.routines"

        fun schedule(context: Context) {
            val request = PeriodicWorkRequestBuilder<RoutineWorker>(15, TimeUnit.MINUTES).build()
            WorkManager.getInstance(context)
                .enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}
