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

@RunWith(AndroidJUnit4::class)
class MapProbe {
    @get:Rule
    val compose = createAndroidComposeRule<MainActivity>()
    private val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    @Test
    fun whichWayDraws() {
        val app = compose.activity.application as RainApp
        app.core.setSetting("map.router_url", "http://127.0.0.1:9")
        app.core.setSetting(
            "map.route",
            """{"start":[17.4401,78.3489],"stops":[""" +
                """{"name":"Cult Gym","what":"gym","lat":17.4452,"lon":78.3555,"task_id":null,"task_title":"Go to the gym"}],""" +
                """"end":[17.4370,78.3440],"end_name":"home","mode":"car",""" +
                """"line":[[17.4401,78.3489],[17.4452,78.3555],[17.4370,78.3440]],""" +
                """"on_roads":true,"meters":3200,"minutes":10,"made_at":0}""",
        )
        val folder = File(compose.activity.filesDir, "shots").apply { mkdirs() }
        Maps.hash = ""
        Maps.drawn.value = ""
        Maps.open(app)
        compose.waitUntil(20_000) { compose.onAllNodesWithText("Start in Google Maps").fetchSemanticsNodes().isNotEmpty() }
        runCatching { compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") || Maps.drawn.value.startsWith("error") } }
        Thread.sleep(4000)
        fun shot(step: String) {
            val spot = IntArray(2)
            var w = 0
            var hh = 0
            instrumentation.runOnMainSync { Maps.web?.get()?.let { it.getLocationOnScreen(spot); w = it.width; hh = it.height } }
            val image: Bitmap? = instrumentation.uiAutomation.takeScreenshot()
            val set = HashSet<Int>()
            if (image != null && w > 0) for (i in 0 until 40) for (j in 0 until 30) {
                set.add(image.getPixel((spot[0] + w * (i + 0.5) / 40).toInt().coerceIn(0, image.width - 1), (spot[1] + hh * 0.7 * (j + 0.5) / 30).toInt().coerceIn(0, image.height - 1)))
            }
            image?.let { img -> File(folder, "probe-$step.png").outputStream().use { img.compress(Bitmap.CompressFormat.PNG, 100, it) } }
            Log.i("RAIN-PROBE", "step=$step drawn='${Maps.drawn.value}' colors=${set.size}")
        }
        fun js(code: String) { instrumentation.runOnMainSync { Maps.web?.get()?.evaluateJavascript(code, null) }; Thread.sleep(3000) }
        fun view(f: (android.webkit.WebView) -> Unit) { instrumentation.runOnMainSync { Maps.web?.get()?.let(f) }; Thread.sleep(3000) }
        shot("0-first")
        js("map.triggerRepaint()"); shot("1-repaint")
        js("map.jumpTo({zoom: map.getZoom() + 0.01})"); shot("2-move")
        js("map.resize()"); shot("3-resize")
        js("document.getElementById('map').style.bottom = '1px'; map.resize()"); shot("4-boxsize")
        view { it.invalidate() }; shot("5-invalidate")
        view { it.setLayerType(android.view.View.LAYER_TYPE_HARDWARE, null) }; shot("6-hwlayer")
        view { it.setLayerType(android.view.View.LAYER_TYPE_NONE, null) }; shot("7-nolayer")
        view { it.visibility = android.view.View.INVISIBLE }; view { it.visibility = android.view.View.VISIBLE }; shot("8-hideshow")
        js("(function(){const c=map.getCanvas(); c.style.display='none'; c.offsetHeight; c.style.display='';})()"); shot("9-canvasshow")
        Maps.drawn.value = ""
        view { it.reload() }
        runCatching { compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") } }
        Thread.sleep(4000); shot("10-reload")
        Maps.showing.value = false
        Thread.sleep(2000)
        Maps.drawn.value = ""
        Maps.open(app)
        runCatching { compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") } }
        Thread.sleep(4000); shot("11-reopen")
    }
}
