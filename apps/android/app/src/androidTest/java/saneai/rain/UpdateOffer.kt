package saneai.rain

import android.util.Log
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/**
 * The version note on saneai.in becomes "Update available" with Install;
 * a note that isn't newer, or looks wrong, offers nothing; Later hides it.
 */
@RunWith(AndroidJUnit4::class)
class UpdateOffer {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val sum = "a".repeat(64)

    private fun note(code: Long, apk: String = "/download/rain-android.apk", sha: String = sum) =
        """{"version":"1.0.11-beta","code":$code,"apk":"$apk","sha256":"$sha","size":9725786}"""

    @Test
    fun aNewerVersionIsOfferedAndLaterHidesIt() {
        val newer = Updates.parse(note(171), current = 170)
        assertNotNull("A newer build wasn't offered", newer)
        assertEquals("1.0.11 Beta", newer!!.shown)
        assertNull("The same build was offered", Updates.parse(note(170), current = 170))
        assertNull("A download off the site was offered", Updates.parse(note(171, apk = "//evil.example/x.apk"), current = 170))
        assertNull("A bad checksum was offered", Updates.parse(note(171, sha = "nope"), current = 170))
        assertNull("Not a note at all", Updates.parse("<html>", current = 170))

        // The banner sits on the main screens, after setup.
        val app = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as RainApp
        compose.runOnUiThread { app.prefs.finishSetUp() }
        compose.waitUntil(20_000) {
            compose.onAllNodes(
                androidx.compose.ui.test.SemanticsMatcher.expectValue(
                    androidx.compose.ui.semantics.SemanticsProperties.Role, androidx.compose.ui.semantics.Role.Tab,
                ),
            ).fetchSemanticsNodes().isNotEmpty()
        }
        compose.runOnUiThread { Updates.later.value = false; Updates.offer.value = newer }
        compose.waitUntil(10_000) { compose.onAllNodesWithText("Update available").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithText("Install").assertExists()
        Log.i("RAIN-UPDATE", "banner shows")
        compose.onNodeWithText("Later").performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Update available").fetchSemanticsNodes().isEmpty() }
        compose.runOnUiThread { Updates.offer.value = null }
        Log.i("RAIN-UPDATE", "done")
    }
}
