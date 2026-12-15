package saneai.rain

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import java.io.ByteArrayInputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLDecoder
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import uniffi.rain_core.CodeResult
import uniffi.rain_core.CodeRun
import uniffi.rain_core.codeBoxPage
import uniffi.rain_core.codeBoxPythonFileAllowed
import uniffi.rain_core.codeBoxPythonFrom
import uniffi.rain_core.codeBoxRules

/**
 * Where a skill's Python and JavaScript run: a hidden WebView at a private
 * address of its own. It serves the page, the skill's files (read-only) and
 * Python (downloaded once from Pyodide's site and kept), and refuses every
 * other request, so code inside can't reach the internet or other files.
 */
@SuppressLint("StaticFieldLeak", "SetJavaScriptEnabled")
object CodeBox {
    // A name nobody can own (RFC 2606), so a request that slips past the
    // app, like a socket from a worker, reaches nothing.
    private const val HOST = "codebox.rain.invalid"
    private const val ROOT = "https://$HOST/"
    private val main = Handler(Looper.getMainLooper())
    private var view: WebView? = null
    private var ready: CompletableFuture<Unit>? = null
    @Volatile private var folder: File? = null
    @Volatile private var job: Pair<String, CompletableFuture<String>>? = null
    private val lock = Any()
    private var lastUse = 0L

    private const val IDLE_MS = 5 * 60 * 1000L

    /** Run one piece of code; blocks the calling (background) thread. */
    fun run(context: Context, run: CodeRun): CodeResult = synchronized(lock) {
        val app = context.applicationContext
        val firstPython = run.language == "python" && !File(pythonDir(app), "pyodide.asm.wasm").exists()
        val seconds = if (firstPython) 240L else 120L
        val token = UUID.randomUUID().toString()
        val answer = CompletableFuture<String>()
        folder = run.folder.takeIf { it.isNotEmpty() }?.let(::File)
        job = token to answer
        try {
            val loaded = onMain { open(app) }
            loaded.get(30, TimeUnit.SECONDS)
            val spec = JSONObject()
                .put("language", run.language)
                .put("code", run.code)
                .put("input", run.input)
                .put("files", JSONArray(run.files))
            main.post {
                view?.evaluateJavascript("window.rainRun(${JSONObject.quote(token)}, $spec)", null)
            }
            val text = answer.get(seconds, TimeUnit.SECONDS)
            read(text, token, File(run.outDir))
        } catch (e: java.util.concurrent.TimeoutException) {
            // Stop it: code in a loop would hold the box forever.
            main.post { close() }
            CodeResult(
                "",
                "It ran for more than ${seconds / 60} minutes and was stopped.",
                emptyList(),
            )
        } catch (e: Exception) {
            main.post { close() }
            CodeResult("", e.message ?: "The code box failed.", emptyList())
        } finally {
            job = null
            folder = null
            lastUse = System.currentTimeMillis()
            main.postDelayed({
                if (System.currentTimeMillis() - lastUse >= IDLE_MS && job == null) close()
            }, IDLE_MS)
        }
    }

    private fun read(text: String, token: String, out: File): CodeResult {
        val json = JSONObject(text)
        if (json.optString("token") != token) return CodeResult("", "The code box answered for another run.", emptyList())
        out.mkdirs()
        val made = mutableListOf<String>()
        val files = json.optJSONArray("made") ?: JSONArray()
        for (i in 0 until files.length()) {
            val f = files.getJSONObject(i)
            val name = f.optString("name").split('/').filter { it.isNotEmpty() && it != ".." && it != "." }
                .joinToString("_").take(120)
            if (name.isEmpty()) continue
            val target = File(out, name)
            if (!target.canonicalPath.startsWith(out.canonicalPath + File.separator)) continue
            target.writeBytes(Base64.decode(f.optString("data"), Base64.DEFAULT))
            made += target.path
        }
        val error = if (json.isNull("error")) null else json.optString("error")
        return CodeResult(json.optString("output"), error, made)
    }

    private fun <T> onMain(block: () -> CompletableFuture<T>): CompletableFuture<T> {
        val result = CompletableFuture<T>()
        main.post {
            try {
                block().whenComplete { v, e -> if (e != null) result.completeExceptionally(e) else result.complete(v) }
            } catch (e: Exception) {
                result.completeExceptionally(e)
            }
        }
        return result
    }

    private fun open(app: Context): CompletableFuture<Unit> {
        ready?.let { if (view != null) return it }
        val done = CompletableFuture<Unit>()
        ready = done
        val web = WebView(app)
        view = web
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = false
            allowFileAccess = false
            allowContentAccess = false
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            cacheMode = WebSettings.LOAD_NO_CACHE
            mediaPlaybackRequiresUserGesture = true
            setGeolocationEnabled(false)
        }
        web.addJavascriptInterface(Bridge(), "RainBox")
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse =
                serve(app, request)

            override fun onPageFinished(view: WebView, url: String) {
                if (url.startsWith(ROOT)) done.complete(Unit)
            }
        }
        web.loadUrl(ROOT)
        return done
    }

    private fun close() {
        view?.let {
            it.stopLoading()
            it.removeJavascriptInterface("RainBox")
            it.destroy()
        }
        view = null
        ready = null
        job?.second?.completeExceptionally(IllegalStateException("The code box was closed."))
    }

    private class Bridge {
        @JavascriptInterface
        fun done(text: String) {
            job?.second?.complete(text)
        }
    }

    private fun refuse() = WebResourceResponse("text/plain", "utf-8", 403, "No", mapOf(), ByteArrayInputStream(ByteArray(0)))

    private fun ok(mime: String, bytes: ByteArray, extra: Map<String, String> = emptyMap()) =
        WebResourceResponse(mime, null, 200, "OK", extra + ("Cache-Control" to "no-store"), ByteArrayInputStream(bytes))

    private fun serve(app: Context, request: WebResourceRequest): WebResourceResponse {
        val url = request.url
        if (url.scheme != "https" || url.host != HOST || request.method != "GET") return refuse()
        val path = url.encodedPath ?: "/"
        return try {
            when {
                path == "/" -> ok(
                    "text/html",
                    codeBoxPage().toByteArray(),
                    mapOf("Content-Security-Policy" to codeBoxRules()),
                )
                path.startsWith("/skill/") -> {
                    val root = folder ?: return refuse()
                    val rel = URLDecoder.decode(path.removePrefix("/skill/"), "UTF-8")
                    val file = File(root, rel)
                    if (rel.split('/').any { it == ".." || it.startsWith(".") } ||
                        !file.canonicalPath.startsWith(root.canonicalPath + File.separator) || !file.isFile
                    ) {
                        refuse()
                    } else {
                        ok("application/octet-stream", file.readBytes())
                    }
                }
                path.startsWith("/pyodide/") && url.query == null -> python(app, path.removePrefix("/pyodide/"))
                else -> refuse()
            }
        } catch (e: Exception) {
            refuse()
        }
    }

    private fun pythonDir(app: Context) = File(app.filesDir, "pyodide-0.27.7")

    /** Python's own files, from the phone if kept, else downloaded once. */
    private fun python(app: Context, name: String): WebResourceResponse {
        val dir = pythonDir(app).apply { mkdirs() }
        val lockFile = File(dir, "pyodide-lock.json")
        val lock = if (lockFile.isFile) lockFile.readText() else null
        if (!codeBoxPythonFileAllowed(name, lock)) return refuse()
        val file = File(dir, name)
        if (!file.isFile) {
            val conn = URL(codeBoxPythonFrom() + name).openConnection() as HttpURLConnection
            conn.connectTimeout = 15_000
            conn.readTimeout = 60_000
            conn.instanceFollowRedirects = false
            try {
                if (conn.responseCode != 200) return refuse()
                val part = File(dir, "$name.part")
                conn.inputStream.use { input -> part.outputStream().use { input.copyTo(it) } }
                part.renameTo(file)
            } finally {
                conn.disconnect()
            }
        }
        val mime = when {
            name.endsWith(".wasm") -> "application/wasm"
            name.endsWith(".js") || name.endsWith(".mjs") -> "text/javascript"
            name.endsWith(".json") -> "application/json"
            else -> "application/octet-stream"
        }
        return ok(mime, file.readBytes())
    }
}
