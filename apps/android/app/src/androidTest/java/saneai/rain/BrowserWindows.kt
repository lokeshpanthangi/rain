package saneai.rain

import android.util.Base64
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.rain_core.BrowserCommand

/**
 * Book buttons that open the next step as a new window: window.open from a
 * tap, and links with target=_blank. Both must open in the assistant's page.
 * A window a page opens on its own, with no tap (a pop-up ad), must not.
 * Checked with the app on screen and with no screen.
 */
@RunWith(AndroidJUnit4::class)
class BrowserWindows {
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    private fun page(body: String) =
        "data:text/html;base64," + Base64.encodeToString(
            ("<!doctype html><html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">" +
                "<style>body{font:16px sans-serif;padding:16px} button,a{display:block;padding:14px;margin:12px 0}</style>" +
                "</head><body>$body</body></html>").toByteArray(),
            Base64.NO_WRAP,
        )

    private val showtimes = page(
        """
        <h1>Showtimes</h1>
        <button id="b" onclick="window.open('https://example.com/?seats=1405', '_blank')">Book 02:05 PM</button>
        <a href="https://example.org/" target="_blank">Seat map 02:10 PM</a>
        """.trimIndent(),
    )

    private val popUpAd = page(
        """
        <h1>Quiet page</h1>
        <script>setTimeout(function () { window.open('https://example.net/', '_blank'); }, 6000);</script>
        """.trimIndent(),
    )

    private fun walk(mode: String) {
        var shown = Browser.run(context, BrowserCommand.Open(showtimes))
        assertTrue("$mode: showtimes open, ${shown.error}", shown.snapshot.contains("Book 02:05 PM"))
        shown = Browser.run(context, BrowserCommand.Tap("text:Book 02:05 PM"))
        // The new window can take a moment over the network.
        repeat(10) {
            if (shown.url.startsWith("https://example.com/")) return@repeat
            Thread.sleep(1_000)
            shown = Browser.run(context, BrowserCommand.Read)
        }
        Log.i("RAIN-WINDOWS", "$mode window.open -> ${shown.url} ${shown.error}")
        assertTrue("$mode: window.open went to ${shown.url}", shown.url.startsWith("https://example.com/"))

        shown = Browser.run(context, BrowserCommand.Open(showtimes))
        shown = Browser.run(context, BrowserCommand.Tap("text:Seat map 02:10 PM"))
        Log.i("RAIN-WINDOWS", "$mode target=_blank -> ${shown.url} ${shown.error}")
        assertTrue("$mode: target=_blank went to ${shown.url}", shown.url.startsWith("https://example.org/"))

        // No tap for a while, then the page opens a window by itself.
        Thread.sleep(6_000)
        shown = Browser.run(context, BrowserCommand.Open(popUpAd))
        Thread.sleep(9_000)
        shown = Browser.run(context, BrowserCommand.Read)
        Log.i("RAIN-WINDOWS", "$mode pop-up -> ${shown.url}")
        assertFalse("$mode: a pop-up with no tap took the page to ${shown.url}", shown.url.contains("example.net"))
    }

    @Test
    fun newWindowsOpenInThePage() {
        withRainOpen {
            Thread.sleep(2_000)
            try {
                walk("screen")
            } finally {
                Browser.close()
            }
        }
        Thread.sleep(1_000)
        try {
            walk("noscreen")
        } finally {
            Browser.close()
        }
    }
}
