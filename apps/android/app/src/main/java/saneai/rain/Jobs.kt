package saneai.rain

import android.annotation.SuppressLint
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.ForegroundInfo
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.OutOfQuotaPolicy
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext

/** What the screens hear about background jobs and the chats they report in. */
object Jobs {
    const val CHANNEL = "rain.jobs"

    /** Goes up when any job starts, moves on a step, or ends. */
    val tick = MutableStateFlow(0L)

    /** A chat got messages nobody waited on, like a job's report. */
    val chats = MutableSharedFlow<String>(extraBufferCapacity = 16)

    /** RAIN is on screen now, so a report needs no notification. */
    @Volatile var visible = false

    fun changed() {
        tick.value = tick.value + 1
    }

    fun channel(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Background work", NotificationManager.IMPORTANCE_LOW)
                .apply { description = "Longer work the assistant does while you keep chatting, and when it's done." },
        )
    }

    /** A job ended: tell the person, unless RAIN is open in front of them. */
    fun reported(app: RainApp, conversationId: String) {
        chats.tryEmit(conversationId)
        changed()
        if (visible) return
        val last = runCatching { app.core.messages(conversationId).lastOrNull() }.getOrNull() ?: return
        val name = runCatching { app.core.assistantName() }.getOrDefault("Mira")
        RoutineRunner.notify(
            app, CHANNEL, "RAIN", name, last.parts.firstOrNull() ?: last.text,
            id = 7400 + (conversationId.hashCode() and 0x3ff), open = "chat:$conversationId",
        )
    }

    /** A job waits for the person's yes while RAIN isn't open. */
    fun askingNote(app: RainApp) {
        if (visible) return
        if (!RoutineRunner.notesAllowed(app)) return
        val name = runCatching { app.core.assistantName() }.getOrDefault("Mira")
        val note = NotificationCompat.Builder(app, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("$name needs your yes")
            .setContentText("Open RAIN to answer. The work waits up to five minutes.")
            .setContentIntent(RoutineRunner.openApp(app, null, 7399))
            .setAutoCancel(true)
            .build()
        @SuppressLint("MissingPermission") // checked just above
        fun post() = NotificationManagerCompat.from(app).notify(7399, note)
        post()
    }
}

/**
 * Runs one background job to its end, as a foreground task with a quiet
 * notification and a Stop button, so Android lets it work while the
 * person does something else.
 */
class JobWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as RainApp
        val id = inputData.getString(ID) ?: return Result.failure()
        runCatching { setForeground(info(id)) }
        withContext(Dispatchers.IO) {
            runCatching { app.core.runJob(id, Models.choice(app), OnDeviceModel, AppTools(app, job = true)) }
        }
        Jobs.changed()
        return Result.success()
    }

    override suspend fun getForegroundInfo(): ForegroundInfo = info(inputData.getString(ID).orEmpty())

    private fun info(id: String): ForegroundInfo {
        val app = applicationContext as RainApp
        val job = runCatching { app.core.job(id) }.getOrNull()
        val goal = job?.goal ?: "Background work"
        val name = runCatching { app.core.assistantName() }.getOrDefault("Mira")
        val stop = PendingIntent.getBroadcast(
            app, id.hashCode(),
            Intent(app, JobStop::class.java).putExtra(ID, id),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val note = NotificationCompat.Builder(app, Jobs.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("$name is working on it")
            .setContentText(goal)
            .setOngoing(true)
            .setSilent(true)
            .setContentIntent(RoutineRunner.openApp(app, job?.let { "chat:${it.conversationId}" }, 7300))
            .addAction(0, "Stop", stop)
            .build()
        val n = NOTE + (id.hashCode() and 0xff)
        return if (Build.VERSION.SDK_INT >= 29) {
            ForegroundInfo(n, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(n, note)
        }
    }

    companion object {
        const val ID = "job"
        private const val NOTE = 7100

        fun start(context: Context, id: String) {
            val request = OneTimeWorkRequestBuilder<JobWorker>()
                .setInputData(workDataOf(ID to id))
                .setExpedited(OutOfQuotaPolicy.RUN_AS_NON_EXPEDITED_WORK_REQUEST)
                .addTag("rain.job")
                .build()
            WorkManager.getInstance(context).enqueueUniqueWork("rain.job.$id", ExistingWorkPolicy.KEEP, request)
            Jobs.changed()
        }

        /** Jobs that were running when the app or phone closed: start them again. */
        fun resume(app: RainApp) {
            runCatching { app.core.jobsToResume() }.getOrDefault(emptyList()).forEach { start(app, it) }
        }
    }
}

/** The Stop button on a job's notification. */
class JobStop : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getStringExtra(JobWorker.ID) ?: return
        val app = context.applicationContext as RainApp
        runCatching { app.core.stopJob(id) }
        Jobs.changed()
    }
}

/**
 * RAINMO, RAIN's memory optimization: a quiet pass that reads the chats
 * since the last one and tidies memory. Runs on the schedule set in
 * Settings; every 5 minutes runs only while RAIN is open, since Android
 * wakes background work at most every 15.
 */
class RainmoWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext as RainApp
        Rainmo.pass(app)
        return Result.success()
    }
}

object Rainmo {
    private const val WORK = "rain.rainmo"

    /** The last pass's changes, for Settings. */
    val last = MutableStateFlow<List<String>>(emptyList())

    /** Run passes until nothing waits, three at most. */
    suspend fun pass(app: RainApp) = withContext(Dispatchers.IO) {
        repeat(3) {
            val report = runCatching { app.core.rainmoPass(Models.choice(app), OnDeviceModel) }.getOrNull() ?: return@withContext
            if (report.ran && report.changes.isNotEmpty()) last.value = report.changes
            if (!report.ran || !report.more) return@withContext
        }
    }

    /** Set the background pass from Settings: off, or every 15 minutes or more. */
    fun schedule(context: Context) {
        val app = context.applicationContext as RainApp
        val settings = runCatching { app.core.rainmoSettings() }.getOrNull() ?: return
        val work = WorkManager.getInstance(context)
        if (settings.everyMinutes == 0u) {
            work.cancelUniqueWork(WORK)
            return
        }
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(if (settings.wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
            .setRequiresCharging(settings.chargingOnly)
            .build()
        val minutes = maxOf(15L, settings.everyMinutes.toLong())
        val request = PeriodicWorkRequestBuilder<RainmoWorker>(minutes, TimeUnit.MINUTES)
            .setConstraints(constraints)
            .build()
        work.enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    /** Minutes between passes while RAIN is open; 0 is off. */
    fun everyMinutes(app: RainApp): Int =
        runCatching { app.core.rainmoSettings().everyMinutes.toInt() }.getOrDefault(0)
}

