package saneai.rain

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import uniffi.rain_core.RainCore

/** Opens the one RAIN database for the whole app and sets up routines. */
class RainApp : Application() {
    /** Everything RAIN keeps lives in this one file on the phone. */
    val core: RainCore by lazy { RainCore.open(filesDir.resolve("rain.db").absolutePath) }

    val keys: KeyStore by lazy { KeyStore(this) }

    val prefs: Prefs by lazy { Prefs(this) }

    /** The phone's own speech: listening for the mic, and reading replies aloud. */
    val voice: Voice by lazy { Voice(this) }

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(
            RoutineRunner.CHANNEL,
            getString(R.string.routines_channel),
            NotificationManager.IMPORTANCE_DEFAULT,
        ).apply { description = getString(R.string.routines_channel_about) }
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        RoutineWorker.schedule(this)
        AlwaysOn.channel(this)
        Reminders.channel(this)
        syncClock()
        Reminders.sync(this)
    }
}
