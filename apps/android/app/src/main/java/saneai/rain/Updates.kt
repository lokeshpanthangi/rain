package saneai.rain

import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/**
 * Whether saneai.in has a newer download than this one. The site's
 * latest.json names the build number and the download; nothing about the
 * phone is sent, it's a plain read of a public file. Data stays: the new
 * build installs over this one, signed with the same key.
 */
object Updates {
    /** The download link, when a newer build is out. */
    val ready = MutableStateFlow<String?>(null)

    /** The person closed the note on Today for this build. */
    val hidden = MutableStateFlow(false)

    private const val PREFS = "updates"
    private const val DAY = 24 * 60 * 60 * 1000L

    val offered: Boolean get() = BuildConfig.UPDATE_URL.isNotEmpty()

    /** Looks at most once a day unless [force]; true when a newer build is out. */
    suspend fun check(context: Context, force: Boolean = false): Boolean = withContext(Dispatchers.IO) {
        if (!offered) return@withContext false
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val now = System.currentTimeMillis()
        hidden.value = dismissed(context)
        if (!force && now - prefs.getLong("checked", 0) < DAY) {
            val seen = prefs.getInt("build", 0)
            val link = prefs.getString("apk", null)
            ready.value = if (seen > BuildConfig.VERSION_CODE && link != null) link else null
            return@withContext ready.value != null
        }
        val found = runCatching {
            val conn = URL(BuildConfig.UPDATE_URL).openConnection() as HttpURLConnection
            conn.connectTimeout = 8000
            conn.readTimeout = 8000
            conn.useCaches = false
            conn.inputStream.use { stream ->
                val json = JSONObject(stream.readBytes().decodeToString())
                json.optInt("build", 0) to json.optString("apk")
            }.also { conn.disconnect() }
        }.getOrNull() ?: return@withContext ready.value != null
        val (build, apk) = found
        // Only a download on saneai.in itself.
        val link = apk.takeIf { it.startsWith("https://saneai.in/") }
        prefs.edit().putLong("checked", now).putInt("build", build).putString("apk", link).apply()
        hidden.value = dismissed(context)
        ready.value = if (build > BuildConfig.VERSION_CODE && link != null) link else null
        ready.value != null
    }

    /** The person closed the note: don't show it again for this build. */
    fun dismiss(context: Context) {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs.edit().putInt("dismissed", prefs.getInt("build", 0)).apply()
        hidden.value = true
    }

    fun dismissed(context: Context): Boolean {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return prefs.getInt("dismissed", 0) >= prefs.getInt("build", 0) && prefs.getInt("build", 0) > 0
    }
}
