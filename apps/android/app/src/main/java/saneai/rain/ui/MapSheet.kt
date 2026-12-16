package saneai.rain.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.util.Log
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.webkit.WebViewAssetLoader
import kotlin.concurrent.thread
import kotlinx.coroutines.delay
import saneai.rain.Maps
import saneai.rain.RainApp
import uniffi.rain_core.RoutePlan

/**
 * The route on a map inside RAIN: the stops in order, the roads between
 * them, and a way to take a stop off. The map is MapLibre in a page that
 * ships with the app; only map tiles come from the internet.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun MapSheet(app: RainApp) {
    val showing by Maps.showing.collectAsState()
    if (!showing) return
    val plan by Maps.plan.collectAsState()
    val drawn by Maps.drawn.collectAsState()
    val context = LocalContext.current
    val web = remember {
        val loader = WebViewAssetLoader.Builder().addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(context)).build()
        WebView(context).apply {
            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            settings.javaScriptEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            setBackgroundColor(0xFFE9EBE6.toInt())
            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                    loader.shouldInterceptRequest(request.url)

                // Links on the map (its credits) open in the phone's browser.
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    if (request.url.host == "appassets.androidplatform.net") return false
                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, request.url)) }
                    return true
                }
            }
            // The page's console goes to the phone's log, so a map that fails says why.
            webChromeClient = object : WebChromeClient() {
                override fun onConsoleMessage(message: ConsoleMessage): Boolean {
                    Log.i("RAIN-MAP", "${message.messageLevel()} ${message.message()}")
                    return true
                }
            }
            addJavascriptInterface(
                object {
                    @JavascriptInterface
                    fun ready() {
                        post { evaluateJavascript("show(${Maps.json(Maps.plan.value)})", null) }
                    }

                    @JavascriptInterface
                    fun state(what: String) {
                        Log.i("RAIN-MAP", what)
                        Maps.drawn.value = what
                    }
                },
                "RainMap",
            )
            Maps.drawn.value = ""
            Maps.web = java.lang.ref.WeakReference(this)
            loadUrl("https://appassets.androidplatform.net/assets/map/index.html" + Maps.hash)
        }
    }
    LaunchedEffect(plan) { web.evaluateJavascript("window.show && show(${Maps.json(plan)})", null) }
    DisposableEffect(Unit) { onDispose { web.destroy() } }

    Dialog(
        onDismissRequest = { Maps.showing.value = false },
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Column(Modifier.fillMaxSize().background(Rain.bg).safeDrawingPadding()) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                RoundIcon(RainIcons.Close, "Close the map") { Maps.showing.value = false }
                Column(Modifier.weight(1f)) {
                    Text("Route", color = Rain.ink, fontWeight = Heavy, fontSize = 17.sp)
                    plan?.let { Text(summary(it), color = Rain.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
                Pill("Clear", { thread { Maps.clear(app) } }, kind = PillKind.Outline, height = 40.dp, padH = 16.dp)
            }
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp)
                    .clip(RoundedCornerShape(26.dp))
                    .semantics { contentDescription = "Map of the route" },
            ) {
                AndroidView(
                    factory = {
                        // The page must fill the frame. Left to wrap its content, a WebView gives
                        // the page 0 px of height, and the map is drawn into nothing.
                        web.apply {
                            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                        }
                    },
                    modifier = Modifier.fillMaxSize(),
                )
                // The stops and Google Maps still work without the drawing; say so plainly, with why.
                var slow by remember { mutableStateOf(false) }
                LaunchedEffect(Unit) {
                    delay(20_000)
                    slow = true
                }
                val note = when {
                    drawn.startsWith("error") -> "The map couldn't load just now (${drawn.removePrefix("error:").trim()}). The stops below and Google Maps still work."
                    slow && !drawn.startsWith("drawn") -> "The map is still loading. The stops below and Google Maps work now."
                    else -> null
                }
                note?.let {
                    Text(
                        it,
                        color = Rain.ink,
                        fontSize = 14.sp,
                        modifier = Modifier
                            .align(Alignment.Center)
                            .padding(24.dp)
                            .background(Rain.bg, RoundedCornerShape(14.dp))
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                    )
                }
            }
            plan?.let { p ->
                Column(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(max = 260.dp)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    p.stops.forEachIndexed { i, stop ->
                        Row(
                            Modifier.fillMaxWidth().heightIn(min = 56.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Box(Modifier.size(30.dp).clip(CircleShape).background(Go), contentAlignment = Alignment.Center) {
                                Text("${i + 1}", color = OnGo, fontWeight = Heavy, fontSize = 14.sp)
                            }
                            Column(Modifier.weight(1f)) {
                                Text(stop.name, color = Rain.ink, fontWeight = Heavy, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                // The task it's for, else where it is; never the name a second time.
                                val second = stop.taskTitle?.let { "For \"$it\"" }
                                    ?: stop.what.trim().takeUnless { it.isEmpty() || it.equals(stop.name.trim(), ignoreCase = true) }
                                second?.let {
                                    Text(it, color = Rain.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            }
                            Box(
                                Modifier
                                    .size(40.dp)
                                    .clip(CircleShape)
                                    .background(Rain.s1)
                                    .clickable { thread { Maps.drop(app, i) } }
                                    .semantics { contentDescription = "Take ${stop.name} off the route" },
                                contentAlignment = Alignment.Center,
                            ) {
                                androidx.compose.material3.Icon(RainIcons.Close, null, tint = Rain.ink, modifier = Modifier.size(18.dp))
                            }
                        }
                    }
                }
                Pill(
                    "Start in Google Maps",
                    { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Maps.directions(p))) } },
                    modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
                    icon = RainIcons.Pin,
                    height = 52.dp,
                )
            }
        }
    }
}

private fun summary(plan: RoutePlan): String {
    val distance = if (plan.meters < 1000u) "${plan.meters} m" else "%.1f km".format(plan.meters.toDouble() / 1000)
    val how = when (plan.mode) {
        "bike" -> "by bike"
        "foot" -> "on foot"
        else -> "by car"
    }
    val stops = plan.stops.size
    return "$stops stop${if (stops == 1) "" else "s"} · $distance $how · about ${plan.minutes} min" +
        if (plan.onRoads) "" else " (straight lines)"
}
