package saneai.rain.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.SecureFlagPolicy
import saneai.rain.Browser

/**
 * RAIN's own box for a password or a sign-in code the assistant needs on a
 * page. What the person types goes straight into the page's box: the
 * assistant never sees it, and it is kept nowhere. The window is secure, so
 * it can't be captured in a screenshot or the recent-apps view.
 */
@Composable
fun SecretDialog() {
    val ask by Browser.secretAsk.collectAsState()
    ask?.let { a ->
        val code = a.kind == "code"
        var text by remember(a) { mutableStateOf("") }
        val focus = remember(a) { FocusRequester() }
        val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
        LaunchedEffect(a) { runCatching { focus.requestFocus() } }
        // Closing the box puts the keyboard away too.
        DisposableEffect(a) { onDispose { keyboard?.hide() } }
        Dialog(
            onDismissRequest = { Browser.answerSecret(a, null) },
            properties = DialogProperties(securePolicy = SecureFlagPolicy.SecureOn),
        ) {
            Surface(color = Rain.s1, shape = RoundedCornerShape(30.dp)) {
                Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    WaitsForYou(if (code) "Waits for your code" else "Waits for your password")
                    Text(a.site, color = Rain.muted, fontSize = 15.sp)
                    Text(if (code) "Sign-in code" else "Password", color = Rain.ink, fontWeight = Heavy, fontSize = 24.sp)
                    Text(
                        if (code) {
                            "Type the code the site sent you. If it comes by text, RAIN fills it in for you."
                        } else {
                            "It goes straight into the page. The assistant never sees it, and RAIN doesn't keep it."
                        },
                        color = Rain.ink2,
                        fontSize = 15.sp,
                    )
                    Field(
                        text,
                        { text = if (code) it.trim().take(12) else it.take(200) },
                        if (code) "Code" else "Password",
                        Modifier.focusRequester(focus).semantics { contentDescription = if (code) "Sign-in code" else "Password" },
                        secret = !code,
                        keyboard = if (code) KeyboardType.Number else KeyboardType.Password,
                    )
                    Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Pill(
                            if (code) "Fill in the code" else "Fill in the password",
                            { if (text.isNotEmpty()) Browser.answerSecret(a, text) },
                            Modifier.fillMaxWidth(),
                            PillKind.Go,
                            enabled = text.isNotEmpty(),
                        )
                        Pill("Not now", { Browser.answerSecret(a, null) }, Modifier.fillMaxWidth(), PillKind.Outline)
                    }
                }
            }
        }
    }
}
