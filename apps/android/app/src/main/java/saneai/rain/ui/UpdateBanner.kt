package saneai.rain.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import saneai.rain.RainApp
import saneai.rain.Updates

/**
 * "Update available" with Install, under the top bar on every page, while a
 * newer RAIN is on saneai.in. Later hides it until the next time RAIN opens.
 */
@Composable
fun UpdateBanner(app: RainApp, modifier: Modifier = Modifier) {
    val offer by Updates.offer.collectAsState()
    val step by Updates.step.collectAsState()
    val progress by Updates.progress.collectAsState()
    val problem by Updates.problem.collectAsState()
    val later by Updates.later.collectAsState()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val shown = offer
    AnimatedVisibility(
        visible = shown != null && !later,
        enter = fadeIn(),
        exit = fadeOut(),
        modifier = modifier,
    ) {
        val o = shown ?: return@AnimatedVisibility
        Column(
            Modifier
                .padding(horizontal = 12.dp)
                .fillMaxWidth()
                .background(Rain.sheet, RoundedCornerShape(22.dp))
                .border(1.dp, Rain.line, RoundedCornerShape(22.dp))
                .padding(16.dp)
                .semantics { contentDescription = "Update available" },
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text("Update available", color = Rain.ink, fontSize = 17.sp, fontWeight = FontWeight.Bold)
            val line = when (step) {
                Updates.Step.Downloading -> "Downloading RAIN ${o.shown}…"
                Updates.Step.Installing -> "Installing. RAIN restarts by itself."
                Updates.Step.NeedsFreshInstall -> "RAIN ${o.shown} can't install over this copy. Download it from saneai.in instead."
                Updates.Step.Failed -> problem ?: "The update didn't finish."
                else -> "RAIN ${o.shown} is ready. Your chats and memory stay."
            }
            Text(line, color = Rain.ink2, fontSize = 14.sp)
            if (step == Updates.Step.Downloading) {
                LinearProgressIndicator(
                    progress = { progress },
                    modifier = Modifier.fillMaxWidth().height(4.dp),
                    color = Rain.ink,
                    trackColor = Rain.line,
                )
            }
            val working = step == Updates.Step.Downloading || step == Updates.Step.Installing || step == Updates.Step.Checking
            if (!working && step != Updates.Step.NeedsFreshInstall) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Pill(
                        if (step == Updates.Step.Failed) "Try again" else "Install",
                        onClick = {
                            if (!Updates.mayInstall(context)) {
                                runCatching { context.startActivity(Updates.allowIntent(context)) }
                            } else {
                                scope.launch {
                                    io {
                                        Updates.problem.value = null
                                        val apk = Updates.download(app, o) ?: return@io
                                        Updates.markInstalling(app)
                                        Updates.install(app, apk)
                                    }
                                }
                            }
                        },
                        kind = PillKind.Go,
                        height = 44.dp,
                        padH = 18.dp,
                    )
                    Pill("Later", onClick = { Updates.later.value = true }, kind = PillKind.Outline, height = 44.dp, padH = 18.dp)
                }
                if (!Updates.mayInstall(context)) {
                    Text("Android asks you once to let RAIN install its updates.", color = Rain.muted, fontSize = 13.sp)
                }
            } else if (step == Updates.Step.NeedsFreshInstall) {
                Pill("Later", onClick = { Updates.later.value = true }, kind = PillKind.Outline, height = 44.dp, padH = 18.dp)
            }
        }
    }
}

/** Settings: check for a new RAIN now, and whether it updates by itself. */
@Composable
fun UpdatesGroup(app: RainApp) {
    val offer by Updates.offer.collectAsState()
    val step by Updates.step.collectAsState()
    val scope = rememberCoroutineScope()
    var auto by remember { mutableStateOf(Updates.auto(app)) }
    Group {
        GroupRow(
            if (offer != null) "Update to ${offer?.shown}" else "Check for updates",
            when {
                step == Updates.Step.Checking -> "Checking saneai.in…"
                offer != null -> "Install it from the card at the top"
                else -> "You're on $shownVersion"
            },
            RainIcons.Refresh,
            onClick = {
                Updates.later.value = false
                scope.launch { io { Updates.check(app) } }
            },
        )
        RowLine()
        ToggleRow(
            "Update by itself",
            auto,
            { on -> auto = on; Updates.setAuto(app, on) },
            sub = "Downloads on Wi-Fi and installs when RAIN isn't busy",
            icon = RainIcons.Gauge,
        )
    }
}
