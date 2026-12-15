package saneai.rain

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONObject
import org.json.JSONTokener
import uniffi.rain_core.BrowserCommand
import uniffi.rain_core.BrowserPage
import uniffi.rain_core.browserScript

/**
 * The phone's own browser, for the assistant to use: one WebView, kept apart
 * from the person's Chrome (its own cookies, which Settings can clear). The
 * core decides what may be done; this only does it. Commands come from the
 * chat's background thread and wait here for the page to settle.
 */
@SuppressLint("StaticFieldLeak")
object Browser {
    private val main = Handler(Looper.getMainLooper())
    private var view: WebView? = null
    @Volatile private var loading = false
    @Volatile private var loaded: CompletableFuture<Unit>? = null
    private val script by lazy { browserScript() }

    /** The browser has a page open: the chat shows a pill to watch it. */
    val active = MutableStateFlow(false)
    val url = MutableStateFlow("")
    val title = MutableStateFlow("")
    /** The person has taken over; the assistant waits. */
    val held = MutableStateFlow(false)
    /** The browser sheet is on screen. */
    val showing = MutableStateFlow(false)
    /** The assistant is acting in the browser right now. */
    val working = MutableStateFlow(false)

    /** The one WebView, made on the main thread on first use. */
    @SuppressLint("SetJavaScriptEnabled")
    fun webView(context: Context): WebView {
        view?.let { return it }
        val web = WebView(context.applicationContext)
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
            mediaPlaybackRequiresUserGesture = true
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            builtInZoomControls = true
            displayZoomControls = false
            loadWithOverviewMode = true
            useWideViewPort = true
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
        web.webViewClient = object : WebViewClient() {
            // Only web pages: no tel:, intent: or app links leave this browser.
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val scheme = request.url.scheme?.lowercase()
                return scheme != "http" && scheme != "https"
            }

            override fun onPageStarted(view: WebView, address: String?, favicon: Bitmap?) {
                loading = true
                url.value = address.orEmpty()
            }

            override fun onPageFinished(view: WebView, address: String?) {
                loading = false
                url.value = address.orEmpty()
                title.value = view.title.orEmpty()
                loaded?.complete(Unit)
            }
        }
        web.webChromeClient = object : WebChromeClient() {
            // No camera, microphone, location or files for pages.
            override fun onPermissionRequest(request: PermissionRequest) = request.deny()

            override fun onShowFileChooser(
                webView: WebView?,
                filePathCallback: ValueCallback<Array<android.net.Uri>>?,
                fileChooserParams: FileChooserParams?,
            ): Boolean {
                filePathCallback?.onReceiveValue(null)
                return true
            }

            override fun onReceivedTitle(view: WebView, text: String?) {
                title.value = text.orEmpty()
            }
        }
        sizeOffScreen(web, context)
        view = web
        return web
    }

    /** Off screen the page still needs a phone-sized window to lay out in. */
    private fun sizeOffScreen(web: WebView, context: Context) {
        if (web.parent != null) return
        val metrics = context.resources.displayMetrics
        val w = metrics.widthPixels.coerceAtLeast(720)
        val h = metrics.heightPixels.coerceAtLeast(1280)
        web.measure(
            View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
            View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY),
        )
        web.layout(0, 0, w, h)
    }

    /** The sheet let go of the WebView: keep it laid out for the next command. */
    fun detached(context: Context) {
        view?.let { web ->
            (web.parent as? ViewGroup)?.removeView(web)
            sizeOffScreen(web, context)
        }
    }

    /** Do one command from a background thread and return the page after it. */
    fun run(context: Context, command: BrowserCommand): BrowserPage {
        if (held.value) return page(held = true)
        if (Looper.myLooper() == Looper.getMainLooper()) return failed("The browser can't be used from here.")
        working.value = true
        try {
            when (command) {
                is BrowserCommand.Open -> {
                    val wait = CompletableFuture<Unit>()
                    onMain {
                        loaded = wait
                        webView(context).loadUrl(command.url)
                        active.value = true
                    } ?: return failed("The browser didn't start.")
                    if (!settle(wait)) return failed("The page took too long to load.")
                }
                BrowserCommand.Read -> {
                    if (view == null) return failed("No page is open. Open one first.")
                }
                is BrowserCommand.Tap -> act("window.__rain.tap(${quote(command.target)})")?.let { return it }
                is BrowserCommand.Type ->
                    act("window.__rain.type(${quote(command.target)}, ${quote(command.text)}, ${command.submit})")?.let { return it }
                is BrowserCommand.Scroll -> act("window.__rain.scroll(${command.down})")?.let { return it }
                BrowserCommand.Back -> {
                    val wait = CompletableFuture<Unit>()
                    val went = onMain {
                        val web = view
                        if (web != null && web.canGoBack()) {
                            loaded = wait
                            web.goBack()
                            true
                        } else {
                            false
                        }
                    }
                    if (went != true) return failed("There's no page to go back to.")
                    settle(wait)
                }
                BrowserCommand.Show -> {
                    if (view == null) return failed("No page is open. Open one first.")
                    showing.value = true
                }
            }
            return snapshot()
        } finally {
            working.value = false
        }
    }

    /** Run an action in the page, then wait for anything it set loading. */
    private fun act(js: String): BrowserPage? {
        if (view == null) return failed("No page is open. Open one first.")
        val wait = CompletableFuture<Unit>()
        onMain { loaded = wait }
        val answer = eval(js) ?: return failed("The page didn't answer.")
        answer.optString("error").takeIf { it.isNotEmpty() }?.let { return failed(it) }
        // A tap may start a new page a moment later.
        Thread.sleep(500)
        if (loading) settle(wait) else Thread.sleep(300)
        return null
    }

    /** Wait for a load to finish, then a moment for scripts to draw. */
    private fun settle(wait: CompletableFuture<Unit>): Boolean {
        val done = try {
            wait.get(20, TimeUnit.SECONDS)
            true
        } catch (_: Exception) {
            false
        }
        Thread.sleep(700)
        return done
    }

    private fun snapshot(): BrowserPage {
        val snap = eval("window.__rain.snap()") ?: return failed("The page couldn't be read.")
        val address = snap.optString("url").ifEmpty { url.value }
        val name = snap.optString("title").ifEmpty { title.value }
        url.value = address
        title.value = name
        return BrowserPage(address, name, snap.optString("text"), null, held.value)
    }

    /** Run script in the page (adding RAIN's helper first) and read its JSON. */
    private fun eval(js: String): JSONObject? {
        val raw = onMainAsync<String?> { done ->
            val web = view ?: return@onMainAsync done(null)
            web.evaluateJavascript("$script\n;$js") { done(it) }
        } ?: return null
        return try {
            val text = JSONTokener(raw).nextValue() as? String ?: return null
            JSONObject(text)
        } catch (_: Exception) {
            null
        }
    }

    private fun quote(text: String) = JSONObject.quote(text)

    private fun page(held: Boolean = false) =
        BrowserPage(url.value, title.value, "", null, held)

    private fun failed(reason: String) = BrowserPage(url.value, title.value, "", reason, held.value)

    /** Clear everything sites stored here: cookies, sign-ins, storage, cache. */
    fun clear() {
        main.post {
            CookieManager.getInstance().removeAllCookies(null)
            CookieManager.getInstance().flush()
            WebStorage.getInstance().deleteAllData()
            view?.apply {
                stopLoading()
                clearCache(true)
                clearHistory()
                clearFormData()
                loadUrl("about:blank")
            }
            url.value = ""
            title.value = ""
            active.value = false
            showing.value = false
            held.value = false
        }
    }

    /** Close the page; sign-ins stay until the person clears them. */
    fun close() {
        main.post {
            view?.apply {
                stopLoading()
                loadUrl("about:blank")
                clearHistory()
            }
            active.value = false
            showing.value = false
            held.value = false
        }
    }

    private fun <T> onMain(block: () -> T): T? = onMainAsync { done -> done(block()) }

    private fun <T> onMainAsync(block: (done: (T) -> Unit) -> Unit): T? {
        val result = CompletableFuture<T>()
        main.post {
            try {
                block { result.complete(it) }
            } catch (e: Exception) {
                result.completeExceptionally(e)
            }
        }
        return try {
            result.get(20, TimeUnit.SECONDS)
        } catch (_: Exception) {
            null
        }
    }
}
