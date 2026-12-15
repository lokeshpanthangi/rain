package saneai.rain

import android.app.Activity
import android.content.Intent
import androidx.test.platform.app.InstrumentationRegistry

/**
 * Open RAIN on screen for [body], then close it. ActivityScenario waits for
 * the main thread to go idle, and RAIN's moving marks never let it, so the
 * walk hung for minutes. This only waits for the screen to appear.
 */
internal fun <T> withRainOpen(intent: Intent? = null, body: (Activity) -> T): T {
    val ins = InstrumentationRegistry.getInstrumentation()
    val context = ins.targetContext
    val monitor = ins.addMonitor(MainActivity::class.java.name, null, false)
    val start = (intent ?: Intent(context, MainActivity::class.java)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(start)
    val activity = try {
        monitor.waitForActivityWithTimeout(20_000) ?: error("RAIN didn't open")
    } finally {
        ins.removeMonitor(monitor)
    }
    Thread.sleep(1_500)
    try {
        return body(activity)
    } finally {
        ins.runOnMainSync { activity.finish() }
        Thread.sleep(1_500)
    }
}
