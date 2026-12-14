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
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
 * First run: welcome, a name for the assistant, a brain, then voice.
 * Every step after the welcome can be skipped.
 */
@Composable
fun Onboarding(app: RainApp, name: String, onName: (String) -> Unit, onDone: () -> Unit) {
    var step by remember { mutableIntStateOf(0) }
    val reduced = LocalReducedMotion.current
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
                1 -> Step(1, "What would you like to call your assistant?", onSkip = { step = 2 }, onBack = { step = 0 }) {
                    NameStep(app, name, onName) { step = 2 }
                }
                2 -> Step(2, "Pick a brain for $name", onSkip = { step = 3 }, onBack = { step = 1 }) {
                    Note("Use a model on this phone, or your own key for Claude, OpenAI or Gemini. You can change it any time in Settings.")
                    Gap(16.dp)
                    BrainSettings(app, name)
                    Gap(16.dp)
                    Pill("Continue", { step = 3 }, Modifier.fillMaxWidth())
                }
                else -> Step(3, "How $name talks with you", onSkip = onDone, onBack = { step = 2 }) {
                    VoiceStep(app, name)
                    Gap(20.dp)
                    Pill("Start with $name", onDone, Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun Welcome(onStart: () -> Unit) {
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 20.dp),
    ) {
        Gap(40.dp)
        CurlMark(120.dp, motion = MarkMotion.Idle)
        Gap(28.dp)
        Wordmark(size = 54)
        Gap(10.dp)
        Text(
            "An assistant that lives on your phone, does the legwork, and asks before it acts.",
            color = Rain.ink2,
            fontSize = 20.sp,
            lineHeight = 28.sp,
        )
        Gap(28.dp)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Promise(RainIcons.Lock, "Stays on this phone", "Your chats, memory and routines never leave it.")
            Promise(RainIcons.CheckCircle, "Asks before it acts", "Anything that sends, pays or deletes waits for your yes.")
            Promise(RainIcons.Mic, "Talk or type", "Speak to it and hear replies, with your phone's own voice.")
        }
        Gap(32.dp)
        Pill("Set up RAIN", onStart, Modifier.fillMaxWidth(), height = 58.dp)
        Gap(12.dp)
        Text("Beta", color = Rain.muted, fontSize = 14.sp, modifier = Modifier.align(Alignment.CenterHorizontally))
    }
}

@Composable
private fun Promise(icon: ImageVector, title: String, sub: String) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(24.dp))
            .background(Rain.s1)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(42.dp).clip(CircleShape).background(Rain.s3), contentAlignment = Alignment.Center) {
            Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(22.dp))
        }
        HGap(14.dp)
        Column {
            Text(title, color = Rain.ink, fontWeight = FontWeight.Bold, fontSize = 17.sp)
            Text(sub, color = Rain.muted, fontSize = 14.sp, lineHeight = 19.sp)
        }
    }
}

/** One setup step: three progress bars, Back and Skip, a big question, then the content. */
@Composable
private fun Step(
    number: Int,
    question: String,
    onSkip: () -> Unit,
    onBack: () -> Unit,
    content: @Composable () -> Unit,
) {
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircleButton(RainIcons.Back, "Back", onBack, size = 48.dp)
            HGap(14.dp)
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                (1..3).forEach { i ->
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
        Gap(36.dp)
        Text(question, style = MaterialTheme.typography.headlineLarge, color = Rain.ink)
        Gap(18.dp)
        content()
    }
}

@Composable
private fun NameStep(app: RainApp, name: String, onName: (String) -> Unit, next: () -> Unit) {
    val scope = rememberCoroutineScope()
    var draft by remember { mutableStateOf(if (name == "RAIN") "" else name) }
    var error by remember { mutableStateOf<String?>(null) }
    Note("It's how it signs its replies and how you'll see it in the app. RAIN is fine too.")
    Gap(18.dp)
    Field(draft, { draft = it.take(32); error = null }, placeholder = "RAIN", label = "Name")
    Gap(12.dp)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf("RAIN", "Juno", "Atlas", "Mira").forEach { idea ->
            Pill(idea, { draft = idea; error = null }, kind = if (draft == idea) PillKind.Soft else PillKind.Outline, height = 40.dp)
        }
    }
    ErrorLine(error, Modifier.padding(top = 8.dp))
    Gap(24.dp)
    Pill("Continue", {
        val typed = draft.ifBlank { "RAIN" }
        scope.launch {
            io { app.core.setAssistantName(typed) }
                .onSuccess { onName(it); next() }
                .onFailure { error = it.friendly() }
        }
    }, Modifier.fillMaxWidth())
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
