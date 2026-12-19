package saneai.rain

import android.app.ActivityManager
import android.app.NotificationManager
import android.util.Log
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * While Mira writes a reply or plays something, RAIN keeps running with its
 * live pill; once nothing is left, the pill and the service go.
 */
@RunWith(AndroidJUnit4::class)
class WorkPill {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as RainApp

    private fun say(line: String) = Log.i("RAIN-WORK", line)

    @Suppress("DEPRECATION")
    private fun running(): Boolean = app.getSystemService(ActivityManager::class.java)
        .getRunningServices(50).any { it.service.className == WorkService::class.java.name && it.foreground }

    private fun shown(): Boolean = app.getSystemService(NotificationManager::class.java)
        .activeNotifications.any { it.id == Work.NOTE }

    private fun waitUntil(ms: Long, what: () -> Boolean): Boolean {
        val end = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < end) {
            if (what()) return true
            Thread.sleep(100)
        }
        return what()
    }

    @Test
    fun aReplyAndASongKeepRainRunningThenLetGo() {
        compose.runOnUiThread { Work.replyStarted(app) }
        assertTrue("No service while a reply is written", waitUntil(5_000) { running() })
        say("reply: running=${running()} pill=${shown()}")
        assertTrue("No pill while a reply is written", waitUntil(5_000) { shown() })

        // A song starts, the reply ends: the pill stays, now for the song.
        compose.runOnUiThread {
            Work.mediaChanged(app, "Kesariya")
            Work.replyEnded(app)
        }
        Thread.sleep(2_500)
        assertTrue("The song lost the service", running())
        val text = app.getSystemService(NotificationManager::class.java).activeNotifications
            .firstOrNull { it.id == Work.NOTE }?.notification?.extras?.getCharSequence("android.text")?.toString()
        say("song: running=${running()} text=$text")
        assertTrue("The pill doesn't name the song: $text", text == "Kesariya")

        // Nothing left: it all goes.
        compose.runOnUiThread { Work.mediaChanged(app, null) }
        assertTrue("The service stayed with nothing to do", waitUntil(6_000) { !running() })
        assertTrue("The pill stayed", waitUntil(3_000) { !shown() })
        say("done")
    }
}
