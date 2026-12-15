package saneai.rain

import android.os.SystemClock
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.FileInputStream
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.rain_core.BrowserCommand

/**
 * Times the assistant's browser on real public pages: from asking to open a
 * page to having its text, then a second read, and the memory the app and
 * its page process use. Numbers go to logcat under RAIN-SPEED. It never
 * fails on a slow or missing network; it only measures.
 */
@RunWith(AndroidJUnit4::class)
class BrowserSpeed {
    private val tag = "RAIN-SPEED"
    private val pages = listOf(
        "https://example.com/",
        "https://en.wikipedia.org/wiki/Monsoon",
        "https://news.ycombinator.com/",
        "https://www.bbc.com/news",
        "https://github.com/trending",
    )

    private fun memory(label: String) {
        val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
        val pfd = automation.executeShellCommand("dumpsys meminfo")
        val text = FileInputStream(pfd.fileDescriptor).bufferedReader().use { it.readText() }
        pfd.close()
        val section = text.substringAfter("Total PSS by process:", "").substringBefore("\n\n")
        section.lines()
            .filter { "in.saneai.rain" in it || "sandboxed_process" in it }
            .forEach { Log.i(tag, "MEM $label ${it.trim()}") }
    }

    private fun pass(label: String) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        for (address in pages) {
            val start = SystemClock.elapsedRealtime()
            val page = Browser.run(context, BrowserCommand.Open(address))
            val opened = SystemClock.elapsedRealtime() - start
            val again = SystemClock.elapsedRealtime()
            Browser.run(context, BrowserCommand.Read)
            val read = SystemClock.elapsedRealtime() - again
            Log.i(
                tag,
                "PAGE $label $address open-to-text ${opened}ms read ${read}ms text ${page.snapshot.length} chars" +
                    (page.error?.let { " error: $it" } ?: ""),
            )
        }
    }

    @Test
    fun pages() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        memory("start")
        // First visits, as Mira reads them: no pictures, fonts, video or ads.
        pass("lean-first")
        memory("lean")
        // Same pages again, warm: what a follow-up question costs.
        pass("lean-again")
        // For comparison: everything loads, as when the person watches.
        instrumentation.runOnMainSync { Browser.webView(context).clearCache(true) }
        Browser.showing.value = true
        Browser.watching(true)
        pass("full-first")
        memory("full")
        Browser.showing.value = false
        Browser.watching(false)
        Browser.close()
        Log.i(tag, "DONE")
    }
}
