package saneai.rain

import android.content.Intent
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The assistant role from end to end, on the build that reads texts. The
 * script sends a real text to the emulator and gives or takes the role
 * between the two halves:
 *  - [holds]: RAIN is the assistant, so the text is read and the home
 *    button opens RAIN listening.
 *  - [lost]: the role is gone, so nothing is read, the Texts page says why,
 *    and the home-button intent no longer starts the mic.
 */
@RunWith(AndroidJUnit4::class)
class AssistantRole {
    private val app: RainApp
        get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as RainApp

    private fun say(line: String) = Log.i("RAIN-ROLE", line)

    private fun assist(start: Boolean): Boolean {
        Opens.listen.value = start
        Opens.target.value = null
        val intent = Intent(Intent.ACTION_ASSIST).setClass(app, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        ActivityScenario.launch<MainActivity>(intent).use {
            InstrumentationRegistry.getInstrumentation().waitForIdleSync()
            return Opens.listen.value
        }
    }

    @Test
    fun holds() {
        check(BuildConfig.READS_TEXTS) { "This is the build that doesn't read texts" }
        check(Phone.isDefaultAssistant(app)) { "RAIN isn't the phone's assistant" }
        say("PASS role held")
        app.prefs.setReadTexts(true)
        Phone.checkAssistantRole(app)
        check(Phone.textsAllowed(app)) { "Texts aren't allowed while RAIN is the assistant" }
        val texts = Phone.texts(app, 0, 50)
        say("texts read: ${texts.size}")
        check(texts.any { it.body.contains("Airtel") }) { "The test text wasn't read" }
        say("PASS texts read while assistant")
        check(assist(start = false)) { "The home button didn't open RAIN listening" }
        say("PASS home button opens RAIN listening")
    }

    @Test
    fun lost() {
        check(!Phone.isDefaultAssistant(app)) { "RAIN is still the assistant" }
        Phone.checkAssistantRole(app)
        check(!Phone.textsAllowed(app)) { "Texts are still allowed without the role" }
        check(Phone.texts(app, 0, 50).isEmpty()) { "Texts were read without the role" }
        say("PASS no texts without the role")
        check(app.prefs.textsStopped.value) { "The Texts page wouldn't say why it stopped" }
        say("PASS texts page explains the stop")
        check(!assist(start = true)) { "Another app's assist intent started the mic" }
        say("PASS assist intent from elsewhere doesn't listen")
    }
}
