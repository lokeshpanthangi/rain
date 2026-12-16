package saneai.rain.ui

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.RainApp

/**
 * First run: welcome, a name for the assistant, a brain, voice, what the
 * phone allows, then apps to connect. Every step after the welcome can be
 * skipped. Permissions are asked for here, once, so the assistant doesn't
 * stop to ask later (Nani, Dec 15).
 */
@Composable
fun Onboarding(app: RainApp, name: String, onName: (String) -> Unit, onDone: () -> Unit) {
    // Saved, so a restart of the screen (a theme, font or language change)
    // keeps the person on the step they were on.
    var step by rememberSaveable { mutableIntStateOf(0) }
    val reduced = LocalReducedMotion.current
    val setup = rememberSetupAsks(app, name)
    Box(
        Modifier
            .fillMaxSize()
            .background(Rain.bg)
            .statusBarsPadding()
            .navigationBarsPadding()
            .imePadding(),
    ) {
        AnimatedContent(
            targetState = step,
            transitionSpec = {
                val forward = targetState > initialState
                if (reduced) {
                    fadeIn(tween(0)) togetherWith fadeOut(tween(0))
                } else {
                    (fadeIn(tween(360, easing = RainEase)) + slideInHorizontally(tween(360, easing = RainEase)) { if (forward) it / 6 else -it / 6 }) togetherWith
                        (fadeOut(tween(180)) + slideOutHorizontally(tween(260, easing = RainEase)) { if (forward) -it / 8 else it / 8 })
                }
            },
            label = "onboarding",
        ) { s ->
            when (s) {
                0 -> Welcome { step = 1 }
                1 -> NameStep(app, name, onName, onBack = { step = 0 }) { step = 2 }
                2 -> Step(2, "Pick a brain for $name", onSkip = { step = 3 }, onBack = { step = 1 }) {
                    Note("Use a model on this phone, or your own key for Claude, OpenAI, or a server of your own. You can change it any time in Settings.")
                    Gap(16.dp)
                    BrainSettings(app, name, actionLabel = "Continue", onSaved = { step = 3 })
                }
                3 -> Step(
                    3,
                    "How $name talks with you",
                    onSkip = { step = 4 },
                    onBack = { step = 2 },
                    bottom = { Pill("Continue", { step = 4 }, Modifier.fillMaxWidth()) },
                ) {
                    VoiceStep(app, name)
                }
                4 -> Step(
                    4,
                    "What $name can use on this phone",
                    onSkip = { step = 5 },
                    onBack = { step = 3 },
                    bottom = {
                        if (setup.done) {
                            Pill("Continue", { step = 5 }, Modifier.fillMaxWidth())
                        } else {
                            Pill("Allow all", setup.allowAll, Modifier.fillMaxWidth())
                        }
                    },
                ) {
                    PermissionsList(setup, name)
                }
                else -> Step(
                    5,
                    "Connect your apps",
                    onSkip = onDone,
                    onBack = { step = 4 },
                    scroll = false,
                    bottom = { Pill("Start with $name", onDone, Modifier.fillMaxWidth()) },
                ) {
                    Note("Mail and calendar make $name's day brief useful. You can add more later in Connections.")
                    Box(Modifier.weight(1f).fillMaxWidth()) {
                        ConnectionsPage(app, name, top = 0.dp, bottom = 0.dp, onTexts = {})
                    }
                }
            }
        }
    }
}

/**
 * The first screen fits on one page with no scrolling, small phones too:
 * the mark, the name and the promises sit in the space above, and the
 * button and "Beta" stay at the bottom, clear of the gesture bar. With very
 * large text it can't fit, so then (and only then) it scrolls rather than
 * cutting off the bottom.
 */
@Composable
private fun Welcome(onStart: () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val short = maxHeight < 680.dp
        val tiny = maxHeight < 580.dp
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .heightIn(min = maxHeight)
                .padding(horizontal = 24.dp, vertical = if (short) 12.dp else 20.dp),
        ) {
            Spacer(Modifier.weight(0.6f))
            RainMark(if (tiny) 52.dp else if (short) 64.dp else 80.dp, mood = Mood.Opening)
            Gap(if (short) 14.dp else 22.dp)
            Wordmark(size = if (short) 38 else 46)
            Gap(8.dp)
            Text(
                "An assistant that lives on your phone, does the legwork, and asks before it acts.",
                color = Rain.ink2,
                fontSize = if (short) 16.sp else 18.sp,
                lineHeight = if (short) 22.sp else 25.sp,
            )
            Gap(if (short) 16.dp else 24.dp)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Promise(RainIcons.Lock, "Stays on this phone", "Your chats, memory and scheduled tasks never leave it.", tiny)
                Promise(RainIcons.CheckCircle, "Asks before it acts", "Anything that sends, pays or deletes waits for your yes.", tiny)
                Promise(RainIcons.Mic, "Talk or type", "Speak to it and hear replies, with your phone's own voice.", tiny)
            }
            Spacer(Modifier.weight(1f))
            Pill("Set up RAIN", onStart, Modifier.fillMaxWidth(), height = 54.dp)
            Gap(8.dp)
            Text(saneai.rain.ui.shownVersion, color = Rain.muted, fontSize = 13.sp, modifier = Modifier.align(Alignment.CenterHorizontally))
        }
    }
}

@Composable
private fun Promise(icon: ImageVector, title: String, sub: String, tiny: Boolean) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(20.dp))
            .background(Rain.s1)
            .padding(horizontal = 14.dp, vertical = if (tiny) 8.dp else 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(36.dp).clip(CircleShape).background(Rain.s3), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(19.dp))
        }
        HGap(12.dp)
        Column {
            Text(title, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 16.sp)
            if (!tiny) Text(sub, color = Rain.muted, fontSize = 13.sp, lineHeight = 18.sp)
        }
    }
}

/**
 * One setup step: progress bars with Back and Skip at the top, the question
 * and its content in the middle (scrolling only if it must), and the step's
 * main button pinned at the bottom, above the keyboard and gesture bar.
 */
/** Steps after the welcome: name, brain, voice, permissions, apps. */
private const val STEPS = 5

@Composable
private fun Step(
    number: Int,
    question: String,
    onSkip: () -> Unit,
    onBack: () -> Unit,
    bottom: (@Composable () -> Unit)? = null,
    scroll: Boolean = true,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircleButton(RainIcons.Back, "Back", onBack, size = 48.dp)
            HGap(14.dp)
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                (1..STEPS).forEach { i ->
                    val fill by animateFloatAsState(if (i <= number) 1f else 0f, tween(420, easing = RainEase), label = "bar")
                    Box(Modifier.weight(1f).height(5.dp).clip(CircleShape).background(Rain.s3)) {
                        Box(Modifier.fillMaxWidth(fill).height(5.dp).clip(CircleShape).background(Rain.ink))
                    }
                }
            }
            HGap(14.dp)
            Text(
                "Skip",
                color = Rain.muted,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.press(onClick = onSkip).padding(8.dp),
            )
        }
        Column(Modifier.weight(1f).fillMaxWidth().then(if (scroll) Modifier.verticalScroll(rememberScrollState()) else Modifier)) {
            Gap(28.dp)
            Text(question, style = MaterialTheme.typography.headlineLarge, color = Rain.ink)
            Gap(16.dp)
            content()
            Gap(16.dp)
        }
        if (bottom != null) {
            Gap(8.dp)
            bottom()
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun NameStep(app: RainApp, name: String, onName: (String) -> Unit, onBack: () -> Unit, next: () -> Unit) {
    val scope = rememberCoroutineScope()
    var draft by rememberSaveable { mutableStateOf(if (name == "RAIN") "" else name) }
    var error by remember { mutableStateOf<String?>(null) }
    val save = {
        val typed = draft.ifBlank { "RAIN" }
        scope.launch {
            io { app.core.setAssistantName(typed) }
                .onSuccess { onName(it); next() }
                .onFailure { error = it.friendly() }
        }
        Unit
    }
    Step(
        1,
        "What would you like to call your assistant?",
        onSkip = next,
        onBack = onBack,
        bottom = { Pill("Continue", save, Modifier.fillMaxWidth()) },
    ) {
        Note("It's how it signs its replies and how you'll see it in the app. RAIN is fine too.")
        Gap(16.dp)
        Field(draft, { draft = it.take(32); error = null }, placeholder = "RAIN", label = "Name")
        Gap(12.dp)
        // Chips wrap to a new line on narrow phones instead of squeezing.
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            listOf("RAIN", "Juno", "Atlas", "Mira").forEach { idea ->
                Pill(
                    idea,
                    { draft = idea; error = null },
                    kind = if (draft == idea) PillKind.Soft else PillKind.Outline,
                    height = 40.dp,
                    padH = 18.dp,
                )
            }
        }
        ErrorLine(error, Modifier.padding(top = 8.dp))
    }
}

@Composable
private fun VoiceStep(app: RainApp, name: String) {
    val readAloud by app.prefs.readAloud.collectAsState()
    Note("Tap the mic to speak instead of typing. Your phone turns speech into text, on the phone where it can.")
    Gap(16.dp)
    Group {
        ToggleRow(
            "Read replies aloud",
            readAloud,
            { app.prefs.setReadAloud(it) },
            sub = "$name speaks each reply with your phone's own voice.",
            icon = RainIcons.Speaker,
        )
    }
    Gap(12.dp)
    Note("You can also hold any reply and tap Read aloud.")
}
