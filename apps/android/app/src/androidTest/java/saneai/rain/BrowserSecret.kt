package saneai.rain

import android.util.Base64
import android.util.Log
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.rain_core.BrowserCommand
import uniffi.rain_core.BrowserPage

/**
 * A sign-in code typed in RAIN's own box goes into the page: one code box,
 * then six one-digit boxes. Mira's steps run off the main thread, as they do
 * in a reply; this once crashed the reply with "Something went wrong".
 */
@RunWith(AndroidJUnit4::class)
class BrowserSecret {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private val context get() = instrumentation.targetContext

    private fun say(line: String) = Log.i("RAIN-SECRET", line)

    private fun page(boxes: String) = "data:text/html;base64," + Base64.encodeToString(
        ("<!doctype html><html><head><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"></head>" +
            "<body style=\"font:18px sans-serif;padding:16px\"><h1>Verify your number</h1>$boxes" +
            "<button>Verify</button></body></html>").toByteArray(),
        Base64.NO_WRAP,
    )

    private fun js(script: String): String {
        val done = CountDownLatch(1)
        var out = ""
        instrumentation.runOnMainSync {
            Browser.webView(context).evaluateJavascript(script) { out = it.orEmpty(); done.countDown() }
        }
        done.await(5, TimeUnit.SECONDS)
        return out.trim('"')
    }

    /** Asks for the code the way a reply does, types it in RAIN's box, and returns the step's page. */
    private fun fill(boxes: String, box: Regex, code: String): BrowserPage {
        val opened = Browser.run(context, BrowserCommand.Open(page(boxes)))
        assertNull("opening the page: ${opened.error}", opened.error)
        val ref = opened.snapshot.lines().firstNotNullOfOrNull { box.find(it)?.groupValues?.get(1) }
        say("ref $ref in\n" + opened.snapshot.take(800))
        assertTrue("the code box is listed", ref != null)
        var result: BrowserPage? = null
        var crash: Throwable? = null
        val step = Thread {
            try {
                result = Browser.run(context, BrowserCommand.Secret(ref!!, "code", "example.com"))
            } catch (e: Throwable) {
                crash = e
            }
        }.apply { name = "reply"; start() }
        compose.waitUntil(10_000) { Browser.secretAsk.value != null || !step.isAlive }
        assertNull("the step crashed: $crash", crash)
        assertTrue("RAIN's code box opened", Browser.secretAsk.value != null)
        compose.onNodeWithContentDescription("Sign-in code").performTextInput(code)
        compose.onNodeWithText("Fill in the code").performClick()
        step.join(30_000)
        assertNull("the step crashed: $crash", crash)
        val got = result
        assertTrue("the step ended", got != null)
        say("error ${got!!.error}")
        return got
    }

    @Test
    fun codeGoesIntoThePage() {
        var got = fill(
            "<input id=\"otp\" autocomplete=\"one-time-code\" inputmode=\"numeric\" placeholder=\"Enter OTP\">",
            Regex("""\[(e\d+) textbox[^\]]*\][^\n]*OTP"""),
            "482913",
        )
        assertNull("one box: ${got.error}", got.error)
        assertEquals("482913", js("document.getElementById('otp').value"))

        got = fill(
            (1..6).joinToString("") { "<input class=\"d\" maxlength=\"1\" inputmode=\"numeric\" aria-label=\"Digit $it\" style=\"width:32px\">" },
            Regex("""\[(e\d+) textbox[^\]]*\][^\n]*Digit 1\b"""),
            "905117",
        )
        assertNull("six boxes: ${got.error}", got.error)
        assertEquals("905117", js("Array.prototype.map.call(document.querySelectorAll('.d'), function (b) { return b.value; }).join('')"))
        say("PASS")
    }
}
