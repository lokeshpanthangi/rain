package saneai.rain

import android.Manifest
import android.app.NotificationManager
import android.os.Build
import android.service.notification.StatusBarNotification
import android.util.Log
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import kotlin.concurrent.thread
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import uniffi.rain_core.RoutineKind

/**
 * Scheduled tasks from end to end, with the real runner and a fake model:
 *  - a notify one sends its line as a notification, with no model call, and
 *    its chat stays out of the chat list;
 *  - an agent one runs out of sight, its result lands on Today, and its
 *    notification opens its own chat, which never shows the run as the
 *    person's message;
 *  - one with nothing to say sends nothing;
 *  - one that stops for a yes sends "Needs your approval" and shows the card;
 *  - after all of that, the main chat still answers.
 * Each check logs PASS or FAIL under RAIN-ROUTINES; the test fails at the end if any did.
 */
@RunWith(AndroidJUnit4::class)
class RoutineRuns {
    private val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val rules: TestRule = RuleChain
        .outerRule(
            GrantPermissionRule.grant(
                *buildList { if (Build.VERSION.SDK_INT >= 33) add(Manifest.permission.POST_NOTIFICATIONS) }.toTypedArray(),
            ),
        )
        .around(compose)

    private val model = FakeModel()
    private val failures = mutableListOf<String>()
    private val app: RainApp get() = compose.activity.application as RainApp
    private val notes: NotificationManager
        get() = app.getSystemService(NotificationManager::class.java)

    @After
    fun closeModel() = model.close()

    private fun check(name: String, block: () -> Unit) {
        runCatching(block)
            .onSuccess { Log.i(TAG, "PASS $name") }
            .onFailure {
                Log.e(TAG, "FAIL $name: ${it.message}", it)
                failures += "$name: ${it.message}"
            }
    }

    private fun note(title: String): StatusBarNotification? = notes.activeNotifications.firstOrNull {
        it.notification.extras.getCharSequence("android.title")?.toString() == title
    }

    private fun noteStarting(prefix: String): StatusBarNotification? = notes.activeNotifications.firstOrNull {
        it.notification.extras.getCharSequence("android.title")?.toString()?.startsWith(prefix) == true
    }

    private fun waitUntil(seconds: Long, what: String, ok: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (!ok()) {
            if (System.currentTimeMillis() > end) error("waited ${seconds}s for $what")
            Thread.sleep(200)
        }
    }

    private fun shows(text: String, substring: Boolean = false) =
        compose.onAllNodesWithText(text, substring = substring, useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()

    private fun waitFor(text: String, substring: Boolean = false, seconds: Long = 20) =
        compose.waitUntil(seconds * 1000) { shows(text, substring) }

    private fun tab(label: String) = compose.onNode(
        hasContentDescription(label) and SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab),
    )

    /** Run what's due as if three days from now, with only [ids] switched on. */
    private fun runOnly(vararg ids: String) {
        val core = app.core
        core.routines().forEach { r ->
            val on = r.id in ids
            if (r.enabled != on) core.updateRoutine(r.id, r.title, r.prompt, r.everyMinutes, on)
        }
        RoutineRunner.runRoutines(app, System.currentTimeMillis() / 1000 + 3 * 24 * 3600, "Juno")
    }

    @Test
    fun scheduledTasksRunOutOfSight() {
        val core = app.core
        Models.save(core, Models.Kind.COMPATIBLE, "fake", model.address)
        compose.runOnUiThread { app.prefs.finishSetUp() }
        compose.waitUntil(20_000) { tabCount() > 0 }
        notes.cancelAll()

        // A plain nudge is notify: its line goes out, the model is never asked.
        val walk = core.addRoutine("Stop walking", "Stop walking, if you're still out", 15u)
        check("a plain nudge is notify") { require(walk.kind == RoutineKind.NOTIFY) { "kind ${walk.kind}" } }
        val askedBefore = model.heard.size
        runOnly(walk.id)
        check("notify sends its line with no model call") {
            val sent = note("Stop walking") ?: error("no notification")
            val text = sent.notification.extras.getCharSequence("android.text")?.toString()
            require(text == "Stop walking, if you're still out") { "it said: $text" }
            require(model.heard.size == askedBefore) { "the model was asked ${model.heard.size - askedBefore} times" }
        }
        check("notify stays on and its chat stays out of the list") {
            val after = core.routines().first { it.id == walk.id }
            require(after.enabled) { "the run paused it" }
            val chat = after.conversationId ?: error("no chat")
            require(core.listConversations().none { it.id == chat }) { "its chat is in the chat list" }
            val messages = core.messages(chat)
            require(messages.size == 1 && messages[0].role == uniffi.rain_core.Role.ASSISTANT) { "chat holds $messages" }
        }

        // An agent one does work out of sight and reports back.
        val parcel = core.addRoutine("Parcel check", "Check whether my parcel has shipped and tell me", 60u)
        check("work is agent") { require(parcel.kind == RoutineKind.AGENT) { "kind ${parcel.kind}" } }
        runOnly(parcel.id)
        val parcelChat = core.routines().first { it.id == parcel.id }.conversationId
        check("agent run sends its result") {
            val sent = note("Parcel check") ?: error("no notification")
            val text = sent.notification.extras.getCharSequence("android.text")?.toString()
            require(text?.contains("parcel shipped") == true) { "it said: $text" }
            require(model.heard.any { it.contains("routine that runs") && it.contains("parcel") }) { "the run note never reached the model" }
        }
        check("agent chat stays out of the list and the run isn't their message") {
            val chat = parcelChat ?: error("no chat")
            require(core.listConversations().none { it.id == chat }) { "its chat is in the chat list" }
            val messages = core.messages(chat)
            require(messages.none { it.role == uniffi.rain_core.Role.USER }) { "a user bubble: $messages" }
        }
        check("Today shows the result and opens its chat") {
            tab("Today").performClick()
            waitFor("From your scheduled tasks")
            waitFor("Your parcel shipped", substring = true)
            compose.onAllNodesWithText("Your parcel shipped", substring = true, useUnmergedTree = true)[0].performClick()
            compose.waitUntil(15_000) { !shows("From your scheduled tasks") }
            waitFor("Your parcel shipped", substring = true)
            require(!shows("routine that runs", substring = true)) { "the run note shows in the chat" }
            require(!shows("Check whether my parcel", substring = true)) { "the task shows as their message" }
        }
        check("tapping its notification opens its chat") {
            compose.runOnUiThread { Opens.target.value = "brief" }
            waitFor("From your scheduled tasks")
            val sent = note("Parcel check") ?: error("no notification")
            sent.notification.contentIntent.send()
            compose.waitUntil(15_000) { !shows("From your scheduled tasks") }
            waitFor("Your parcel shipped", substring = true)
        }

        // Nothing to say: no notification, nothing in its chat.
        val dad = core.addRoutine(
            "Wish Dad",
            "Only if today is Thursday 17 December 2026: wish Dad happy birthday. On any other date, do nothing and answer with nothing.",
            1440u,
        )
        runOnly(dad.id)
        check("a run with nothing to say sends nothing") {
            require(note("Wish Dad") == null) { "a notification went out" }
            val chat = core.routines().first { it.id == dad.id }.conversationId
            require(chat == null || core.messages(chat).isEmpty()) { "its chat shows ${core.messages(chat!!)}" }
        }

        // Stopping for a yes: the note, then the card.
        val water = core.addRoutine("Water check", "Check if I have a water nudge and add one if not", 60u)
        val running = thread { runOnly(water.id) }
        check("a run that needs a yes sends Needs your approval") {
            waitUntil(30, "the card") { AppTools.asking.value != null }
            waitUntil(10, "the note") { noteStarting("Needs your approval: ") != null }
            val title = noteStarting("Needs your approval: ")!!.notification.extras.getCharSequence("android.title").toString()
            require(title == "Needs your approval: Water check") { "it said: $title" }
        }
        check("the card shows and Allow lets the run finish") {
            waitFor("Allow")
            compose.onAllNodesWithText("Allow", useUnmergedTree = true)[0].performClick()
            running.join(60_000)
            require(!running.isAlive) { "the run is still waiting" }
            require(core.routines().any { it.title == "Drink water" }) { "the nudge wasn't added" }
            require(noteStarting("Needs your approval: ") == null) { "the approval note stayed" }
            require(note("Water check")?.notification?.extras?.getCharSequence("android.text")?.contains("water nudge") == true) {
                "no result note"
            }
        }

        // The main chat still answers after all of that.
        check("the main chat still answers") {
            compose.runOnUiThread { Opens.target.value = "ask" }
            compose.waitUntil(10_000) { compose.onAllNodes(hasSetTextAction()).fetchSemanticsNodes().isNotEmpty() }
            compose.onNode(hasSetTextAction()).performTextInput("Reply with the word OK")
            compose.onNodeWithContentDescription("Send").performClick()
            compose.waitUntil(30_000) {
                compose.onAllNodesWithText("OK", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty()
            }
            require(core.listConversations().none { c -> core.routines().any { it.conversationId == c.id } }) {
                "a scheduled task's chat is in the chat list"
            }
        }

        if (failures.isNotEmpty()) error("Failed:\n" + failures.joinToString("\n"))
    }

    private fun tabCount() = compose.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab)).fetchSemanticsNodes().size

    private companion object {
        const val TAG = "RAIN-ROUTINES"
    }
}
