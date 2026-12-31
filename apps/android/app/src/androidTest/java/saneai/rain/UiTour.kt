package saneai.rain

import android.Manifest
import android.graphics.Bitmap
import android.os.Build
import android.util.Log
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasScrollToNodeAction
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.click
import androidx.compose.ui.test.swipeLeft
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onLast
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.printToString
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import java.io.File

/**
 * Walks the whole app the way a person would, from the first screen to every
 * page, with a real (fake) model answering: setup with a name and a model,
 * the four suggestions, a streamed Markdown reply, a reminder and a routine
 * set from chat (the routine asks first), the drawer, Routines, Memory,
 * Connections, Settings with the Light and Dark switch, and the mic.
 *
 * Each step takes a screenshot into the app's files/shots folder, which CI
 * pulls out. A failed step is recorded and the walk goes on, so one problem
 * doesn't hide the rest; the test fails at the end if any step did.
 *
 * Run it on a freshly cleared app: CI clears the app's data before each run.
 */
@RunWith(AndroidJUnit4::class)
class UiTour {
    private val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val rules: TestRule = RuleChain
        .outerRule(
            // Texts and the phone calendar ask the phone only when turned on;
            // granting here keeps the system dialog out of the walk.
            // The saneai.in build doesn't declare texts, so only the full build asks for them.
            GrantPermissionRule.grant(
                *buildList {
                    if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS)
                    if (BuildConfig.READS_TEXTS) add(Manifest.permission.READ_SMS)
                    add(Manifest.permission.READ_CALENDAR)
                }.toTypedArray(),
            ),
        )
        .around(compose)

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val run = InstrumentationRegistry.getArguments().getString("shots") ?: "a"
    private val folder = File(instrumentation.targetContext.filesDir, "shots").apply { mkdirs() }
    private val log = StringBuilder()
    private val failures = mutableListOf<String>()
    private var count = 0
    private val model = FakeModel()

    @After
    fun closeModel() = model.close()

    private fun settle() {
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(900)
        compose.waitForIdle()
    }

    private fun shot(name: String) {
        // The test clock runs ahead of the screen on a slow emulator; give
        // the display time to draw the frame the test is already on.
        compose.waitForIdle()
        Thread.sleep(700)
        val image: Bitmap = instrumentation.uiAutomation.takeScreenshot() ?: return
        count += 1
        File(folder, "$run-%02d-$name.png".format(count)).outputStream().use {
            image.compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    private fun keyboardUp(): Boolean {
        var up = false
        compose.runOnUiThread {
            up = ViewCompat.getRootWindowInsets(compose.activity.window.decorView)
                ?.isVisible(WindowInsetsCompat.Type.ime()) == true
        }
        return up
    }

    /**
     * Puts the keyboard away, as a person does before tapping something it
     * covers. A tap that lands on the keyboard goes to another app, which a
     * test may not touch, so every step starts with the keyboard down.
     */
    private fun hideKeyboard() {
        if (!keyboardUp()) return
        compose.runOnUiThread {
            val window = compose.activity.window
            WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.ime())
        }
        compose.waitUntil(5_000) { !keyboardUp() }
        compose.waitForIdle()
    }

    /** One step of the walk: do it, settle, take its picture. A failure is noted, not fatal. */
    private fun step(name: String, block: () -> Unit) {
        Log.i("UiTour", "START $name")
        try {
            hideKeyboard()
            block()
            Log.i("UiTour", "DID $name")
            settle()
            shot(name)
            log.appendLine("PASS $name")
            Log.i("UiTour", "PASS $name")
        } catch (t: Throwable) {
            Log.i("UiTour", "FAIL $name", t)
            log.appendLine("FAIL $name: ${t.message?.lineSequence()?.firstOrNull()}")
            failures += "$name: ${t.message?.lineSequence()?.firstOrNull()}"
            runCatching { shot("FAIL-$name") }
            runCatching { dumpTree(name) }
        }
    }

    /** Writes what is on screen to the log, so a failed step can be read without its picture. */
    private fun dumpTree(name: String) {
        val roots = compose.onAllNodes(isRoot(), useUnmergedTree = false)
        val n = roots.fetchSemanticsNodes().size
        for (i in 0 until n) {
            roots[i].printToString(maxDepth = 40).lineSequence()
                .filter { "Text = " in it || "ContentDescription = " in it || "ScrollAxisRange" in it || "Selected" in it }
                .take(140)
                .forEach { Log.i("UiTour", "TREE $name $i |${it.trim()}") }
        }
    }

    private fun waitFor(text: String, substring: Boolean = false, seconds: Long = 15) {
        compose.waitUntil(seconds * 1000) {
            compose.onAllNodesWithText(text, substring = substring, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
        }
    }

    /**
     * Scrolls whichever list holds [text] until it is on screen. Lazy lists
     * only build the rows in view, so a row further down isn't in the tree
     * until its list is scrolled to it.
     */
    private fun reveal(text: String) {
        // A tap that changes the look rebuilds the screen; give the list a
        // few tries to settle before calling the row missing.
        var last: Throwable? = null
        repeat(5) {
            compose.waitForIdle()
            val done = runCatching { revealOnce(text) }
            if (done.isSuccess) return
            last = done.exceptionOrNull()
            Thread.sleep(600)
        }
        // Some rows never match a scroll-to-node search; scroll by hand as a
        // person would, the tallest list first, and look after each swipe.
        if (runCatching { swipeTo(text) }.getOrDefault(false)) return
        throw last ?: AssertionError("No list on screen holds \"$text\"")
    }

    /** Scrolls the list that holds a button named [desc] until the button sits above the search bar and tab bar. */
    private fun revealDesc(desc: String) {
        hideKeyboard()
        compose.waitForIdle()
        val lists = compose.onAllNodes(hasScrollToNodeAction())
        for (i in 0 until lists.fetchSemanticsNodes().size) {
            if (runCatching { lists[i].performScrollToNode(hasContentDescription(desc)) }.isSuccess) {
                compose.waitForIdle()
                val height = compose.activity.resources.displayMetrics.heightPixels.toFloat()
                val box = compose.onNodeWithContentDescription(desc).fetchSemanticsNode().boundsInRoot
                val past = box.bottom - height * 0.6f
                if (past > 0f) {
                    lists[i].performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, past) }
                    compose.waitForIdle()
                }
                return
            }
        }
        throw AssertionError("No list on screen holds a button named \"$desc\"")
    }

    /**
     * Steps through each list a screen at a time, looking after each step.
     * Uses the list's own scroll action, not a swipe, so a sheet is never
     * dragged closed by mistake.
     */
    private fun swipeTo(text: String): Boolean {
        val lists = compose.onAllNodes(hasScrollAction())
        val order = lists.fetchSemanticsNodes().withIndex()
            .sortedByDescending { it.value.boundsInRoot.height }
            .map { it.index to it.value.boundsInRoot.height }
        for ((i, h) in order) {
            if (h < 200f) continue
            repeat(2) { pass ->
                // Long pages (Settings grew with place nudges) take many
                // swipes on a big, low-density screen; stop at the end.
                var stuck = 0
                repeat(48) {
                    if (count(text) > 0 && onScreen(text)) return true
                    if (stuck >= 2) return@repeat
                    val by = if (pass == 0) h * 0.6f else -h * 0.6f
                    val before = runCatching { lists[i].fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange].value() }
                        .getOrNull()
                    runCatching { lists[i].performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, by) } }
                    compose.waitForIdle()
                    val after = runCatching { lists[i].fetchSemanticsNode().config[SemanticsProperties.VerticalScrollAxisRange].value() }
                        .getOrNull()
                    stuck = if (before != null && before == after) stuck + 1 else 0
                }
            }
        }
        return count(text) > 0 && onScreen(text)
    }

    /** Taps one of the Connections page's filters, scrolling the row to it first. */
    private fun shelf(label: String) {
        // Far down the page the filter row leaves the list; go back up first.
        if (compose.onAllNodesWithContentDescription("Show $label").fetchSemanticsNodes().isEmpty()) {
            compose.onNode(
                hasScrollToIndexAction() and hasAnyDescendant(hasContentDescription("Manage", substring = true))
            ).performScrollToIndex(0)
            compose.waitForIdle()
        }
        compose.onNodeWithContentDescription("Show $label").performScrollTo().performClick()
        compose.waitForIdle()
    }

    private fun onScreen(text: String): Boolean {
        val node = compose.onAllNodesWithText(text, useUnmergedTree = true).fetchSemanticsNodes().firstOrNull() ?: return false
        val height = compose.activity.resources.displayMetrics.heightPixels.toFloat()
        val box = node.boundsInRoot
        return box.height > 0f && box.top >= 0f && box.bottom <= height - 120f
    }

    private fun revealOnce(text: String) {
        val lists = compose.onAllNodes(hasScrollToNodeAction())
        val n = lists.fetchSemanticsNodes().size
        for (i in 0 until n) {
            val found = runCatching { lists[i].performScrollToNode(hasText(text)) }.isSuccess
            if (found) {
                waitFor(text)
                // A row "in view" can still sit under the floating tab bar;
                // scroll on until it clears it, as a person would.
                val floor = compose.onAllNodesWithContentDescription("Browser").fetchSemanticsNodes()
                    .minOfOrNull { it.boundsInRoot.top }
                if (floor != null) {
                    val row = bounds(this.text(text))
                    val past = row.bottom - (floor - 16f)
                    if (past > 0f) {
                        lists[i].performSemanticsAction(SemanticsActions.ScrollBy) { it(0f, past) }
                        compose.waitForIdle()
                    }
                }
                return
            }
        }
        throw AssertionError("No list on screen holds \"$text\"")
    }

    private fun text(text: String, substring: Boolean = false): SemanticsNodeInteraction =
        compose.onAllNodesWithText(text, substring = substring)[0]

    private fun bounds(node: SemanticsNodeInteraction): Rect = node.fetchSemanticsNode().boundsInRoot

    private fun overlaps(a: Rect, b: Rect) = a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom

    private fun count(text: String, substring: Boolean = false) =
        compose.onAllNodesWithText(text, substring = substring, useUnmergedTree = true).fetchSemanticsNodes().size

    /** A tab in the bottom bar, which shows an icon and reads out its name. */
    /** A bottom tab, once it is on screen: the tabs step aside while the keyboard is up. */
    private fun tab(label: String): SemanticsNodeInteraction {
        val matcher = hasContentDescription(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab)
        compose.waitUntil(10_000) { compose.onAllNodes(matcher).fetchSemanticsNodes().size == 1 }
        return compose.onNode(matcher)
    }

    private fun countDesc(desc: String) =
        compose.onAllNodesWithContentDescription(desc).fetchSemanticsNodes().size

    /** The Settings button on the right of the top bar. */
    private fun openSettings() {
        compose.onAllNodesWithContentDescription("Settings")[0].performClick()
    }

    /** A file Juno made, as the app would hand it to another app to open. */
    private fun opensMadeFile(name: String, mime: String) {
        val app = compose.activity.application as RainApp
        val file = app.core.listConversations().asSequence()
            .flatMap { app.core.messages(it.id).asSequence() }
            .flatMap { it.attachments.asSequence() }
            .firstOrNull { it.name == name } ?: throw AssertionError("$name isn't saved on a reply")
        check(file.mime == mime) { "$name is ${file.mime}" }
        val uri = androidx.core.content.FileProvider.getUriForFile(app, app.packageName + ".files", File(file.path))
        val bytes = app.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
        check(bytes.size > 100) { "$name is empty" }
        when (mime) {
            "image/png" -> check(bytes[1] == 'P'.code.toByte() && bytes[2] == 'N'.code.toByte()) { "$name isn't a PNG" }
            "application/pdf" -> check(String(bytes, 0, 5) == "%PDF-") { "$name isn't a PDF" }
        }
        println("UiTour $name opens: ${bytes.size} bytes")
    }

    private fun send(words: String) {
        compose.onNode(hasSetTextAction()).performTextInput(words)
        compose.onNodeWithContentDescription("Send").performClick()
    }

    @Test
    fun walkTheWholeApp() {
        step("welcome") {
            waitFor("Set up RAIN")
            text(saneai.rain.ui.shownVersion).assertIsDisplayed()
        }
        step("name") {
            text("Set up RAIN").performClick()
            waitFor("What would you like to call your assistant?")
            text("Juno").performClick()
        }
        step("brain") {
            text("Continue").performClick()
            waitFor("Pick a brain for Juno")
        }
        step("brain-own-server") {
            text("OpenAI-compatible").performScrollTo().performClick()
            compose.onNode(hasSetTextAction() and hasText("Address")).performScrollTo().performTextInput(model.address)
            compose.onNode(hasSetTextAction() and hasText("Model name")).performScrollTo().performTextInput("fake-model")
            text("Continue").performScrollTo()
        }
        step("voice") {
            text("Continue").performClick()
            waitFor("How Juno talks with you")
        }
        step("permissions") {
            text("Continue").performClick()
            waitFor("What Juno can use on this phone")
            text("Microphone").assertIsDisplayed()
            text("Location").performScrollTo().assertIsDisplayed()
            text("Assistant app").performScrollTo().assertIsDisplayed()
            text("Allow all").assertIsDisplayed()
        }
        step("connect-apps") {
            text("Skip").performClick()
            waitFor("Connect your apps")
            text("Start with Juno").assertIsDisplayed()
        }
        step("home-empty") {
            text("Start with Juno").performClick()
            waitFor("What should Juno do?")
            // All four suggestions can be reached, and none sits under the
            // message bar (with large text the welcome scrolls instead).
            val bar = bounds(compose.onNodeWithContentDescription("Speak"))
            listOf("Plan my day", "Draft a polite reply", "Remember that I'm vegetarian", "What's in the news today?").forEach {
                val chip = text(it)
                chip.performScrollTo()
                chip.assertIsDisplayed()
                check(bounds(chip).bottom <= bar.top) { "\"$it\" sits under the message bar" }
            }
        }
        step("suggestion-typing-in") {
            compose.mainClock.autoAdvance = false
            text("Plan my day").performClick()
            compose.mainClock.advanceTimeBy(48)
            shot("suggestion-mid-typing")
            compose.mainClock.autoAdvance = true
            compose.waitUntil(5000) { compose.onAllNodes(hasSetTextAction() and hasText("Plan my day")).fetchSemanticsNodes().isNotEmpty() }
        }
        step("reply-markdown") {
            compose.onNodeWithContentDescription("Send").performClick()
            waitFor("Your day", seconds = 30)
            waitFor("More at", substring = true, seconds = 30)
            compose.waitUntil(15_000) { compose.onAllNodesWithContentDescription("Speak").fetchSemanticsNodes().isNotEmpty() }
            check(count("Plan my day") == 1) { "My message shows ${count("Plan my day")} times" }
            check(!overlaps(bounds(text("Plan my day")), bounds(text("Your day")))) { "My bubble and the reply overlap" }
            check(count("Your day") == 1) { "The reply shows ${count("Your day")} times" }
        }
        step("reminder-from-chat") {
            send("Remind me tomorrow at 9 to call the bank")
            waitFor("to call the bank.", substring = true, seconds = 30)
            check(count("Remind me tomorrow at 9 to call the bank") == 1) { "My message is doubled" }
        }
        step("routine-asks-first") {
            send("Add a routine for the morning news")
            waitFor("Allow", seconds = 30)
        }
        step("routine-added") {
            text("Allow").performClick()
            waitFor("will run every day", substring = true, seconds = 30)
        }
        step("chat-read-back") {
            // Reading back up the chat tucks the tabs away; heading back down brings them.
            val list = compose.onNode(hasText("Your day"), useUnmergedTree = true)
            list.performTouchInput { swipeDown(durationMillis = 400) }
            compose.waitForIdle()
            println("UiTour read-back hid the tabs: ${countDesc("Browser") == 0}")
            compose.onAllNodes(hasText("call the bank", substring = true), useUnmergedTree = true).onFirst()
                .performTouchInput { swipeUp(durationMillis = 400) }
            compose.waitUntil(10_000) { countDesc("Browser") == 1 }
            // Icons only in the bottom bar: no tab names written out.
            check(count("Today") == 0 && count("Scheduled") == 0) { "The tabs show names" }
            // Nothing on the right of the top bar any more.
            check(countDesc("Connections") == 1 && countDesc("Settings") == 1) { "The top bar lost Connections or Settings" }
        }
        step("drawer") {
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("New space")
        }
        step("new-space") {
            compose.onAllNodes(hasText("New space") and hasAnyAncestor(hasContentDescription("Side menu")))[0].performClick()
            waitFor("What should Juno do?")
        }
        step("back-to-everything") {
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("Everything")
            text("Everything").performClick()
            waitFor("Your day")
        }
        step("drawer-swipe-closes") {
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("New space")
            compose.onNodeWithContentDescription("Side menu").performTouchInput { swipeLeft() }
            compose.waitUntil(5_000) { count("New space") == 0 }
        }
        step("drawer-tap-outside-closes") {
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("New space")
            compose.onNodeWithContentDescription("Close the side menu").performTouchInput { click(centerRight - androidx.compose.ui.geometry.Offset(40f, 0f)) }
            compose.waitUntil(5_000) { count("New space") == 0 }
            waitFor("Your day")
        }
        step("routines") {
            compose.waitUntil(10_000) { countDesc("Scheduled") > 0 }
            val routines = tab("Scheduled")
            compose.mainClock.autoAdvance = false
            routines.performClick()
            compose.mainClock.advanceTimeBy(140)
            shot("routines-mid-slide")
            compose.mainClock.autoAdvance = true
            waitFor("Add scheduled task")
            reveal("Call the bank")
        }
        step("routines-lower") {
            reveal("Morning news")
        }
        step("today") {
            tab("Today").performClick()
            waitFor("To do today")
        }
        step("today-calendar") {
            // The Today pill at the top opens a month that slides down.
            compose.onNodeWithContentDescription("Today, pick a day").performClick()
            val today = java.time.LocalDate.now()
            val tomorrow = today.plusDays(1)
            val other = if (tomorrow.month == today.month) tomorrow else today.minusDays(1)
            val full = java.time.format.DateTimeFormatter.ofPattern("EEEE, d MMMM", java.util.Locale.getDefault())
            compose.waitUntil(10_000) {
                compose.onAllNodesWithContentDescription(today.format(full) + ", today", substring = true)
                    .fetchSemanticsNodes().isNotEmpty()
            }
            shot("today-calendar-open")
            // Tapping a day closes the month and shows that day.
            compose.onAllNodesWithContentDescription(other.format(full), substring = true)[0].performClick()
            waitFor("Back to today")
            if (other == tomorrow) {
                waitFor("Tomorrow")
                // The reminder set in the chat for tomorrow at 9 is on tomorrow's list.
                waitFor("Call the bank", seconds = 20)
            } else {
                waitFor("Yesterday")
            }
            check(count("To do today") == 0) { "Still showing today" }
            // The pill names the day shown.
            waitFor(saneai.rain.ui.shortDay(other))
        }
        step("today-back") {
            // Today in the month goes back to today.
            compose.onNodeWithContentDescription("pick a day", substring = true).performClick()
            val full = java.time.format.DateTimeFormatter.ofPattern("EEEE, d MMMM", java.util.Locale.getDefault())
            val todayCell = java.time.LocalDate.now().format(full) + ", today"
            compose.waitUntil(10_000) {
                compose.onAllNodesWithContentDescription(todayCell, substring = true).fetchSemanticsNodes().isNotEmpty()
            }
            compose.onAllNodesWithContentDescription(todayCell, substring = true)[0].performClick()
            waitFor("To do today")
            compose.waitUntil(10_000) { compose.onAllNodesWithContentDescription("Today, pick a day").fetchSemanticsNodes().isNotEmpty() }
            // Back closes the month without changing the day.
            compose.onNodeWithContentDescription("Today, pick a day").performClick()
            compose.waitUntil(10_000) {
                compose.onAllNodesWithContentDescription(todayCell, substring = true).fetchSemanticsNodes().isNotEmpty()
            }
            compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
            compose.waitUntil(10_000) {
                compose.onAllNodesWithContentDescription(todayCell, substring = true).fetchSemanticsNodes().isEmpty()
            }
            waitFor("To do today")
        }
        step("bills") {
            reveal("Bills")
            text("Bills").performClick()
            waitFor("Coming up", seconds = 30)
            reveal("Heads-ups")
        }
        step("trips") {
            compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
            waitFor("To do today")
            reveal("Trips")
            text("Trips").performClick()
            reveal("Time to the station or airport")
            compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
            waitFor("To do today")
        }
        step("tasks") {
            tab("Tasks").performClick()
            waitFor("Add a task")
        }
        step("task-added") {
            compose.onNode(hasSetTextAction()).performTextInput("Pay the electricity bill")
            hideKeyboard()
            text("Add task").performClick()
            waitFor("Pay the electricity bill")
        }
        step("map") {
            // A route as the assistant saves one, so the map opens without a model or the internet.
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
            Maps.open(app)
            waitFor("Start in Google Maps")
            waitFor("More Supermarket")
            waitFor("For \"Buy groceries\"")
            text("Route").assertIsDisplayed()
            // The map itself must paint streets, not just a grey card.
            compose.waitUntil(60_000) { Maps.drawn.value.startsWith("drawn") || Maps.drawn.value.startsWith("error") }
            check(Maps.drawn.value.startsWith("drawn")) { "The map drew nothing: ${Maps.drawn.value}" }
            // And the streets must reach the screen: a blank card is one colour.
            Thread.sleep(2000)
            val box = compose.onNodeWithContentDescription("Map of the route").fetchSemanticsNode().boundsInWindow
            val screen = instrumentation.uiAutomation.takeScreenshot() ?: error("No screenshot")
            val colours = HashSet<Int>()
            for (i in 1..19) for (j in 1..19) {
                val x = (box.left + box.width * i / 20).toInt().coerceIn(0, screen.width - 1)
                val y = (box.top + box.height * j / 20).toInt().coerceIn(0, screen.height - 1)
                colours.add(screen.getPixel(x, y))
            }
            check(colours.size >= 6) { "The map card shows ${colours.size} colour(s) on screen: no streets" }
            android.util.Log.i("UiTour", "DID map ${Maps.drawn.value}, ${colours.size} colours on screen")
        }
        step("map-drop-stop") {
            compose.onNodeWithContentDescription("Take Cult Gym off the route").performClick()
            compose.waitUntil(15_000) { count("Cult Gym") == 0 }
            waitFor("More Supermarket")
            waitFor("1 stop", substring = true)
        }
        step("map-closed") {
            compose.onNodeWithContentDescription("Close the map").performClick()
            compose.waitUntil(5000) { count("Start in Google Maps") == 0 }
            waitFor("Show route", substring = true)
        }
        step("memory") {
            // Memory lives in the side menu now; the button by the tabs is the browser.
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("Memory")
            text("Memory").performClick()
            waitFor("Search notes")
        }
        step("memory-changes") {
            text("Changes").performClick()
            compose.waitUntil(10_000) { count("Undo") + count("No changes yet.") > 0 }
            text("Notes").performClick()
            waitFor("Search notes")
        }
        step("skills") {
            // Skills open from the + menu by the chat box.
            tab("Chat").performClick()
            compose.onNodeWithContentDescription("Add to chat").performClick()
            waitFor("Skills")
            text("Skills").performClick()
            waitFor("Write a skill")
        }
        step("connections") {
            compose.onAllNodesWithContentDescription("Connections")[0].performClick()
            waitFor("Start here")
            waitFor("connected", substring = true)
        }
        step("connections-search") {
            compose.onNodeWithContentDescription("Search connections").performTextInput("git")
            waitFor("GitHub")
            hideKeyboard()
            compose.onNodeWithContentDescription("Clear search").performClick()
            waitFor("Start here")
        }
        step("connections-phone") {
            shelf("Phone")
            waitFor("Phone calendar")
        }
        if (BuildConfig.READS_TEXTS) step("texts") {
            revealDesc("Connect Texts")
            compose.onNodeWithContentDescription("Connect Texts").performClick()
            waitFor("Open texts")
            text("Open texts").performClick()
            waitFor("This month", seconds = 30)
        }
        step("connections-lower") {
            if (BuildConfig.READS_TEXTS) {
                // Back from Texts lands on Connections, still on the Phone shelf.
                compose.runOnUiThread { compose.activity.onBackPressedDispatcher.onBackPressed() }
                waitFor("Phone calendar")
            }
            shelf("Web")
            waitFor("Web search")
        }
        step("connections-browser") {
            revealDesc("Manage Browser")
            compose.onNodeWithContentDescription("Manage Browser").performClick()
            reveal("Clear all")
        }
        step("connections-custom") {
            shelf("All")
            revealDesc("Add custom connector")
            compose.onNodeWithContentDescription("Add custom connector").performClick()
            reveal("Server address")
        }
        step("browser-sheet") {
            compose.runOnUiThread {
                Browser.active.value = true
                Browser.showing.value = true
            }
            waitFor("Take control")
        }
        step("browser-taken") {
            text("Take control").performClick()
            waitFor("Hand back")
            text("Hand back").performClick()
            // Handing back minimises the browser so the chat shows.
            compose.waitUntil(10_000) { count("Hand back") == 0 && count("Take control") == 0 }
            compose.runOnUiThread { Browser.showing.value = true }
            waitFor("Take control")
        }
        step("browser-typing") {
            // Typing an address: the box takes the whole bar, on one line (Nani, Dec 16).
            text("Take control").performClick()
            waitFor("Hand back")
            compose.onNodeWithContentDescription("Address").performClick()
            compose.waitUntil(10_000) { countDesc("Search or type an address") > 0 }
            try {
                val field = compose.onNodeWithContentDescription("Search or type an address")
                field.performTextInput("https://www.example.com/a/very/long/address/that/goes/on/and/on?with=words&and=more")
                settle()
                val box = bounds(field)
                // The browser is the last root; the Connections screen behind it has a Cancel too.
                val cancel = bounds(compose.onAllNodesWithText("Cancel").onLast())
                // The browser is a dialog, a second root, so the screen width comes from the phone.
                val wide = compose.activity.resources.displayMetrics.widthPixels.toFloat()
                // Only Cancel may share the row with the box. Its words are measured, so
                // allow the bar's edges (24), the gap (8) and Cancel's own sides (28).
                check(box.width + cancel.width >= wide - 80 * compose.density.density) {
                    "The address box is ${box.width} of $wide wide while typing (Cancel ${cancel.width})"
                }
                check(box.height <= 80 * compose.density.density * 1.6f) { "The address box is ${box.height} high while typing: it wraps" }
                check(count("Hand back") == 0) { "The buttons should give the address the bar while typing" }
            } finally {
                if (count("Hand back") == 0) compose.onAllNodesWithText("Cancel").onLast().performClick()
                compose.waitUntil(5_000) { !keyboardUp() }
            }
            waitFor("Hand back")
        }
        step("browser-desktop") {
            compose.runOnUiThread { Browser.url.value = "https://example.com/" }
            compose.onNodeWithContentDescription("More").performClick()
            waitFor("Desktop view")
            text("Desktop view").performClick()
            compose.waitUntil(10_000) { "example.com" in Browser.desktopSites.value }
            compose.onNodeWithContentDescription("More").performClick()
            waitFor("Mobile view")
            text("Mobile view").performClick()
            compose.waitUntil(10_000) { "example.com" !in Browser.desktopSites.value }
            check(Browser.desktopAgent("Mozilla/5.0 (Linux; Android 14; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0.6778.39 Mobile Safari/537.36").let { "Android" !in it && "Mobile" !in it && "Chrome/131.0.6778.39" in it })
            compose.runOnUiThread { Browser.url.value = "" }
            text("Hand back").performClick()
            compose.waitUntil(10_000) { count("Hand back") == 0 && count("Take control") == 0 }
            compose.runOnUiThread { Browser.showing.value = true }
            waitFor("Take control")
        }
        step("browser-about") {
            compose.onNodeWithContentDescription("More").performClick()
            waitFor("About this browser")
            text("About this browser").performClick()
            waitFor("Got it")
            text("Got it").performClick()
            compose.waitUntil(10_000) { count("Got it") == 0 }
            compose.onNodeWithContentDescription("Hide the browser").performClick()
            compose.runOnUiThread { Browser.active.value = false }
            compose.waitUntil(15_000) { compose.onAllNodesWithText("Hand back").fetchSemanticsNodes().isEmpty() && compose.onAllNodesWithText("Take control").fetchSemanticsNodes().isEmpty() }
        }
        step("password-box") {
            // RAIN's own box (1.0.5): what is typed goes to the page, never to the assistant.
            val ask = Browser.SecretAsk("password", "shop.example")
            compose.runOnUiThread { Browser.secretAsk.value = ask }
            waitFor("Fill in the password")
            compose.onNodeWithContentDescription("Password").performTextInput("not-a-real-password")
            settle()
            text("Fill in the password").performClick()
            compose.waitUntil(10_000) { ask.answer.isDone }
            check(ask.answer.get() == "not-a-real-password") { "The password box didn't hand back what was typed" }
            compose.waitUntil(10_000) { count("Fill in the password") == 0 }
            compose.waitUntil(5_000) { !keyboardUp() }
        }
        step("order-card") {
            // One card with item, seller and total; only Pay places the order.
            val app = compose.activity.application as RainApp
            val paid = java.util.concurrent.CompletableFuture<Boolean>()
            Thread {
                paid.complete(
                    AppTools(app).approve(
                        uniffi.rain_core.ToolApproval("Order", "Pay ₹1,299", "Steel bottle, 1 l\nSold by Hydra Store\nTotal ₹1,299\nOn shop.example"),
                    ),
                )
            }.start()
            waitFor("Pay ₹1,299")
            waitFor("Sold by Hydra Store")
            waitFor("Not now")
            text("Pay ₹1,299").performClick()
            compose.waitUntil(10_000) { paid.isDone }
            check(paid.get()) { "Tapping Pay didn't give the yes" }
            compose.waitUntil(10_000) { count("Pay ₹1,299") == 0 }
        }
        step("chat-again") {
            tab("Chat").performClick()
            waitFor("Your day")
        }
        step("make-image") {
            send("Make a test PNG")
            waitFor("attached it", substring = true, seconds = 30)
            compose.waitUntil(15_000) { countDesc("Test card.png") > 0 }
            check(count("No file came", substring = true) == 0) { "The picture didn't come with the reply" }
            opensMadeFile("Test card.png", "image/png")
        }
        step("make-pdf") {
            send("Make a PDF of my tasks")
            waitFor("attached.", substring = true, seconds = 30)
            compose.waitUntil(15_000) { count("Tasks.pdf") > 0 }
            check(count("No file came", substring = true) == 0) { "The PDF didn't come with the reply" }
            opensMadeFile("Tasks.pdf", "application/pdf")
        }
        step("parallel-runs") {
            send("Take your time and write it out slowly")
            waitFor("Slow start", substring = true, seconds = 30)
            // Open a new space while that reply is still being written. A chat
            // with no name yet is titled "New space" too, so tap the side
            // menu's own row, not the top bar's title.
            compose.onNodeWithContentDescription("Spaces").performClick()
            val menuRow = hasText("New space") and hasAnyAncestor(hasContentDescription("Side menu"))
            compose.waitUntil(15_000) { compose.onAllNodes(menuRow).fetchSemanticsNodes().isNotEmpty() }
            compose.waitForIdle()
            compose.onAllNodes(menuRow)[0].performClick()
            waitFor("What should Juno do?")
            check(count("Slow reply finished.", substring = true) == 0) { "The slow reply ended before the switch" }
            // The new space works at the same time.
            send("Reply with the word OK")
            waitFor("OK", seconds = 30)
            // Back in the first chat, the first reply went on and finished.
            compose.onNodeWithContentDescription("Spaces").performClick()
            waitFor("Everything")
            text("Everything").performClick()
            waitFor("Slow reply finished.", substring = true, seconds = 60)
            check(count("stopped", substring = true) == 0) { "The first reply was stopped" }
        }
        step("chat-attach-menu") {
            compose.onNodeWithContentDescription("Add to chat").performClick()
            waitFor("Add to chat")
            waitFor("Scheduled")
            waitFor("Files")
            waitFor("Camera")
            waitFor("Photos")
            androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            compose.waitUntil(10_000) { count("Camera") == 0 }
        }
        step("settings") {
            openSettings()
            waitFor("Done")
        }
        step("settings-dark") {
            text("Dark").performClick()
        }
        step("settings-background") {
            reveal("In the background")
        }
        step("settings-rainmo") {
            reveal("Memory tidy (RAINMO)")
            reveal("15 min")
            text("15 min").performClick()
            val app = compose.activity.application as RainApp
            compose.waitUntil(10_000) { runCatching { app.core.rainmoSettings().everyMinutes == 15u }.getOrDefault(false) }
            reveal("Only while charging")
        }
        step("settings-on-its-own") {
            reveal("Message me on my own")
        }
        step("settings-place-nudges") {
            reveal("Nudges near places")
        }
        step("settings-phone-models") {
            reveal("On this phone")
            text("On this phone").performClick()
            waitFor("Built into this phone")
            // On a small screen the sheet may not scroll these into view for the test: look for them.
            waitFor("Download a model")
            waitFor("Gemma 4 E2B")
            check(count("Best for this phone.", substring = true) == 1) { "One model should be suggested" }
            // The settings sheet reads as one block to the test, so look for the row, don't scroll to it.
            waitFor("Qwen3.5 4B")
            check(count("LFM3 1.7B") == 0 && count("MiniCPM5 2B") == 0) { "Only free-for-paid-apps models" }
        }
        step("chat-dark") {
            text("Done").performClick()
        }
        step("mic-asks") {
            compose.onNodeWithContentDescription("Speak").performClick()
            waitFor("Let Juno hear you?")
        }
        step("back-to-phone-look") {
            text("Not now").performClick()
            openSettings()
            waitFor("Done")
            text("Phone").performClick()
            text("Done").performClick()
        }

        File(folder, "$run-results.txt").writeText(log.toString())
        if (failures.isNotEmpty()) throw AssertionError("Steps that failed:\n" + failures.joinToString("\n"))
    }
}
