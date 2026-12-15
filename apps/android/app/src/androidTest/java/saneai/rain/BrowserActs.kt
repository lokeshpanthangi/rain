package saneai.rain

import android.graphics.Bitmap
import android.graphics.Canvas
import android.util.Base64
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.rain_core.BrowserCommand
import uniffi.rain_core.BrowserPage

/**
 * Checks that the assistant's browser acts like a person on pages built the
 * hard way: a field that opens a search panel, suggestions that appear as
 * you type and must be picked, a drop-down, a calendar, a box that only
 * listens to real keys. Runs twice: with the app on screen (real taps and
 * keys) and with no screen (the page's own events). Then tries redBus for
 * real. Lines go to logcat under RAIN-ACTS; pictures to files/shots/acts.
 * It never fails the run: it reports.
 */
@RunWith(AndroidJUnit4::class)
class BrowserActs {
    private val tag = "RAIN-ACTS"
    private val context get() = InstrumentationRegistry.getInstrumentation().targetContext

    private val fixture = """
        <!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">
        <style>body{font:16px sans-serif;margin:0;padding:16px} .f{padding:14px;border:1px solid #888;margin:8px 0}
        #panel{display:none;position:fixed;inset:0;background:#fff;padding:16px} li{padding:12px;list-style:none}
        .day{display:inline-block;width:36px;padding:8px 0;text-align:center}</style></head><body>
        <div class="f" id="from"><span>From</span> <b id="fromval"></b></div>
        <div id="panel"><input id="q" placeholder="Search city" autocomplete="off"><ul id="list"></ul></div>
        <select id="cls"><option>Sleeper</option><option>Seater</option></select>
        <div class="f" id="when">Date <b id="dateval"></b></div>
        <div id="cal" style="display:none"><div class="day">23</div><div class="day">24</div><div class="day">25</div></div>
        <p>Strict box <input id="strict" placeholder="Only real keys"> <b id="strictval"></b></p>
        <script>
        var $ = function (i) { return document.getElementById(i); };
        $('from').addEventListener('click', function () { $('panel').style.display = 'block'; $('q').focus(); });
        $('q').addEventListener('input', function (e) {
          var v = e.target.value.toLowerCase(); var ul = $('list'); ul.innerHTML = '';
          setTimeout(function () {
            ['Hyderabad', 'Koraput', 'Hosur'].forEach(function (c) {
              if (v && c.toLowerCase().indexOf(v) === 0) {
                var li = document.createElement('li'); li.textContent = c;
                li.addEventListener('click', function () { $('fromval').textContent = c; $('panel').style.display = 'none'; });
                ul.appendChild(li);
              }
            });
          }, 150);
        });
        $('when').addEventListener('click', function () { $('cal').style.display = 'block'; });
        Array.prototype.forEach.call(document.querySelectorAll('.day'), function (d) {
          d.addEventListener('click', function () { $('dateval').textContent = d.textContent + ' Dec'; $('cal').style.display = 'none'; });
        });
        var real = 0, fake = 0;
        $('strict').addEventListener('keydown', function (e) { if (e.isTrusted) real++; else fake++; $('strictval').textContent = 'real ' + real + ' fake ' + fake; });
        </script></body></html>
    """.trimIndent()

    private fun log(line: String) = Log.i(tag, line)

    private fun ref(page: BrowserPage, pattern: Regex): String? =
        page.snapshot.lines().firstNotNullOfOrNull { pattern.find(it)?.groupValues?.get(1) }

    private fun check(mode: String, name: String, ok: Boolean, page: BrowserPage) {
        log("${if (ok) "PASS" else "FAIL"} $mode $name" + (page.error?.let { " error: $it" } ?: ""))
        if (!ok) log("PAGE $mode $name\n" + page.snapshot.take(1500))
    }

    private fun shot(name: String) {
        val dir = File(context.filesDir, "shots/acts").apply { mkdirs() }
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            val web = Browser.webView(context)
            if (web.width <= 0 || web.height <= 0) return@runOnMainSync
            val b = Bitmap.createBitmap(web.width, web.height, Bitmap.Config.ARGB_8888)
            runCatching { web.draw(Canvas(b)) }
            File(dir, "$name.png").outputStream().use { b.compress(Bitmap.CompressFormat.PNG, 90, it) }
        }
    }

    private fun walkFixture(mode: String) {
        val url = "data:text/html;base64," + Base64.encodeToString(fixture.toByteArray(), Base64.NO_WRAP)
        log("STEP $mode open fixture")
        var page = Browser.run(context, BrowserCommand.Open(url))
        log("STEP $mode opened, ${page.snapshot.length} chars, error=${page.error}")
        val from = ref(page, Regex("""\[(e\d+) item[^\]]*\] From"""))
        check(mode, "from-listed", from != null, page)
        if (from == null) return
        page = Browser.run(context, BrowserCommand.Type(from, "Hyde", false))
        check(mode, "suggestions-show", page.snapshot.contains("Hyderabad"), page)
        page = Browser.run(context, BrowserCommand.Tap("text:Hyderabad"))
        check(mode, "suggestion-picked", page.snapshot.contains("From Hyderabad"), page)
        val cls = ref(page, Regex("""\[(e\d+) select"""))
        if (cls != null) page = Browser.run(context, BrowserCommand.Type(cls, "Seater", false))
        check(mode, "dropdown", page.snapshot.contains("= \"Seater\""), page)
        val date = ref(page, Regex("""\[(e\d+) item[^\]]*\] Date"""))
        if (date != null) {
            Browser.run(context, BrowserCommand.Tap(date))
            page = Browser.run(context, BrowserCommand.Tap("text:24"))
        }
        check(mode, "calendar", page.snapshot.contains("24 Dec"), page)
        val strict = ref(page, Regex("""\[(e\d+) textbox[^\]]*\] Only real keys"""))
        if (strict != null) page = Browser.run(context, BrowserCommand.Type(strict, "abc", false))
        val keys = Regex("""real \d+ fake \d+""").find(page.snapshot)?.value ?: "none"
        log("KEYS $mode $keys")
        check(mode, "strict-box-filled", page.snapshot.contains("= \"abc\""), page)
        shot("fixture-$mode")
    }

    private fun redBus(mode: String) {
        var page = Browser.run(context, BrowserCommand.Open("https://www.redbus.in/"))
        log("REDBUS $mode open ${page.url} error=${page.error} chars=${page.snapshot.length}")
        log("REDBUS $mode SNAP\n" + page.snapshot.take(3500))
        shot("redbus-$mode-open")
        for ((field, city) in listOf("From" to "Hyderabad", "To" to "Koraput")) {
            val box = ref(page, Regex("""\[(e\d+) (?:textbox|item|button)[^\]]*\][^\n]*\b$field\b"""))
            log("REDBUS $mode $field ref=$box")
            if (box == null) continue
            page = Browser.run(context, BrowserCommand.Type(box, city, false))
            log("REDBUS $mode typed $city error=${page.error}")
            log("REDBUS $mode AFTER-TYPE\n" + page.snapshot.lines().filter { city.take(4).lowercase() in it.lowercase() || "focused" in it }.take(12).joinToString("\n"))
            shot("redbus-$mode-$field-typed")
            page = Browser.run(context, BrowserCommand.Tap("text:$city"))
            log("REDBUS $mode picked $city error=${page.error}")
            log("REDBUS $mode AFTER-PICK\n" + page.snapshot.take(1200))
            shot("redbus-$mode-$field-picked")
        }
    }

    @Test
    fun acts() {
        // With the app on screen: the page is parked in its window and takes real taps and keys.
        log("STEP start")
        ActivityScenario.launch(MainActivity::class.java).use {
            log("STEP app on screen")
            Thread.sleep(2_000)
            runCatching { walkFixture("screen") }.onFailure { log("FAIL screen crashed ${it.stackTraceToString().take(800)}") }
            Browser.close()
            Thread.sleep(500)
        }
        // With no screen: the page's own events only.
        Thread.sleep(1_000)
        log("STEP no screen")
        runCatching { walkFixture("noscreen") }.onFailure { log("FAIL noscreen crashed ${it.stackTraceToString().take(800)}") }
        Browser.close()
        // Last, a real site, which is the slowest part.
        ActivityScenario.launch(MainActivity::class.java).use {
            log("STEP redbus")
            Thread.sleep(2_000)
            runCatching { redBus("screen") }.onFailure { log("FAIL redbus-screen crashed ${it.stackTraceToString().take(800)}") }
            Browser.close()
            Thread.sleep(500)
        }
        log("DONE")
    }
}
