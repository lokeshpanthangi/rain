package saneai.rain.ui

import android.annotation.SuppressLint
import android.content.Intent
import android.util.Log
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
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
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
    val v = Maps.probe
    val kept = if (v < 2 || v == 5) remember { mapWeb(context) } else null
    LaunchedEffect(plan) { Maps.web?.get()?.evaluateJavascript("window.show && show(${Maps.json(plan)})", null) }
    DisposableEffect(Unit) { onDispose { kept?.destroy() } }

    val tickState = androidx.compose.runtime.remember { androidx.compose.runtime.mutableLongStateOf(0L) }
    if (v == 15) LaunchedEffect(Unit) { while (true) androidx.compose.runtime.withFrameNanos { tickState.longValue = it } }
    val sheet: @Composable () -> Unit = {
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
                    .then(if (v == 0 || v == 3 || v == 5) Modifier.clip(RoundedCornerShape(26.dp)) else Modifier)
                    .semantics { contentDescription = "Map of the route" }
                    .then(if (v == 15) Modifier.drawWithContent { tickState.longValue; drawContent() } else Modifier),
            ) {
                if (kept != null) {
                    AndroidView(factory = { kept }, modifier = Modifier.fillMaxSize())
                } else {
                    AndroidView(
                        factory = { ctx ->
                            mapWeb(ctx).also { w ->
                                if (v == 2 || v == 4 || v == 6) {
                                    val radius = 26f * ctx.resources.displayMetrics.density
                                    w.outlineProvider = object : android.view.ViewOutlineProvider() {
                                        override fun getOutline(view: android.view.View, outline: android.graphics.Outline) {
                                            outline.setRoundRect(0, 0, view.width, view.height, radius)
                                        }
                                    }
                                    w.clipToOutline = true
                                }
                                if (v == 4) w.setLayerType(android.view.View.LAYER_TYPE_HARDWARE, null)
                            }
                        },
                        onRelease = { it.destroy() },
                        modifier = Modifier.fillMaxSize(),
                    )
                }
                // The stops and Google Maps still work without the drawing; say so plainly.
                if (drawn.startsWith("error")) {
                    Text(
                        "The map couldn't load just now. The stops below and Google Maps still work.",
                        color = Rain.muted,
                        fontSize = 14.sp,
                        modifier = Modifier.align(Alignment.Center).padding(24.dp),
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
                                Text(
                                    stop.taskTitle?.let { "For \"$it\"" } ?: stop.what,
                                    color = Rain.muted,
                                    fontSize = 13.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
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
    if (v == 14) {
        Box(Modifier.fillMaxSize().clickable(interactionSource = androidx.compose.foundation.interaction.MutableInteractionSource(), indication = null) {}) {
            androidx.activity.compose.BackHandler { Maps.showing.value = false }
            sheet()
        }
    } else {
        Dialog(
            onDismissRequest = { Maps.showing.value = false },
            properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = v != 16),
        ) { sheet() }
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


@SuppressLint("SetJavaScriptEnabled")
internal fun mapWeb(context: android.content.Context): WebView {
    val loader = WebViewAssetLoader.Builder().addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(context)).build()
    return WebView(context).apply {
        settings.javaScriptEnabled = true
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        if (Maps.probe >= 5) settings.offscreenPreRaster = true
        if (Maps.probe == 7) settings.domStorageEnabled = true
        setBackgroundColor(0xFFE9EBE6.toInt())
        webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                loader.shouldInterceptRequest(request.url)

            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (request.url.host == "appassets.androidplatform.net") return false
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, request.url)) }
                return true
            }
        }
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
        when (Maps.probe) {
            8 -> loadDataWithBaseURL(
                null,
                "<html><body style='margin:0;background:#9fd36a'><div style='height:50%;background:#161814;color:#fff;font:700 40px sans-serif'>PLAIN PAGE</div></body></html>",
                "text/html", "utf-8", null,
            ).also { Maps.drawn.value = "drawn plain" }
            10 -> loadUrl("https://appassets.androidplatform.net/assets/map/index.html#nocanvas")
            else -> loadUrl("https://appassets.androidplatform.net/assets/map/index.html")
        }
    }
}
