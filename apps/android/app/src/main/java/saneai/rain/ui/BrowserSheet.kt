package saneai.rain.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import android.view.ViewGroup
import saneai.rain.Browser

/**
 * The phone's browser on screen: the person watches what the assistant does,
 * and can take control to sign in or type a password, card or code, which
 * the assistant never types. While the assistant has it, touches go nowhere.
 */
@Composable
fun BrowserSheet(name: String) {
    val showing by Browser.showing.collectAsState()
    LaunchedEffect(showing) { Browser.watching(showing) }
    if (!showing) return
    val context = LocalContext.current
    val held by Browser.held.collectAsState()
    val address by Browser.url.collectAsState()
    val pageTitle by Browser.title.collectAsState()
    val working by Browser.working.collectAsState()
    Dialog(
        onDismissRequest = { Browser.showing.value = false },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Column(Modifier.fillMaxSize().background(Rain.bg).safeDrawingPadding()) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                RoundIcon(RainIcons.Close, "Hide the browser") { Browser.showing.value = false }
                Column(Modifier.weight(1f)) {
                    Text(
                        pageTitle.ifBlank { "Browser" },
                        color = Rain.ink,
                        fontWeight = Heavy,
                        fontSize = 16.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        host(address),
                        color = Rain.muted,
                        fontSize = 13.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Pill(
                    if (held) "Hand back" else "Take control",
                    { if (held) Browser.handBack() else Browser.held.value = true },
                    kind = if (held) PillKind.Ink else PillKind.Outline,
                    height = 40.dp,
                )
            }
            Text(
                when {
                    held -> "You have the browser. Type passwords, cards and codes here yourself. When you hand it back, $name carries on."
                    working -> "$name is using this page."
                    else -> "$name's browser, kept apart from your own. Take control to sign in or type something private."
                },
                color = Rain.ink2,
                fontSize = 13.sp,
                modifier = Modifier.padding(horizontal = 16.dp).padding(bottom = 8.dp),
            )
            if (Browser.refusesSignIn(address)) {
                Text(
                    "Google doesn't allow signing in inside apps. To bring in Gmail, connect it in Connections, under Mail and calendar.",
                    color = Rain.ink,
                    fontSize = 13.sp,
                    modifier = Modifier
                        .padding(horizontal = 12.dp)
                        .padding(bottom = 8.dp)
                        .fillMaxWidth()
                        .background(Rain.mistDeep, RoundedCornerShape(14.dp))
                        .padding(12.dp)
                        .semantics { contentDescription = "Google sign-in note" },
                )
            }
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp)
                    .border(1.dp, Rain.line, RoundedCornerShape(18.dp)),
            ) {
                AndroidView(
                    factory = { ctx ->
                        Browser.webView(ctx).also { web ->
                            (web.parent as? ViewGroup)?.removeView(web)
                            web.layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )
                        }
                    },
                    onRelease = { Browser.detached(context) },
                    modifier = Modifier.fillMaxSize(),
                )
                if (!held) {
                    // Watching only: the page takes no touches until the person takes control.
                    Box(
                        Modifier
                            .fillMaxSize()
                            .semantics { contentDescription = "Page, watching only" }
                            .clickable(interactionSource = MutableInteractionSource(), indication = null) {},
                    )
                }
            }
            Row(
                Modifier.fillMaxWidth().padding(12.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Pill("Close page", { Browser.close() }, Modifier.weight(1f), PillKind.Outline, height = 44.dp)
                Pill("Clear sign-ins", { Browser.clear() }, Modifier.weight(1f), PillKind.Outline, height = 44.dp)
            }
        }
    }
}

/** Above the message bar while the browser has a page: tap to watch. */
@Composable
fun BrowserPill(name: String) {
    val active by Browser.active.collectAsState()
    val showing by Browser.showing.collectAsState()
    val held by Browser.held.collectAsState()
    if (!active || showing) return
    Row(
        Modifier
            .fillMaxWidth()
            .background(Rain.s1, RoundedCornerShape(50))
            .border(1.dp, Rain.line, RoundedCornerShape(50))
            .clickable { Browser.showing.value = true }
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(RainIcons.Globe, null, tint = Rain.ink2, modifier = Modifier.size(18.dp))
        Text(
            if (held) "You have the browser" else "$name has a page open",
            color = Rain.ink,
            fontSize = 14.sp,
            modifier = Modifier.weight(1f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        Text("Watch", color = Rain.ink, fontWeight = Heavy, fontSize = 14.sp)
    }
}

@Composable
private fun RoundIcon(icon: androidx.compose.ui.graphics.vector.ImageVector, label: String, onClick: () -> Unit) {
    Box(
        Modifier
            .size(40.dp)
            .background(Rain.s1, CircleShape)
            .clickable(onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(20.dp))
    }
}

private fun host(address: String): String =
    runCatching { android.net.Uri.parse(address).host?.removePrefix("www.") }.getOrNull().orEmpty()
