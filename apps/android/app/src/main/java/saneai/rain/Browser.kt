package saneai.rain

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import android.view.ViewGroup
import android.app.Activity
import android.content.MutableContextWrapper
import android.webkit.CookieManager
import android.webkit.PermissionRequest
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONObject
import org.json.JSONTokener
import uniffi.rain_core.BrowserCommand
import uniffi.rain_core.BrowserPage
import uniffi.rain_core.SignInCode
import uniffi.rain_core.browserScript
import uniffi.rain_core.browserStartScript
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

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
    @Volatile private var lastUse = 0L
    private var appContext: Context? = null

    /** Ten idle minutes and the WebView is let go; sign-ins stay on disk. */
    private const val IDLE_MS = 10 * 60 * 1000L
    /** A window a page opens this soon after one of our taps counts as that tap's. */
    private const val POPUP_WINDOW_MS = 5_000L

    @Volatile private var lastTapAt = 0L
    private const val SITES = "browser.sites"
    private const val DESKTOP = "browser.desktop"

    /** Sites the person asked to see as their desktop pages (Desktop view in the ... menu). */
    val desktopSites = MutableStateFlow<Set<String>>(emptySet())

    /** Sites that keep a sign-in or cookies here, for Connections. */
    val sites = MutableStateFlow<List<String>>(emptyList())

    /** The browser has a page open: the chat shows a pill to watch it. */
    val active = MutableStateFlow(false)
    val url = MutableStateFlow("")
    val title = MutableStateFlow("")
    /** The person has taken over; the assistant waits. */
    val held = MutableStateFlow(false)
    /** The assistant tried to act while the person held the browser, so a task is paused. */
    private val paused = MutableStateFlow(false)
    /** Fires when the person hands back a browser the assistant was waiting on. */
    val handedBack = kotlinx.coroutines.flow.MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** The person is done: the browser is the assistant's again, and a paused task goes on. */
    fun handBack() {
        held.value = false
        // Minimise: the page stays open for the assistant, the chat comes back.
        showing.value = false
        if (paused.value) {
            paused.value = false
            handedBack.tryEmit(Unit)
        }
    }
    /** The browser sheet is on screen. */
    val showing = MutableStateFlow(false)

    /** The colour of the space Mira is working for, so the browser glows in it. */
    val space = MutableStateFlow<String?>(null)

    /** The person opened the browser themselves, from the button by the tabs. */
    @Volatile var own = false

    /**
     * Open the browser for the person to see, in watch mode: the page takes
     * no touches until they tap Take control. With nothing open it starts on
     * a search page.
     */
    fun openForPerson(context: Context) {
        // The browser always opens to watch. Only Take control lets the
        // person's touches reach the page (Nani, Dec 15).
        if (!working.value) {
            own = true
            if (!active.value || url.value.isBlank() || url.value == "about:blank") {
                go(webView(context), START)
                active.value = true
            }
        }
        showing.value = true
    }

    /** The person typed an address or words into the bar. */
    fun visit(context: Context, text: String) {
        val t = text.trim()
        if (t.isEmpty()) return
        val target = when {
            t.startsWith("https://") || t.startsWith("http://") -> t
            ' ' !in t && '.' in t && !t.endsWith('.') -> "https://$t"
            else -> "https://www.google.com/search?q=" + java.net.URLEncoder.encode(t, "UTF-8")
        }
        go(webView(context), target)
        active.value = true
    }

    fun goBack() {
        view?.let { if (it.canGoBack()) it.goBack() }
    }

    /** The sheet closed: a browser the person opened goes back to being Mira's. */
    fun sheetClosed() {
        if (own) {
            own = false
            handBack()
        } else {
            showing.value = false
        }
    }

    private const val START = "https://www.google.com/"

    /** A login the person just typed, which RAIN offers to save. */
    data class Offer(val host: String, val user: String, val pass: String)
    val offer = MutableStateFlow<Offer?>(null)

    /** What the page asks for: "pw" (a password box), "user" (a name or email first), or "". */
    val loginForm = MutableStateFlow("")

    /** Saved logins for the page on screen (site and name only). */
    val loginsHere = MutableStateFlow<List<Logins.Saved>>(emptyList())

    /** The login just filled, shown for a moment so the person sees what went in. */
    val filled = MutableStateFlow<String?>(null)

    /**
     * A sign-in started in this browser: its site and when (unix seconds).
     * Codes count only for that site and for five minutes after.
     */
    @Volatile private var signIn: Pair<String, Long>? = null
    @Volatile private var codeWatch: Thread? = null
    @Volatile private var codeDone = false

    /** A code found for a page that makes an account: it waits for the person's tap. */
    val codeOffer = MutableStateFlow<SignInCode?>(null)

    private fun nowSeconds() = System.currentTimeMillis() / 1000

    /** Marks a sign-in on the page on screen as started now. */
    private fun startedHere() {
        val site = Logins.siteOf(view?.url.orEmpty()) ?: return
        val last = signIn
        if (last != null && same(last.first, site) && nowSeconds() - last.second < 120) return
        signIn = site to nowSeconds()
        codeDone = false
    }

    /** Two hosts of one site: "accounts.amazon.in" and "amazon.in". */
    private fun same(a: String, b: String): Boolean {
        fun root(h: String): String {
            val parts = h.lowercase().removePrefix("www.").split('.')
            val two = parts.takeLast(2).joinToString(".")
            return if (parts.size >= 3 && two in setOf("co.in", "net.in", "org.in", "co.uk", "com.au")) parts.takeLast(3).joinToString(".") else two
        }
        return root(a) == root(b)
    }

    /**
     * The page asks for a one-time code during a sign-in started here: look for
     * the site's own code, in texts (when the person lets RAIN read them, or
     * with Android's one-message consent) and in linked mail. Never stored.
     */
    private fun watchForCode(kind: String) {
        val (site, since) = signIn ?: return
        val here = Logins.siteOf(view?.url.orEmpty()) ?: return
        if (!same(site, here) || codeDone || nowSeconds() - since > 300) return
        if (codeWatch?.isAlive == true) return
        val app = appContext as? RainApp ?: return
        if (!Phone.canReadTexts(app)) SmsConsent.start(app, here)
        codeWatch = Thread {
            while (!codeDone && nowSeconds() - since <= 300 && signIn?.first == site) {
                val found = runCatching { app.core.signInCode(AppTools.quiet(app), here, since) }.getOrNull()
                if (found != null) { codeFound(found, kind); break }
                Thread.sleep(4_000)
            }
        }.apply { isDaemon = true; name = "rain-code"; start() }
    }

    /**
     * RAIN's own box for a password or a sign-in code that the assistant asked
     * for. What the person types goes into the page and nowhere else: the
     * assistant only hears that it was typed.
     */
    class SecretAsk(val kind: String, val site: String) {
        internal val answer = CompletableFuture<String?>()
    }

    val secretAsk = MutableStateFlow<SecretAsk?>(null)

    /** The person typed it, or closed the box (null). */
    fun answerSecret(ask: SecretAsk, value: String?) {
        if (secretAsk.value === ask) secretAsk.value = null
        ask.answer.complete(value?.takeIf { it.isNotEmpty() })
    }

    private fun fillSecret(target: String, kind: String, site: String): BrowserPage? {
        if (view == null) return failed("No page is open. Open one first.")
        val ask = SecretAsk(kind, site)
        if (kind == "code") {
            // The site's text can fill it too, with Android's one-message consent.
            // The page's address is read on the main thread: a WebView called
            // from any other thread throws, and that ended the whole reply.
            onMain {
                startedHere()
                codeDone = false
                watchForCode("")
            }
        }
        secretAsk.value = ask
        val value = try {
            ask.answer.get(5, TimeUnit.MINUTES)
        } catch (e: Exception) {
            null
        } finally {
            if (secretAsk.value === ask) secretAsk.value = null
        }
        if (value == null) {
            return failed("The person closed RAIN's box without typing it, so nothing went in. Ask them in one line whether to try again.")
        }
        if (kind == "code") codeDone = true
        val wait = CompletableFuture<Unit>()
        onMain { loaded = wait }
        var done = false
        if (kind == "code") {
            val got = onMainAsync<String?> { back ->
                val web = view ?: return@onMainAsync back(null)
                web.evaluateJavascript(LoginScripts.FILL_CODE.replace("__CODE__", JSONObject.quote(value))) { back(it) }
            }
            done = got?.contains("filled") == true
        }
        if (!done) {
            val put = eval("window.__rain.secret(${quote(target)}, ${quote(value)})") ?: return failed("The page didn't answer.")
            put.optString("error").takeIf { it.isNotEmpty() }?.let { return failed(it) }
        }
        dropKeyboard()
        afterAct(wait)
        return null
    }

    /** A code arrived. On a sign-in it goes in at once; where an account would be made, the person taps first. */
    fun codeFound(code: SignInCode, kind: String = "") {
        // RAIN's own code box is open: the code answers it.
        secretAsk.value?.takeIf { it.kind == "code" }?.let { answerSecret(it, code.code); return }
        main.post {
            if (codeDone) return@post
            val web = view ?: return@post
            web.evaluateJavascript(LoginScripts.CODE_BOX) { got ->
                val box = got?.trim('"').orEmpty()
                when {
                    box.isEmpty() -> Unit
                    box == "signup" || kind == "signup" -> codeOffer.value = code
                    else -> fillCode(code)
                }
            }
        }
    }

    /** Fill a found code into the page, and show who sent it. The code is kept nowhere. */
    fun fillCode(code: SignInCode) {
        main.post {
            val web = view ?: return@post
            codeOffer.value = null
            codeDone = true
            web.evaluateJavascript(LoginScripts.FILL_CODE.replace("__CODE__", JSONObject.quote(code.code))) {
                filled.value = "the code from " + code.from
                main.postDelayed({ filled.value = null }, 3_000)
            }
        }
    }

    fun dropCode() {
        codeOffer.value = null
        codeDone = true
    }

    /**
     * The app's screen, so the page can use the phone's autofill (Google,
     * 1Password and the like), which needs a screen to show its suggestions.
     */
    private var host: java.lang.ref.WeakReference<Activity>? = null

    fun attachActivity(activity: Activity) {
        host = java.lang.ref.WeakReference(activity)
        (view?.context as? MutableContextWrapper)?.let { if (it.baseContext !is Activity) it.baseContext = activity }
    }

    fun activityGone(activity: Activity) {
        if (host?.get() === activity) host = null
        view?.let { web ->
            if (web.parent != null && web.translationX != 0f) {
                (web.parent as? ViewGroup)?.removeView(web)
                sizeOffScreen(web, activity.applicationContext)
            }
        }
        (view?.context as? MutableContextWrapper)?.let { if (it.baseContext === activity) it.baseContext = activity.applicationContext }
    }

    /** Fill a saved login into the page. The person asked for it; the model never sees it. */
    fun fill(login: Logins.Saved) {
        main.post {
            val web = view ?: return@post
            val match = Logins.forPage(web.url.orEmpty()).firstOrNull { it.host == login.host && it.user == login.user } ?: return@post
            held.value = true
            val js = LoginScripts.FILL.replace("__USER__", JSONObject.quote(match.user)).replace("__PASS__", JSONObject.quote(match.pass))
            startedHere()
            web.evaluateJavascript(js) {
                filled.value = match.user.ifBlank { match.host }
                main.postDelayed({ filled.value = null }, 2_500)
                check()
            }
        }
    }

    fun saveOffer() {
        val o = offer.value ?: return
        Logins.save(o.host, o.user, o.pass)
        offer.value = null
        check()
    }

    fun dropOffer() { offer.value = null }

    /** Looks at the page for a login form, and at the saved logins for it. */
    private fun check() {
        val web = view ?: return
        val address = web.url.orEmpty()
        loginsHere.value = Logins.forPage(address).map { Logins.Saved(it.host, it.user) }
        if (Logins.siteOf(address) == null) { loginForm.value = ""; return }
        web.evaluateJavascript(LoginScripts.DETECT) { got -> loginForm.value = got?.trim('"').orEmpty() }
        web.evaluateJavascript(LoginScripts.WATCH, null)
        if (signIn != null) web.evaluateJavascript(LoginScripts.CODE_BOX) { got ->
            val kind = got?.trim('"').orEmpty()
            if (kind.isNotEmpty()) watchForCode(kind)
        }
    }

    /** Called by the page when a login form is sent; it counts only while the person has the browser. */
    private class Bridge {
        fun offer(user: String?, pass: String?) {
            val p = pass.orEmpty()
            if (p.isEmpty() || p.length > 200) return
            main.post {
                // Only the person's own typing: the assistant never types passwords.
                if (!held.value) return@post
                val site = Logins.siteOf(view?.url.orEmpty()) ?: return@post
                val u = user.orEmpty().trim().take(200)
                if (Logins.has(site, u, p)) return@post
                Browser.offer.value = Offer(site, u, p)
            }
        }

        fun form(kind: String?) {
            main.post {
                Browser.loginForm.value = kind.orEmpty().take(8)
                // A code box can appear without a new page.
                if (signIn != null) view?.evaluateJavascript(LoginScripts.CODE_BOX) { got ->
                    val k = got?.trim('"').orEmpty()
                    if (k.isNotEmpty()) watchForCode(k)
                }
            }
        }

        /** A login form was sent on this page. */
        fun started() {
            main.post { startedHere() }
        }
    }
    /** The assistant is acting in the browser right now. */
    val working = MutableStateFlow(false)

    /**
     * What plays on the page (a song, a video), by its title; null when
     * nothing does. While something plays, the page stays open and in a
     * window, and RAIN keeps running with the app closed.
     */
    val playing = MutableStateFlow<String?>(null)

    private fun mediaNow(title: String?) {
        if (playing.value == title) return
        playing.value = title
        (appContext as? RainApp)?.let { Work.mediaChanged(it, title) }
        if (title == null) {
            lastUse = System.currentTimeMillis()
            main.removeCallbacks(unpark)
            main.postDelayed(unpark, PARK_MS)
            main.removeCallbacks(letGo)
            main.postDelayed(letGo, IDLE_MS)
        }
    }

    /** Pause on the live pill: stop what plays on the page. */
    fun pauseMedia() {
        main.post {
            view?.evaluateJavascript("document.querySelectorAll('video,audio').forEach(function(m){try{m.pause()}catch(e){}})", null)
        }
    }

    /**
     * A WebView that keeps behaving as on screen when RAIN goes to the
     * background: the page isn't told it was hidden, so a song or video keeps
     * playing and Mira's work goes on at full speed.
     */
    private class KeptWebView(context: Context) : WebView(context) {
        override fun onWindowVisibilityChanged(visibility: Int) {
            if (visibility != View.GONE) super.onWindowVisibilityChanged(View.VISIBLE)
        }
    }

    /** The one WebView, made on the main thread on first use. */
    @SuppressLint("SetJavaScriptEnabled")
    fun webView(context: Context): WebView {
        view?.let { return it }
        appContext = context.applicationContext
        loadSites(context)
        Logins.init(context)
        val web: WebView = KeptWebView(MutableContextWrapper(host?.get() ?: context.applicationContext))
        web.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_YES
        // The login helper talks back only from the top page itself, never
        // from a frame inside it (ads, widgets), and only for the page shown.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            val bridge = Bridge()
            WebViewCompat.addWebMessageListener(web, "RainLogins", setOf("*")) { _, message, origin, isMainFrame, _ ->
                if (!isMainFrame) return@addWebMessageListener
                val here = runCatching { android.net.Uri.parse(web.url.orEmpty()) }.getOrNull()
                if (here == null || origin.scheme != "https" || here.scheme != origin.scheme || here.host != origin.host) return@addWebMessageListener
                val parts = runCatching { org.json.JSONArray(message.data.orEmpty().take(1000)) }.getOrNull() ?: return@addWebMessageListener
                when (parts.optString(0)) {
                    "offer" -> bridge.offer(parts.optString(1), parts.optString(2))
                    "form" -> bridge.form(parts.optString(1))
                    "started" -> bridge.started()
                    "media" -> {
                        val on = parts.optString(1) == "1"
                        val name = parts.optString(2).trim().take(120)
                        val site = here.host.orEmpty().removePrefix("www.")
                        main.post { mediaNow(if (on) name.ifBlank { site } else null) }
                    }
                }
            }
        }
        // Before each page's own scripts: note what it listens to taps on.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            runCatching { WebViewCompat.addDocumentStartJavaScript(web, browserStartScript(), setOf("*")) }
            runCatching { WebViewCompat.addDocumentStartJavaScript(web, KEEP_PLAYING, setOf("*")) }
        }
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
            mediaPlaybackRequiresUserGesture = true
            // Book and Pay buttons often open the next step as a new window:
            // that window becomes the page here (see onCreateWindow).
            javaScriptCanOpenWindowsAutomatically = true
            setSupportMultipleWindows(true)
            builtInZoomControls = true
            displayZoomControls = false
            loadWithOverviewMode = true
            useWideViewPort = true
            // Pictures only when the person watches: reads come back faster.
            blockNetworkImage = !showing.value
            loadsImagesAutomatically = true
            offscreenPreRaster = true
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
        web.webViewClient = object : WebViewClient() {
            // Only web pages: no tel:, intent: or app links leave this browser.
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                val scheme = request.url.scheme?.lowercase()
                if (scheme != "http" && scheme != "https") return true
                // A link to a site with Desktop view on (or off) loads again with the right agent.
                if (request.isForMainFrame && request.method.equals("GET", ignoreCase = true) && agentFor(view, request.url.toString())) {
                    view.loadUrl(request.url.toString())
                    return true
                }
                return false
            }

            // While nobody watches, fonts, video, sound and ad servers are skipped.
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                if (showing.value || request.isForMainFrame) return null
                return if (Lean.skip(request.url, request.requestHeaders["Accept"])) Lean.empty() else null
            }

            override fun onPageStarted(view: WebView, address: String?, favicon: Bitmap?) {
                loading = true
                url.value = address.orEmpty()
            }

            // The new page is on screen: enough to start reading it.
            override fun onPageCommitVisible(view: WebView, address: String?) {
                loaded?.complete(Unit)
            }

            override fun onPageFinished(view: WebView, address: String?) {
                loading = false
                url.value = address.orEmpty()
                title.value = view.title.orEmpty()
                loaded?.complete(Unit)
                offer.value = null
                check()
                remember(view.context, address.orEmpty())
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

            // A new window from a tap (target=_blank, window.open) opens here,
            // in the same page, so Mira and the person keep one page. Windows a
            // page opens with no tap (pop-up ads) are dropped.
            override fun onCreateWindow(view: WebView, isDialog: Boolean, isUserGesture: Boolean, resultMsg: android.os.Message): Boolean {
                if (!isUserGesture && System.currentTimeMillis() - lastTapAt > POPUP_WINDOW_MS) return false
                val transport = resultMsg.obj as? WebView.WebViewTransport ?: return false
                val popup = WebView(view.context)
                popup.settings.javaScriptEnabled = false
                popup.webViewClient = object : WebViewClient() {
                    private var done = false

                    private fun take(address: android.net.Uri?): Boolean {
                        val scheme = address?.scheme?.lowercase()
                        if (done || (scheme != "http" && scheme != "https")) return true
                        done = true
                        go(view, address.toString())
                        main.post { popup.stopLoading(); popup.destroy() }
                        return true
                    }

                    override fun shouldOverrideUrlLoading(v: WebView, request: WebResourceRequest) = take(request.url)

                    override fun onPageStarted(v: WebView, address: String?, favicon: Bitmap?) {
                        if (address != null && address != "about:blank") take(android.net.Uri.parse(address))
                    }
                }
                transport.webView = popup
                resultMsg.sendToTarget()
                return true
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
            // Still playing: it waits in the app's window, off to the side, and keeps going.
            if (playing.value != null) {
                park(web)
                if (web.parent != null) return
            }
            sizeOffScreen(web, context)
        }
    }

    /** Do one command from a background thread and return the page after it. */
    fun run(context: Context, command: BrowserCommand): BrowserPage {
        // Closing works even while the person holds the browser: they asked for it.
        if (command is BrowserCommand.Close) {
            close()
            return BrowserPage("", "", "", null, false)
        }
        if (held.value) {
            paused.value = true
            return page(held = true)
        }
        if (Looper.myLooper() == Looper.getMainLooper()) return failed("The browser can't be used from here.")
        working.value = true
        lastUse = System.currentTimeMillis()
        onMain { view?.let { park(it) } }
        try {
            when (command) {
                is BrowserCommand.Open -> {
                    val wait = CompletableFuture<Unit>()
                    onMain {
                        loaded = wait
                        go(webView(context), command.url)
                        active.value = true
                    } ?: return failed("The browser didn't start.")
                    if (!settle(wait)) return failed("The page took too long to load.")
                }
                BrowserCommand.Read -> {
                    if (view == null) return failed("No page is open. Open one first.")
                }
                is BrowserCommand.Tap -> tapLikeAPerson(command.target)?.let { return it }
                is BrowserCommand.Type -> typeLikeAPerson(command.target, command.text, command.submit)?.let { return it }
                is BrowserCommand.Secret -> fillSecret(command.target, command.kind, command.site)?.let { return it }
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
                BrowserCommand.Close -> Unit
            }
            return snapshot()
        } catch (e: Exception) {
            // A slip in the browser is the step's error, never the end of the reply.
            Log.w("RAIN-BROWSER", "browser step failed", e)
            return failed("The browser couldn't finish that step. Read the page and try again.")
        } finally {
            working.value = false
            lastUse = System.currentTimeMillis()
            main.removeCallbacks(letGo)
            main.postDelayed(letGo, IDLE_MS)
            main.removeCallbacks(unpark)
            main.postDelayed(unpark, PARK_MS)
        }
    }

    /**
     * While Mira acts and the sheet is closed, the page waits in the app's own
     * window, off to the side where nobody sees it: attached to a window, it
     * takes real taps and keys like a page on screen. It never takes the
     * keyboard, autofill or screen-reader focus there.
     */
    private fun park(web: WebView) {
        if (web.parent != null) return
        val activity = host?.get() ?: return
        if (activity.isFinishing || activity.isDestroyed) return
        val root = activity.findViewById<ViewGroup>(android.R.id.content) ?: return
        val m = activity.resources.displayMetrics
        val w = m.widthPixels.coerceAtLeast(720)
        val h = m.heightPixels.coerceAtLeast(1280)
        web.isFocusable = false
        web.isFocusableInTouchMode = false
        web.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        web.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        web.translationX = -2f * w
        root.addView(web, 0, FrameLayout.LayoutParams(w, h))
    }

    /** Half a minute after Mira's last step, the parked page leaves the window. */
    private const val PARK_MS = 30_000L
    private val unpark = Runnable {
        val web = view ?: return@Runnable
        if (working.value || showing.value || playing.value != null || web.translationX == 0f) return@Runnable
        (web.parent as? ViewGroup)?.removeView(web)
        appContext?.let { sizeOffScreen(web, it) }
    }

    /** The sheet takes the page: it is the person's to see, touch and autofill again. */
    @SuppressLint("ClickableViewAccessibility")
    fun forSheet(web: WebView) {
        main.removeCallbacks(unpark)
        (web.parent as? ViewGroup)?.removeView(web)
        web.translationX = 0f
        web.isFocusable = true
        web.isFocusableInTouchMode = true
        web.importantForAutofill = View.IMPORTANT_FOR_AUTOFILL_YES
        web.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        // Watching: the person's taps and scrolls never reach the page until
        // they take control. Mira's own taps are marked and always go through.
        web.setOnTouchListener { _, _ -> !held.value && !ours }
    }

    /** True while one of Mira's own taps is being delivered to the page. */
    @Volatile private var ours = false

    /** Real taps and keys reach the page only while it is in a window people can see. */
    private fun canTouch(): Boolean = onMain {
        val web = view
        web != null && web.isAttachedToWindow && web.windowVisibility == View.VISIBLE && web.width > 0 && web.height > 0
    } == true

    /** A finger's tap at a point given as parts (0 to 1) of the page's window. */
    private fun touch(fx: Double, fy: Double): Boolean {
        val down = onMain {
            val web = view ?: return@onMain null
            val x = (fx * web.width).toFloat()
            val y = (fy * web.height).toFloat()
            val t = SystemClock.uptimeMillis()
            val e = MotionEvent.obtain(t, t, MotionEvent.ACTION_DOWN, x, y, 0)
            e.source = InputDevice.SOURCE_TOUCHSCREEN
            ours = true
            try { web.dispatchTouchEvent(e) } finally { ours = false }
            e.recycle()
            Triple(t, x, y)
        } ?: return false
        Thread.sleep(70)
        onMain {
            val web = view ?: return@onMain
            val e = MotionEvent.obtain(down.first, SystemClock.uptimeMillis(), MotionEvent.ACTION_UP, down.second, down.third, 0)
            e.source = InputDevice.SOURCE_TOUCHSCREEN
            ours = true
            try { web.dispatchTouchEvent(e) } finally { ours = false }
            e.recycle()
        }
        return true
    }

    /** One character as a keyboard sends it; false when no key makes it. */
    private val keys by lazy { KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD) }

    private fun press(c: Char): Boolean {
        val events = keys.getEvents(charArrayOf(c)) ?: return false
        return onMain {
            val web = view ?: return@onMain false
            for (e in events) web.dispatchKeyEvent(e)
            true
        } == true
    }

    private fun pressKey(code: Int) {
        onMain {
            val web = view ?: return@onMain
            val t = SystemClock.uptimeMillis()
            web.dispatchKeyEvent(KeyEvent(t, t, KeyEvent.ACTION_DOWN, code, 0))
            web.dispatchKeyEvent(KeyEvent(t, t + 30, KeyEvent.ACTION_UP, code, 0))
        }
    }

    /** Mira's typing never leaves the phone's keyboard up over the chat. */
    private fun dropKeyboard() {
        if (held.value) return
        onMain {
            val web = view ?: return@onMain
            val imm = web.context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
            imm?.hideSoftInputFromWindow(web.windowToken, 0)
        }
    }

    /** Where a control is drawn, scrolled into view, or the page's reason it can't be found. */
    private fun spot(target: String): Pair<JSONObject?, String?> {
        val at = eval("window.__rain.where(${quote(target)})") ?: return null to "The page didn't answer."
        at.optString("error").takeIf { it.isNotEmpty() }?.let { return null to it }
        return at to null
    }

    /**
     * Tap like a person: a real finger on the control's middle when the page
     * is in a window, else the page's own tap. Then wait for what it opens.
     */
    private fun tapLikeAPerson(target: String): BrowserPage? {
        if (view == null) return failed("No page is open. Open one first.")
        val wait = CompletableFuture<Unit>()
        onMain { loaded = wait }
        val (at, error) = spot(target)
        if (at == null) return failed(error ?: "That control is gone. Read the page again.")
        val real = canTouch() && at.optBoolean("inView") && !at.optBoolean("covered") && !at.optBoolean("select")
        lastTapAt = System.currentTimeMillis()
        if (real) {
            touch(at.getDouble("x"), at.getDouble("y"))
            dropKeyboard()
        } else {
            val answer = eval("window.__rain.tap(${quote(target)})") ?: return failed("The page didn't answer.")
            answer.optString("error").takeIf { it.isNotEmpty() }?.let { return failed(it) }
        }
        afterAct(wait)
        return null
    }

    /**
     * Type like a person: tap the box (or what opens it), then send each
     * letter as a key, so search boxes and suggestion lists react as they
     * would to a thumb. If the page didn't take the keys, the page's own
     * typing goes in, and as a last resort the whole value at once.
     */
    private fun typeLikeAPerson(target: String, text: String, submit: Boolean): BrowserPage? {
        if (view == null) return failed("No page is open. Open one first.")
        val wait = CompletableFuture<Unit>()
        onMain { loaded = wait }
        val (at, error) = spot(target)
        if (at == null) return failed(error ?: "That box is gone. Read the page again.")
        val real = canTouch() && at.optBoolean("inView") && !at.optBoolean("covered") && !at.optBoolean("select")
        if (!real) {
            return act("window.__rain.type(${quote(target)}, ${quote(text)}, $submit)")
        }
        touch(at.getDouble("x"), at.getDouble("y"))
        Thread.sleep(250)
        ready()
        val box = eval("window.__rain.focusFor(${quote(target)})") ?: return failed("The page didn't answer.")
        box.optString("error").takeIf { it.isNotEmpty() }?.let { dropKeyboard(); return failed(it) }
        if (box.optBoolean("select")) {
            dropKeyboard()
            val picked = eval("window.__rain.pick(${quote(text)})") ?: return failed("The page didn't answer.")
            picked.optString("error").takeIf { it.isNotEmpty() }?.let { return failed(it) }
            afterAct(wait)
            return null
        }
        // Keys, a letter at a time, as a person types; long text goes in at the end in one go.
        val byKey = text.take(60)
        for (c in byKey) {
            if (!press(c)) eval("window.__rain.key(${quote(c.toString())})")
            Thread.sleep(35)
        }
        if (text.length > byKey.length) eval("(function(){var t=${quote(text.drop(60))};for(var i=0;i<t.length;i++)window.__rain.key(t.charAt(i));return '{}';})()")
        Thread.sleep(120)
        val landed = eval("window.__rain.took(${quote(text)})")?.optBoolean("ok") == true
        if (!landed) {
            // The keys didn't land: select again and let the page type.
            eval("window.__rain.focusFor(${quote(target)})")
            eval("(function(){var t=${quote(text)};for(var i=0;i<t.length;i++)window.__rain.key(t.charAt(i));return '{}';})()")
            if (eval("window.__rain.took(${quote(text)})")?.optBoolean("ok") != true) eval("window.__rain.fill(${quote(text)})")
        }
        if (submit) {
            // Enter the way the text went in: a real key after real keys, else the page's own.
            if (landed) pressKey(KeyEvent.KEYCODE_ENTER) else eval("window.__rain.enter()")
        }
        dropKeyboard()
        afterAct(wait)
        return null
    }

    /** After a tap or typing: wait for a new page, or for this one to settle. */
    private fun afterAct(wait: CompletableFuture<Unit>) {
        for (i in 0 until 5) {
            if (loading) break
            Thread.sleep(60)
        }
        if (loading) settle(wait) else ready()
        // Suggestion lists and panels often draw a moment later.
        Thread.sleep(200)
        ready()
    }

    /** Run an action in the page, then wait for anything it set loading. */
    private fun act(js: String): BrowserPage? {
        if (view == null) return failed("No page is open. Open one first.")
        val wait = CompletableFuture<Unit>()
        onMain { loaded = wait }
        val answer = eval(js) ?: return failed("The page didn't answer.")
        answer.optString("error").takeIf { it.isNotEmpty() }?.let { return failed(it) }
        // A tap may start a new page a moment later.
        for (i in 0 until 5) {
            if (loading) break
            Thread.sleep(60)
        }
        if (loading) settle(wait) else ready()
        return null
    }

    /** Wait for the new page to show, then for its text to stop changing. */
    private fun settle(wait: CompletableFuture<Unit>): Boolean {
        val done = try {
            wait.get(20, TimeUnit.SECONDS)
            true
        } catch (_: Exception) {
            false
        }
        ready()
        return done
    }

    /**
     * Pages built by scripts keep drawing after they show. Look every 120 ms
     * and go on once the text is the same twice, or after 1.5 seconds.
     */
    private fun ready() {
        var last = -1
        val until = System.currentTimeMillis() + 1_500
        while (System.currentTimeMillis() < until) {
            val now = onMainAsync<String?> { done ->
                val web = view ?: return@onMainAsync done(null)
                web.evaluateJavascript(
                    "(document.readyState=='loading'?-1:(document.body?document.body.innerText.length:0))",
                ) { done(it) }
            }?.toIntOrNull() ?: return
            if (now >= 0 && now == last) return
            last = now
            Thread.sleep(120)
        }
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

    /** Lets the idle WebView go to free memory. Cookies and sign-ins stay. */
    private val letGo = Runnable {
        if (System.currentTimeMillis() - lastUse < IDLE_MS || showing.value || held.value || working.value || playing.value != null) return@Runnable
        view?.apply {
            stopLoading()
            (parent as? ViewGroup)?.removeView(this)
            destroy()
        }
        view = null
        active.value = false
        mediaNow(null)
    }

    /** Sites that refuse to sign people in inside an app's browser. */
    fun refusesSignIn(address: String): Boolean {
        val site = host(address)
        return site == "accounts.google.com" || site.endsWith(".accounts.google.com")
    }

    /** Pictures load once the person watches. */
    fun watching(on: Boolean) {
        main.post { view?.settings?.blockNetworkImage = !on }
    }

    /**
     * Loads the browser engine ahead of need, without making a page, so the
     * first page Mira opens skips the engine's cold start.
     */
    fun warm(context: Context) {
        val app = context.applicationContext
        main.postDelayed({ runCatching { android.webkit.WebSettings.getDefaultUserAgent(app) } }, 2_000)
    }

    private fun host(address: String): String =
        runCatching { android.net.Uri.parse(address).host.orEmpty().removePrefix("www.") }.getOrDefault("")

    fun loadSites(context: Context) {
        appContext = context.applicationContext
        sites.value = context.getSharedPreferences(SITES, Context.MODE_PRIVATE)
            .getStringSet("hosts", emptySet()).orEmpty().sorted()
        desktopSites.value = context.getSharedPreferences(DESKTOP, Context.MODE_PRIVATE)
            .getStringSet("hosts", emptySet()).orEmpty().toSet()
    }

    /** Loads an address with the agent its site wants: phone, or desktop. */
    private fun go(web: WebView, address: String) {
        agentFor(web, address)
        web.loadUrl(address)
    }

    /**
     * Sets the browser's agent for the site about to load: a desktop Chrome for
     * sites in Desktop view, the phone's own otherwise. True if it changed.
     */
    private fun agentFor(web: WebView, address: String): Boolean {
        val phone = runCatching { android.webkit.WebSettings.getDefaultUserAgent(web.context) }.getOrNull() ?: return false
        val want = if (host(address) in desktopSites.value) desktopAgent(phone) else phone
        if (web.settings.userAgentString == want) return false
        web.settings.userAgentString = want
        return true
    }

    /** The same Chrome, telling sites it runs on a computer. */
    internal fun desktopAgent(phone: String): String {
        val chrome = Regex("Chrome/[0-9.]+").find(phone)?.value ?: "Chrome/131.0.0.0"
        return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) $chrome Safari/537.36"
    }

    /** Desktop view on or off for the open site; remembered for that site. */
    fun toggleDesktop(context: Context) {
        val site = host(url.value)
        if (site.isEmpty()) return
        val next = if (site in desktopSites.value) desktopSites.value - site else desktopSites.value + site
        desktopSites.value = next
        context.getSharedPreferences(DESKTOP, Context.MODE_PRIVATE).edit().putStringSet("hosts", next).apply()
        view?.let { web ->
            agentFor(web, url.value)
            web.reload()
        }
    }

    /** Notes a site that keeps cookies here, and saves them to disk now. */
    private fun remember(context: Context, address: String) {
        val cookies = CookieManager.getInstance()
        cookies.flush()
        val site = host(address)
        if (site.isEmpty() || cookies.getCookie(address).isNullOrEmpty() || site in sites.value) return
        val next = (sites.value + site).sorted()
        sites.value = next
        context.getSharedPreferences(SITES, Context.MODE_PRIVATE).edit().putStringSet("hosts", next.toSet()).apply()
    }

    /** Signs out of one site: its cookies and stored data go. */
    fun forget(context: Context, site: String) {
        main.post {
            val cookies = CookieManager.getInstance()
            for (address in listOf("https://$site", "https://www.$site", "http://$site")) {
                val names = cookies.getCookie(address).orEmpty().split(";").map { it.substringBefore("=").trim() }.filter { it.isNotEmpty() }
                for (name in names) {
                    for (domain in listOf("", "; Domain=$site", "; Domain=.$site")) {
                        cookies.setCookie(address, "$name=; Max-Age=0; Path=/$domain")
                    }
                }
                WebStorage.getInstance().deleteOrigin(address)
            }
            cookies.flush()
            val next = sites.value - site
            sites.value = next
            context.getSharedPreferences(SITES, Context.MODE_PRIVATE).edit().putStringSet("hosts", next.toSet()).apply()
        }
    }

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
            mediaNow(null)
            url.value = ""
            title.value = ""
            active.value = false
            showing.value = false
            held.value = false
            paused.value = false
            sites.value = emptyList()
            appContext?.getSharedPreferences(SITES, Context.MODE_PRIVATE)?.edit()?.clear()?.apply()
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
            mediaNow(null)
            active.value = false
            showing.value = false
            held.value = false
            paused.value = false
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

/** What a page that nobody watches can do without: fonts, media and ad servers. */
/**
 * Before each page's own scripts: the page always reads as on screen, so it
 * doesn't stop a song or video when RAIN goes to the background, and the top
 * page tells RAIN when something starts or stops playing.
 */
private const val KEEP_PLAYING = """
(function () {
  try {
    Object.defineProperty(Document.prototype, 'hidden', { get: function () { return false; }, configurable: true });
    Object.defineProperty(Document.prototype, 'visibilityState', { get: function () { return 'visible'; }, configurable: true });
    Object.defineProperty(Document.prototype, 'webkitHidden', { get: function () { return false; }, configurable: true });
    var hush = function (e) { e.stopImmediatePropagation(); };
    window.addEventListener('visibilitychange', hush, true);
    document.addEventListener('visibilitychange', hush, true);
    document.addEventListener('webkitvisibilitychange', hush, true);
  } catch (e) {}
  if (window !== window.top || typeof RainLogins === 'undefined') return;
  var last = null;
  var tell = function () {
    var on = false;
    var ms = document.querySelectorAll('video,audio');
    for (var i = 0; i < ms.length; i++) {
      var m = ms[i];
      if (!m.paused && !m.ended && !m.muted && m.volume > 0) { on = true; break; }
    }
    var name = '';
    try { name = (navigator.mediaSession && navigator.mediaSession.metadata && navigator.mediaSession.metadata.title) || document.title || ''; } catch (e) {}
    var now = on ? 'on:' + name : 'off';
    if (now === last) return;
    last = now;
    try { RainLogins.postMessage(JSON.stringify(['media', on ? '1' : '0', String(name).slice(0, 120)])); } catch (e) {}
  };
  ['play', 'playing', 'pause', 'ended', 'emptied', 'volumechange'].forEach(function (t) {
    document.addEventListener(t, function () { setTimeout(tell, 0); }, true);
  });
  window.addEventListener('pagehide', function () { last = null; try { RainLogins.postMessage(JSON.stringify(['media', '0', ''])); } catch (e) {} }, true);
})();
"""

internal object Lean {
    private val heavy = Regex("""\.(woff2?|ttf|otf|eot|mp4|webm|m4a|mp3|ogg|wav|m3u8|mpd)(\?|$)""", RegexOption.IGNORE_CASE)
    private val ads = listOf(
        // Ad servers only. Tag managers and analytics stay: many Book and
        // Pay buttons wait for them before moving on, and never move without.
        "doubleclick.net", "googlesyndication.com", "googleadservices.com",
        "googletagservices.com", "adservice.google.com", "amazon-adsystem.com",
        "scorecardresearch.com", "taboola.com", "outbrain.com",
        "criteo.com", "criteo.net", "adnxs.com", "rubiconproject.com", "pubmatic.com", "openx.net",
        "quantserve.com", "moatads.com", "chartbeat.com",
    )

    fun skip(url: android.net.Uri, accept: String?): Boolean {
        val host = url.host?.lowercase() ?: return false
        if (ads.any { host == it || host.endsWith(".$it") }) return true
        if (heavy.containsMatchIn(url.path.orEmpty())) return true
        val a = accept.orEmpty()
        return a.startsWith("video/") || a.startsWith("audio/") || a.startsWith("font/")
    }

    fun empty() = WebResourceResponse("text/plain", "utf-8", 204, "No Content", emptyMap(), ByteArrayInputStream(ByteArray(0)))
}
