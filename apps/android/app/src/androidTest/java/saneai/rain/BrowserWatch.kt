package saneai.rain

import android.os.SystemClock
import android.util.Base64
import android.util.Log
import android.view.InputDevice
import android.view.MotionEvent
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.rain_core.BrowserCommand

/**
 * Opening the browser while Mira works in it shows the page to watch only:
 * the person's taps don't reach the page, Mira's do, and there is no Hand
 * back. Take control (bottom centre) gives the page to the person, and only
 * then Hand back shows at the top.
 */
@RunWith(AndroidJUnit4::class)
class BrowserWatch {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val context get() = instrumentation.targetContext

    // One big button over the whole page: any tap that reaches the page changes its address.
    private val page = "data:text/html;base64," + Base64.encodeToString(
        ("<!doctype html><html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"></head>" +
            "<body style=\"margin:0\"><button style=\"position:fixed;inset:0;width:100%;height:100%;font-size:24px\" " +
            "onclick=\"document.title='tapped'\">Tap me</button></body></html>").toByteArray(),
        Base64.NO_WRAP,
    )

    private fun say(line: String) = Log.i("RAIN-WATCH", line)

    /** Whether a tap reached the page: its button names the page "tapped". */
    private fun pageUrl(): String {
        val done = java.util.concurrent.CountDownLatch(1)
        var title = ""
        instrumentation.runOnMainSync {
            Browser.webView(context).evaluateJavascript("document.title") { title = it.orEmpty(); done.countDown() }
        }
        done.await(5, java.util.concurrent.TimeUnit.SECONDS)
        return title
    }

    private fun count(text: String) = compose.onAllNodesWithText(text).fetchSemanticsNodes().size

    /** A person's finger on the middle of the page, twice: straight at the page, and through the screen. */
    private fun personTaps() {
        instrumentation.runOnMainSync {
            val web = Browser.webView(context)
            val x = web.width / 2f
            val y = web.height / 2f
            val t = SystemClock.uptimeMillis()
            for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                val e = MotionEvent.obtain(t, SystemClock.uptimeMillis(), action, x, y, 0)
                e.source = InputDevice.SOURCE_TOUCHSCREEN
                web.dispatchTouchEvent(e)
                e.recycle()
            }
        }
        val spot = IntArray(2)
        var w = 0
        var h = 0
        instrumentation.runOnMainSync {
            val web = Browser.webView(context)
            web.getLocationOnScreen(spot)
            w = web.width
            h = web.height
        }
        val x = spot[0] + w / 2f
        val y = spot[1] + h / 2f
        val t = SystemClock.uptimeMillis()
        val down = MotionEvent.obtain(t, t, MotionEvent.ACTION_DOWN, x, y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
        instrumentation.sendPointerSync(down)
        down.recycle()
        val up = MotionEvent.obtain(t, SystemClock.uptimeMillis() + 60, MotionEvent.ACTION_UP, x, y, 0).apply { source = InputDevice.SOURCE_TOUCHSCREEN }
        instrumentation.sendPointerSync(up)
        up.recycle()
        Thread.sleep(800)
    }

    @Test
    fun theBrowserOpensToWatchUntilTakeControl() {
        try {
            // Mira opens the page, mid-run.
            var shown = Browser.run(context, BrowserCommand.Open(page))
            assertTrue("page open, ${shown.error}", shown.snapshot.contains("Tap me"))

            // The person opens the browser from the chat.
            instrumentation.runOnMainSync { Browser.openForPerson(compose.activity) }
            compose.waitUntil(10_000) { count("Take control") == 1 }
            assertFalse("opening the browser didn't take control", Browser.held.value)
            assertEquals("no Hand back while watching", 0, count("Hand back"))
            say("PASS opens to watch")

            // Their taps go nowhere.
            personTaps()
            assertFalse("a watching tap reached the page: ${pageUrl()}", pageUrl().contains("tapped"))
            assertFalse("a watching tap took control", Browser.held.value)
            assertEquals("no Hand back after a watching tap", 0, count("Hand back"))
            say("PASS person's taps don't reach the page")

            // Mira keeps working while they watch.
            shown = Browser.run(context, BrowserCommand.Tap("text:Tap me"))
            Thread.sleep(500)
            assertTrue("Mira's tap reached the page: ${pageUrl()} ${shown.error}", pageUrl().contains("tapped"))
            say("PASS Mira's taps still work while watching")

            // Take control: Hand back shows at the top, Take control goes.
            Browser.run(context, BrowserCommand.Open(page))
            compose.onNodeWithText("Take control").performClick()
            compose.waitUntil(10_000) { count("Hand back") == 1 }
            assertEquals("Take control gone once in control", 0, count("Take control"))
            assertTrue("control is the person's", Browser.held.value)
            personTaps()
            assertTrue("the person's tap reached the page: ${pageUrl()}", pageUrl().contains("tapped"))
            say("PASS Take control gives the page, Hand back shows")

            compose.onNodeWithText("Hand back").performClick()
            compose.waitUntil(10_000) { count("Hand back") == 0 && count("Take control") == 0 }
            assertFalse(Browser.held.value)
            say("PASS Hand back returns the page to Mira")
        } finally {
            instrumentation.runOnMainSync {
                Browser.held.value = false
                Browser.showing.value = false
            }
            Browser.close()
        }
        // Not needed by the test, but the sheet must be closed when done.
        compose.waitUntil(10_000) { count("Take control") == 0 }
    }
}
