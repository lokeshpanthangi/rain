package saneai.rain

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.content.ContextCompat
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/**
 * What Mira is doing right now with RAIN maybe closed: replies being written
 * and a song or video playing in her browser. While any of it goes on, a
 * small service keeps RAIN running and shows it as a live pill at the top of
 * the phone (Android 16 Live Updates; an ongoing note with a bar elsewhere).
 * When it all ends the service stops, so RAIN costs nothing when idle.
 */
object Work {
    /** The live pill: what Mira is doing now. */
    const val CHANNEL = "rain.working"

    /** A reply finished while RAIN was closed. */
    const val DONE_CHANNEL = "rain.replies"

    const val NOTE = 7600

    /** Replies being written now, in every chat. */
    val replies = MutableStateFlow(0)

    /** What plays in Mira's browser, by its title; null when nothing plays. */
    val playing = MutableStateFlow<String?>(null)

    fun channel(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Working now", NotificationManager.IMPORTANCE_DEFAULT).apply {
                description = "A live pill at the top of the phone while the assistant works or plays something for you."
                setSound(null, null)
                enableVibration(false)
                setShowBadge(false)
            },
        )
        manager.createNotificationChannel(
            NotificationChannel(DONE_CHANNEL, "Replies", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = "An answer that finished while RAIN was closed." },
        )
    }

    fun replyStarted(app: RainApp) {
        replies.value = replies.value + 1
        keep(app)
    }

    fun replyEnded(app: RainApp) {
        replies.value = (replies.value - 1).coerceAtLeast(0)
    }

    fun mediaChanged(app: RainApp, title: String?) {
        playing.value = title
        if (title != null) keep(app)
    }

    /** Starts the service if it isn't running; it stops itself once nothing is left. */
    private fun keep(app: RainApp) {
        runCatching { ContextCompat.startForegroundService(app, Intent(app, WorkService::class.java)) }
    }

    /** A reply ended with RAIN closed: its first words, as a note that opens the chat. */
    fun replied(app: RainApp, conversationId: String, text: String) {
        if (Jobs.visible || text.isBlank()) return
        val name = runCatching { app.core.assistantName() }.getOrDefault("Mira")
        RoutineRunner.notify(
            app, DONE_CHANNEL, "RAIN", name, text,
            id = 7700 + (conversationId.hashCode() and 0x3ff), open = "chat:$conversationId",
        )
    }

    /** The pill: one line on what's going on, and the bar that moves while Mira works. */
    fun note(context: Context, working: Int, doing: String?, asking: Boolean, playing: String?): Notification {
        val name = runCatching { (context.applicationContext as RainApp).core.assistantName() }.getOrDefault("Mira")
        val (title, text, chip) = when {
            asking -> Triple("$name needs your yes", "Open RAIN to answer", "Your yes")
            working > 0 -> Triple("$name is working on it", doing ?: "Thinking", "Working")
            else -> Triple("Playing", playing.orEmpty().ifBlank { "In $name's browser" }, "Playing")
        }
        val b = Notification.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK) // charcoal, not the phone's own (often blue) tint
            .setContentTitle(title)
            .setContentText(text)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            .setCategory(if (playing != null && working == 0) Notification.CATEGORY_TRANSPORT else Notification.CATEGORY_PROGRESS)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setContentIntent(RoutineRunner.openApp(context, null, 7601))
        RoutineRunner.face(context)?.let { b.setLargeIcon(it) }
        // Shown at once: Android otherwise holds a new service's note back for ten seconds.
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        if (playing != null) {
            val pause = PendingIntent.getBroadcast(
                context, 7602,
                Intent(context, WorkPause::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            b.addAction(Notification.Action.Builder(null as android.graphics.drawable.Icon?, "Pause", pause).build())
        }
        val moving = working > 0 && !asking
        if (Build.VERSION.SDK_INT >= 36) {
            // A Live Update: the phone shows it as a pill at the top.
            if (moving) b.setStyle(Notification.ProgressStyle().setProgressIndeterminate(true))
            b.setShortCriticalText(chip)
            // Asks the phone to promote it (Notification.EXTRA_REQUEST_PROMOTED_ONGOING).
            b.addExtras(android.os.Bundle().apply { putBoolean("android.requestPromotedOngoing", true) })
        } else if (moving) {
            b.setProgress(0, 0, true)
        }
        return b.build()
    }
}

/**
 * Keeps RAIN running while Mira works or plays with the app closed, and keeps
 * its pill up to date. Started by [Work]; stops itself when nothing is left.
 */
class WorkService : Service() {
    private val scope = MainScope()
    private var watching = false
    private var types = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        show(Work.note(this, Work.replies.value, AppTools.doing.value, AppTools.asking.value != null, Work.playing.value))
        if (!watching) {
            watching = true
            scope.launch {
                combine(Work.replies, Work.playing, AppTools.doing, AppTools.asking) { r, p, d, a -> Quad(r, p, d, a != null) }
                    .collectLatest { (r, p, d, a) ->
                        if (r == 0 && p == null) {
                            // A short gap between replies or tracks keeps the same pill.
                            delay(1_500)
                            stop()
                        } else {
                            show(Work.note(this@WorkService, r, d, a, p))
                        }
                    }
            }
        }
        return START_NOT_STICKY
    }

    private data class Quad(val r: Int, val p: String?, val d: String?, val a: Boolean)

    private fun show(note: Notification) {
        val want = if (Build.VERSION.SDK_INT >= 29) {
            var t = 0
            if (Work.replies.value > 0 || Work.playing.value == null) t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            if (Work.playing.value != null) t = t or ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            t
        } else 0
        runCatching {
            if (Build.VERSION.SDK_INT >= 29) {
                if (want != types) {
                    startForeground(Work.NOTE, note, want)
                    types = want
                } else {
                    getSystemService(android.app.NotificationManager::class.java).notify(Work.NOTE, note)
                }
            } else {
                startForeground(Work.NOTE, note)
            }
        }.onFailure { stop() }
    }

    private fun stop() {
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        stopSelf()
    }

    /** Android ends long data work after some hours a day: let go cleanly. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        stop()
    }

    override fun onDestroy() {
        scope.cancel()
        watching = false
        super.onDestroy()
    }
}

/** Pause on the pill: stops what plays in Mira's browser. */
class WorkPause : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        Browser.pauseMedia()
    }
}
