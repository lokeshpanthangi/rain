package saneai.rain

import android.Manifest
import android.app.NotificationManager
import android.os.Build
import android.util.Log
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import org.junit.After
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import uniffi.rain_core.BriefKind
import uniffi.rain_core.PhoneItem
import uniffi.rain_core.ReplyListener

/**
 * Mira writes first, with the real runner and a fake model:
 *  - ten minutes before an event she wakes and her own words are the note,
 *    once;
 *  - at lunch she checks in;
 *  - a heartbeat with nothing to say leaves no note;
 *  - a reminder that rings is said by her, not shown as its bare words.
 * The notes stay up at the end so the script can take a picture of them.
 * Each check logs PASS or FAIL under RAIN-WAKES; the test fails at the end if any did.
 */
@RunWith(AndroidJUnit4::class)
class MiraWakes {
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

    private fun texts(): List<String> = notes.activeNotifications.mapNotNull {
        it.notification.extras.getCharSequence("android.bigText")?.toString()
            ?: it.notification.extras.getCharSequence("android.text")?.toString()
    }

    private fun waitUntil(seconds: Long, what: String, ok: () -> Boolean) {
        val end = System.currentTimeMillis() + seconds * 1000
        while (!ok()) {
            if (System.currentTimeMillis() > end) error("waited ${seconds}s for $what; notes: ${texts()}")
            Thread.sleep(200)
        }
    }

    private object Quiet : ReplyListener {
        override fun onText(text: String): Boolean = true
    }

    private fun hm(minutesFromNow: Long): String =
        LocalTime.now().plusMinutes(minutesFromNow).format(DateTimeFormatter.ofPattern("HH:mm"))

    @Test
    fun miraWritesFirst() {
        val core = app.core
        Models.save(core, Models.Kind.COMPATIBLE, "fake", model.address)
        compose.runOnUiThread { app.prefs.finishSetUp() }
        compose.waitUntil(20_000) {
            compose.onAllNodes(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab)).fetchSemanticsNodes().isNotEmpty()
        }
        app.syncClock()
        notes.cancelAll()
        // As if RAIN were in the background: her words become notes.
        Jobs.visible = false
        val name = core.assistantName()

        // Only an event to begin with: no morning, meals or heartbeat, and no quiet hours.
        core.setNudgeSettings(
            core.nudgeSettings().copy(
                enabled = true, quietFrom = "00:00", quietTo = "00:00",
                briefEnabled = false, heartbeatMinutes = 0u, leadMinutes = 10u, lunchAt = "", dinnerAt = "",
            ),
        )
        val now = System.currentTimeMillis() / 1000
        val gym = PhoneItem(
            key = "cal:gym", title = "Gym at K5", startsAt = now + 8 * 60, endsAt = now + 68 * 60,
            allDay = false, kind = BriefKind.EVENT, source = "Calendar", done = false,
        )
        fun wake(phone: List<PhoneItem> = listOf(gym)) =
            core.wakeMira(Models.choice(app), Quiet, null, null, phone)?.also {
                RoutineRunner.said(app, name, RoutineRunner.CHECK_IN_CHANNEL, it.text, it.conversationId, it.id.hashCode())
            }

        check("ten minutes before an event, she writes the note herself") {
            require(core.nextWakeAt(listOf(gym)) != null) { "no alarm asked for the event" }
            val said = wake() ?: error("she didn't wake")
            require(said.text.contains("Gym at K5") && said.text.contains("get going")) { "she said: ${said.text}" }
            waitUntil(10, "the gym note") { texts().any { it.contains("Gym at K5") } }
            val title = notes.activeNotifications.first { it.notification.extras.getCharSequence("android.title")?.toString() == name }
            require(title.notification.channelId == RoutineRunner.CHECK_IN_CHANNEL) { "channel ${title.notification.channelId}" }
            require(title.notification.getLargeIcon() != null) { "the note has no Companion picture" }
            require(title.notification.color == NOTE_INK) { "the mark's ring isn't charcoal: ${title.notification.color}" }
        }
        check("the same event doesn't wake her twice") {
            require(wake() == null) { "she woke again" }
        }

        check("at lunch she checks in") {
            core.setNudgeSettings(core.nudgeSettings().copy(lunchAt = hm(-5)))
            val said = wake() ?: error("she didn't wake")
            require(said.text.contains("lunch time")) { "she said: ${said.text}" }
            waitUntil(10, "the lunch note") { texts().any { it.contains("lunch time") } }
        }

        check("a heartbeat with nothing to say leaves nothing") {
            core.setNudgeSettings(core.nudgeSettings().copy(heartbeatMinutes = 15u))
            val before = notes.activeNotifications.size
            require(wake() == null) { "the heartbeat said something" }
            require(notes.activeNotifications.size == before) { "a note went out: ${texts()}" }
            val chat = core.checkInsConversation()
            require(chat == null || core.messages(chat).none { it.text.contains("[[quiet]]") }) { "the quiet reply shows in the chat" }
        }

        check("a reminder that rings is said by her") {
            ReminderWorker.start(app, "test-reminder", "Call Mom", false)
            waitUntil(70, "the reminder note") { texts().any { it.contains("call Mom") && it.contains("time to") } }
            val note = notes.activeNotifications.first {
                it.notification.extras.getCharSequence("android.bigText")?.toString()?.contains("call Mom") == true
            }
            require(note.notification.extras.getCharSequence("android.title")?.toString() == name) { "the title isn't her name" }
        }

        check("the check-ins chat holds her words, not her notes") {
            val chat = core.checkInsConversation() ?: error("no check-ins chat")
            val shown = core.messages(chat).map { it.text }
            require(shown.any { it.contains("Gym at K5") } && shown.any { it.contains("lunch time") }) { "chat: $shown" }
            require(shown.none { it.contains("woke up on your own") }) { "her note shows in the chat" }
        }

        Log.i(TAG, "NOTES " + texts().joinToString(" | "))
        if (failures.isNotEmpty()) error("Failed:\n" + failures.joinToString("\n"))
    }

    private companion object {
        const val TAG = "RAIN-WAKES"
    }
}
