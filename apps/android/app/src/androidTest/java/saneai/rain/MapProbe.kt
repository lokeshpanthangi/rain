package saneai.rain

import android.graphics.Bitmap
import android.util.Log
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Opens the map five ways and says, from the screen's own pixels, which way shows streets. */
@RunWith(AndroidJUnit4::class)
class MapProbe {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()

    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    private fun say(line: String) = Log.i("RAIN-PROBE", line)

    @Test
    fun whichWayDraws() {
        val app = compose.activity.application as RainApp
        app.core.setSetting("map.router_url", "http://127.0.0.1:9")
        app.core.setSetting(
            "map.route",
            """{"start":[17.4401,78.3489],"stops":[""" +
                """{"name":"Cult Gym","what":"gym","lat":17.4452,"lon":78.3555,"task_id":null,"task_title":"Go to the gym"},""" +
                """{"name":"More Supermarket","what":"supermarket","lat":17.4483,"lon":78.3631,"task_id":null,"task_title":"Buy groceries"}],""" +
                """"end":[17.4370,78.3440],"end_name":"home","mode":"car",""" +
                """"line":[[17.4401,78.3489],[17.4452,78.3555],[17.4483,78.3631],[17.4370,78.3440]],""" +
                """"on_roads":true,"meters":3200,"minutes":10,"made_at":0}""",
        )
        val folder = File(compose.activity.filesDir, "shots").apply { mkdirs() }
        for (v in listOf(0, 14, 15, 16)) {
            Maps.probe = v
            Maps.drawn.value = ""
            Maps.open(app)
            compose.waitUntil(20_000) { compose.onAllNodesWithText("Start in Google Maps").fetchSemanticsNodes().isNotEmpty() }
            runCatching {
                compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") || Maps.drawn.value.startsWith("error") || Maps.drawn.value == "empty" }
            }
            Thread.sleep(3000)
            instrumentation.runOnMainSync { Maps.web?.get()?.evaluateJavascript("window.diag && diag()", null) }
            Thread.sleep(2500)
            val spot = IntArray(2)
            var w = 0
            var h = 0
            var info = ""
            instrumentation.runOnMainSync {
                val web = Maps.web?.get()
                if (web != null) {
                    web.getLocationOnScreen(spot)
                    w = web.width
                    h = web.height
                    info = "attached=${web.isAttachedToWindow} shown=${web.isShown} layer=${web.layerType} hw=${web.isHardwareAccelerated} alpha=${web.alpha} vis=${web.visibility}"
                }
            }
            val image: Bitmap? = instrumentation.uiAutomation.takeScreenshot()
            var colors = -1
            if (image != null && w > 0 && h > 0) {
                val set = HashSet<Int>()
                for (i in 0 until 40) for (j in 0 until 40) {
                    val x = (spot[0] + w * (i + 0.5) / 40).toInt().coerceIn(0, image.width - 1)
                    val y = (spot[1] + h * (j + 0.5) / 40).toInt().coerceIn(0, image.height - 1)
                    set.add(image.getPixel(x, y))
                }
                colors = set.size
                File(folder, "probe-v$v.png").outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
            }
            say("v=$v drawn='${Maps.drawn.value}' colors=$colors at=${spot.toList()} size=${w}x$h $info")
            Maps.showing.value = false
            Thread.sleep(2000)
        }
        // v=13: the same map page straight in the activity's window, no dialog.
        Maps.probe = 0
        Maps.drawn.value = ""
        var added: android.webkit.WebView? = null
        instrumentation.runOnMainSync {
            val root = compose.activity.window.decorView as android.view.ViewGroup
            added = saneai.rain.ui.mapWeb(compose.activity)
            root.addView(added, android.widget.FrameLayout.LayoutParams(900, 1200).apply { topMargin = 300; leftMargin = 60 })
        }
        runCatching { compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") || Maps.drawn.value.startsWith("error") } }
        Thread.sleep(3000)
        val spot = IntArray(2)
        instrumentation.runOnMainSync { added?.getLocationOnScreen(spot) }
        val image: Bitmap? = instrumentation.uiAutomation.takeScreenshot()
        val set = HashSet<Int>()
        if (image != null) for (i in 0 until 40) for (j in 0 until 40) {
            set.add(image.getPixel((spot[0] + 900 * (i + 0.5) / 40).toInt().coerceIn(0, image.width - 1), (spot[1] + 1200 * (j + 0.5) / 40).toInt().coerceIn(0, image.height - 1)))
        }
        image?.let { img -> File(folder, "probe-v13.png").outputStream().use { img.compress(Bitmap.CompressFormat.PNG, 100, it) } }
        say("v=13 drawn='${Maps.drawn.value}' colors=${set.size} at=${spot.toList()}")
    }
}
