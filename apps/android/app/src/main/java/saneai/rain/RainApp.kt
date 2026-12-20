package saneai.rain

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import uniffi.rain_core.RainCore

/** Opens the one RAIN database for the whole app and sets up routines. */
class RainApp : Application() {
    /** Everything RAIN keeps lives in this one file on the phone. */
    val core: RainCore by lazy {
        RainCore.open(filesDir.resolve("rain.db").absolutePath).also {
            // Downloaded models go where the download manager can write.
            it.setModelsDir(PhoneModels.dir(this).absolutePath)
        }
    }

    val keys: KeyStore by lazy { KeyStore(this) }

    val prefs: Prefs by lazy { Prefs(this) }

    /** The phone's own speech: listening for the mic, and reading replies aloud. */
    val voice: Voice by lazy { Voice(this).also { it.allowOnline = { prefs.speechOnline.value } } }

    /**
     * Work that outlives the screen: a reply keeps being written when RAIN
     * is closed, while [WorkService] keeps the app running.
     */
    val scope = kotlinx.coroutines.MainScope()

    /** The chat on screen, kept with the app so a closed and reopened RAIN finds its replies. */
    var chat: saneai.rain.ui.ChatController? = null

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(
            RoutineRunner.CHANNEL,
            getString(R.string.routines_channel),
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply { description = getString(R.string.routines_channel_about) }
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(channel)
        manager.createNotificationChannel(
            NotificationChannel(RoutineRunner.BRIEF_CHANNEL, "Morning brief", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = "What today holds, once a morning." },
        )
        manager.createNotificationChannel(
            NotificationChannel(RoutineRunner.CHECK_IN_CHANNEL, "Check-ins", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = "Messages the assistant starts on its own, outside your quiet hours." },
        )
        manager.createNotificationChannel(
            NotificationChannel(Places.CHANNEL, "Near a place", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = "When you pass a place a to-do needs, once a day at most, outside your quiet hours." },
        )
        Jobs.channel(this)
        Work.channel(this)
        Updates.channel(this)
        // Off the main thread, so RAIN opens as fast as before: a note after
        // an update, the twice-a-day check, and one look at the site now.
        if (Updates.available) {
            kotlin.concurrent.thread(name = "rain-update") {
                Updates.afterReplace(this)
                Updates.schedule(this)
                Updates.check(this)
            }
        }
        RoutineWorker.schedule(this)
        Rainmo.schedule(this)
        kotlin.concurrent.thread(name = "rain-jobs") { JobWorker.resume(this) }
        Wake.clearOld(this)
        Reminders.channel(this)
        syncClock()
        Reminders.sync(this)
        RoutineWorker.now(this)
    }
}
