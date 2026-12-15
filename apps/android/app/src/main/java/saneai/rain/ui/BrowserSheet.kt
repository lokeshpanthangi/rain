package saneai.rain.ui

import android.graphics.Outline
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import saneai.rain.Browser

/**
 * The phone's browser on screen: the person watches what the assistant does,
 * and can take control to sign in or type a password, card or code, which
 * the assistant never types. While the assistant has it, touches go nowhere.
 * The top is one bar; anything else shows only when it's needed.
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
    val offer by Browser.offer.collectAsState()
    val filled by Browser.filled.collectAsState()
    val codeOffer by Browser.codeOffer.collectAsState()
    val form by Browser.loginForm.collectAsState()
    val logins by Browser.loginsHere.collectAsState()
    val working by Browser.working.collectAsState()
    val space by Browser.space.collectAsState()
    val glow = glowColor(space)
    var menu by remember { mutableStateOf(false) }
    var about by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    var typed by remember { mutableStateOf("") }
    val pageShape = RoundedCornerShape(26.dp)
    Dialog(
        onDismissRequest = { Browser.sheetClosed() },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Column(Modifier.fillMaxSize().background(Rain.bg).safeDrawingPadding()) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RoundIcon(RainIcons.Close, "Hide the browser") { Browser.sheetClosed() }
                if (held) RoundIcon(RainIcons.Back, "Back") { Browser.goBack() }
                // The address, as one soft capsule.
                if (typing && held) {
                    androidx.compose.foundation.text.BasicTextField(
                        value = typed,
                        onValueChange = { typed = it },
                        singleLine = true,
                        textStyle = androidx.compose.ui.text.TextStyle(color = Rain.ink, fontSize = 16.sp, fontFamily = Atkinson),
                        cursorBrush = androidx.compose.ui.graphics.SolidColor(Rain.ink),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(
                            keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri,
                            imeAction = androidx.compose.ui.text.input.ImeAction.Go,
                        ),
                        keyboardActions = androidx.compose.foundation.text.KeyboardActions(onGo = {
                            Browser.visit(context, typed)
                            typing = false
                        }),
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(50))
                            .background(Rain.s1)
                            .padding(horizontal = 16.dp, vertical = 12.dp)
                            .semantics { contentDescription = "Search or type an address" },
                        decorationBox = { inner ->
                            Box {
                                if (typed.isEmpty()) Text("Search or type an address", color = Rain.faint, fontSize = 16.sp)
                                inner()
                            }
                        },
                    )
                } else Row(
                    Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(50))
                        .background(Rain.s1)
                        .then(if (held) Modifier.clickable { typed = ""; typing = true } else Modifier)
                        .padding(horizontal = 14.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (address.startsWith("https://")) {
                        Icon(RainIcons.Lock, "Secure page", tint = Rain.muted, modifier = Modifier.size(14.dp))
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            host(address).ifBlank { "Browser" },
                            color = Rain.ink,
                            fontWeight = Heavy,
                            fontSize = 14.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (pageTitle.isNotBlank()) {
                            Text(pageTitle, color = Rain.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
                Box {
                    RoundIcon(RainIcons.More, "More") { menu = true }
                    DropdownMenu(
                        expanded = menu,
                        onDismissRequest = { menu = false },
                        containerColor = Rain.s1,
                        shape = RoundedCornerShape(20.dp),
                    ) {
                        DropdownMenuItem(text = { Text("About this browser", color = Rain.ink) }, onClick = { menu = false; about = true })
                        DropdownMenuItem(text = { Text("Close page", color = Rain.ink) }, onClick = { menu = false; Browser.close() })
                        DropdownMenuItem(text = { Text("Clear sign-ins", color = Rain.ink) }, onClick = { menu = false; Browser.clear() })
                    }
                }
                Pill(
                    if (held) "Hand back" else "Take control",
                    { if (held) Browser.handBack() else Browser.held.value = true },
                    kind = if (held) PillKind.Ink else PillKind.Outline,
                    height = 40.dp,
                    padH = 16.dp,
                )
            }

            // At most one small line under the bar, and only when it's useful.
            val strip = when {
                offer != null -> "offer"
                codeOffer != null -> "code"
                filled != null -> "filled"
                logins.isNotEmpty() && form.isNotEmpty() -> "fill"
                Browser.refusesSignIn(address) -> "google"
                else -> ""
            }
            AnimatedContent(
                targetState = strip,
                transitionSpec = { fadeIn(tween(180)) togetherWith fadeOut(tween(120)) },
                label = "browser strip",
            ) { kind ->
                when (kind) {
                    "offer" -> offer?.let { o ->
                        Strip {
                            Icon(RainIcons.Key, null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                            Text(
                                "Save this login for ${o.host}?",
                                color = Rain.ink,
                                fontSize = 14.sp,
                                modifier = Modifier.weight(1f),
                                maxLines = 2,
                            )
                            Pill("Not now", { Browser.dropOffer() }, kind = PillKind.Outline, height = 36.dp, padH = 12.dp)
                            Pill("Save", { Browser.saveOffer() }, kind = PillKind.Ink, height = 36.dp, padH = 14.dp)
                        }
                    }
                    "code" -> codeOffer?.let { c ->
                        Strip {
                            Icon(RainIcons.Key, null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                            Text(
                                "This page makes an account. Fill the code from ${c.from}?",
                                color = Rain.ink,
                                fontSize = 14.sp,
                                modifier = Modifier.weight(1f),
                                maxLines = 2,
                            )
                            Pill("Not now", { Browser.dropCode() }, kind = PillKind.Outline, height = 36.dp, padH = 12.dp)
                            Pill("Fill", { Browser.fillCode(c) }, kind = PillKind.Ink, height = 36.dp, padH = 14.dp)
                        }
                    }
                    "filled" -> Strip {
                        Icon(RainIcons.Check, null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                        Text("Filled in ${filled.orEmpty()}", color = Rain.ink, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    "fill" -> Row(
                        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp).padding(bottom = 8.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        logins.forEach { login ->
                            Pill(
                                "Fill " + login.user.ifBlank { "login" },
                                { Browser.fill(login) },
                                kind = PillKind.Outline,
                                height = 38.dp,
                                padH = 14.dp,
                                icon = RainIcons.Key,
                            )
                        }
                    }
                    "google" -> Strip(onClick = { about = true }) {
                        Text(
                            "Gmail and Google Calendar connect in Connections",
                            color = Rain.ink2,
                            fontSize = 13.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Text("Why", color = Rain.ink, fontWeight = Heavy, fontSize = 13.sp)
                    }
                    else -> Box(Modifier)
                }
            }

            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(start = 10.dp, end = 10.dp, bottom = 10.dp)
                    // Glows in the space's colour while Mira is acting on the page.
                    .agentGlow(working, glow, corner = 26.dp, spread = 6.dp)
                    .clip(pageShape)
                    .border(if (held) 2.dp else 1.dp, if (held) Rain.ink else Rain.line, pageShape),
            ) {
                AndroidView(
                    factory = { ctx ->
                        Browser.webView(ctx).also { web ->
                            Browser.forSheet(web)
                            web.layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )
                            // Round the page itself, so its corners never poke past the frame.
                            val radius = 26f * ctx.resources.displayMetrics.density
                            web.outlineProvider = object : ViewOutlineProvider() {
                                override fun getOutline(view: View, outline: Outline) {
                                    outline.setRoundRect(0, 0, view.width, view.height, radius)
                                }
                            }
                            web.clipToOutline = true
                        }
                    },
                    onRelease = { web ->
                        web.clipToOutline = false
                        web.outlineProvider = ViewOutlineProvider.BACKGROUND
                        Browser.detached(context)
                    },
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
        }
    }

    if (about) {
        AlertDialog(
            onDismissRequest = { about = false },
            containerColor = Rain.s1,
            shape = RoundedCornerShape(28.dp),
            title = { Text("$name's browser", color = Rain.ink, fontWeight = Heavy) },
            text = {
                Text(
                    "It's kept apart from your own browser. $name never types passwords, cards or codes: " +
                        "take control to type them, or fill a login you saved here. Saved logins stay on this phone, " +
                        "sealed, and only fill on the site they were saved for.\n\n" +
                        "Google doesn't allow signing in inside apps. Connect Gmail and Google Calendar in Connections instead.",
                    color = Rain.ink2,
                )
            },
            confirmButton = { TextButton(onClick = { about = false }) { Text("Got it", color = Rain.ink, fontWeight = FontWeight.Bold) } },
        )
    }
}

@Composable
private fun Strip(onClick: (() -> Unit)? = null, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(
        Modifier
            .padding(horizontal = 12.dp)
            .padding(bottom = 8.dp)
            .fillMaxWidth()
            .clip(RoundedCornerShape(20.dp))
            .background(Rain.s1)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        content = content,
    )
}

/** Above the message bar while the browser has a page: tap to watch. */
@Composable
fun BrowserPill(name: String) {
    val active by Browser.active.collectAsState()
    val showing by Browser.showing.collectAsState()
    val held by Browser.held.collectAsState()
    val working by Browser.working.collectAsState()
    val space by Browser.space.collectAsState()
    if (!active || showing) return
    Row(
        Modifier
            .fillMaxWidth()
            .agentGlow(working, glowColor(space), corner = 26.dp, spread = 5.dp)
            .clip(RoundedCornerShape(50))
            .background(Rain.s1)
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
            .clip(CircleShape)
            .background(Rain.s1)
            .clickable(onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, null, tint = Rain.ink, modifier = Modifier.size(20.dp))
    }
}

private fun host(address: String): String =
    runCatching { android.net.Uri.parse(address).host?.removePrefix("www.") }.getOrNull().orEmpty()
