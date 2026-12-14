package saneai.rain

import android.annotation.SuppressLint
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

/**
 * Always on: RAIN stays running in the background with a small, quiet
 * notification, so routines run when they are due instead of whenever
 * Android next lets the worker in.
 *
 * It does no work between routines. Each wake runs what is due, then sets
 * one alarm for the next routine and goes back to sleep, so it costs almost
 * nothing while nothing is due.
 */
class AlwaysOnService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        AlwaysOn.channel(this)
        ServiceCompat.startForeground(
            this,
            AlwaysOn.NOTE,
            note(),
            if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0,
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val app = application as RainApp
        if (intent?.action == AlwaysOn.TURN_OFF) {
            app.prefs.setAlwaysOn(false)
            AlwaysOn.stop(this)
            return START_NOT_STICKY
        }
        scope.launch { tick(app) }
        return START_STICKY
    }

    /** Run what is due, holding the phone awake only while it runs, then set the next alarm. */
    private suspend fun tick(app: RainApp) {
        val power = getSystemService(PowerManager::class.java)
        val awake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rain:routines")
        awake.acquire(10 * 60 * 1000L)
        try {
            RoutineRunner.runDue(app)
        } finally {
            if (awake.isHeld) awake.release()
        }
        AlwaysOn.wakeAt(this, RoutineRunner.nextDue(app))
    }

    private fun note(): Notification {
        val app = application as RainApp
        val name = runCatching { app.core.assistantName() }.getOrDefault("RAIN")
        val off = PendingIntent.getService(
            this, 1,
            Intent(this, AlwaysOnService::class.java).setAction(AlwaysOn.TURN_OFF),
            PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, AlwaysOn.CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle("$name is on")
            .setContentText("Routines run when they're due.")
            .setContentIntent(RoutineRunner.openApp(this))
            .addAction(0, "Turn off", off)
            .setOngoing(true)
            .setSilent(true)
            .setShowWhen(false)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .build()
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }
}

/** Starts Always on again after the phone restarts, if it was on. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val app = context.applicationContext as RainApp
        if (app.prefs.alwaysOn.value) AlwaysOn.start(context)
        // Alarms don't survive a restart; set the reminders' again.
        Reminders.sync(app)
    }
}

object AlwaysOn {
    const val CHANNEL = "always_on"
    const val NOTE = 7001
    const val TURN_OFF = "saneai.rain.ALWAYS_ON_OFF"
    private const val TICK = "saneai.rain.ALWAYS_ON_TICK"

    fun channel(context: Context) {
        val channel = NotificationChannel(CHANNEL, "Always on", NotificationManager.IMPORTANCE_MIN).apply {
            description = "The quiet note that shows while RAIN stays on in the background."
            setShowBadge(false)
        }
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    /** Start, or wake, the service. Android can refuse while the app is in the background; then the worker carries on. */
    fun start(context: Context) {
        runCatching {
            context.startForegroundService(Intent(context, AlwaysOnService::class.java).setAction(TICK))
        }
    }

    fun stop(context: Context) {
        context.getSystemService(AlarmManager::class.java).cancel(tickIntent(context))
        context.stopService(Intent(context, AlwaysOnService::class.java))
    }

    /**
     * One alarm for the next routine, or a check in 15 minutes with none,
     * in case one is added from elsewhere. It may fire in Android's doze.
     */
    @SuppressLint("MissingPermission") // exact only where the phone allows it
    fun wakeAt(context: Context, nextSeconds: Long?) {
        val nowMs = System.currentTimeMillis()
        val atMs = (nextSeconds?.times(1000) ?: (nowMs + 15 * 60_000L))
            .coerceIn(nowMs + 30_000L, nowMs + 15 * 60_000L)
        val alarms = context.getSystemService(AlarmManager::class.java)
        val exact = Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()
        if (exact) {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMs, tickIntent(context))
        } else {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, atMs, tickIntent(context))
        }
    }

    private fun tickIntent(context: Context): PendingIntent = PendingIntent.getForegroundService(
        context, 2,
        Intent(context, AlwaysOnService::class.java).setAction(TICK),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** True when the phone's battery saving leaves RAIN alone. */
    fun batteryFree(context: Context): Boolean =
        context.getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(context.packageName)

    /** The phone's own question: let RAIN keep running in the background? */
    @SuppressLint("BatteryLife") // the whole point of Always on, and only when the person turns it on
    fun askBattery(context: Context) {
        runCatching {
            context.startActivity(
                Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + context.packageName)),
            )
        }.onFailure {
            runCatching { context.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) }
        }
    }
}
