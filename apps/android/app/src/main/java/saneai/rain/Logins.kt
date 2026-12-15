package saneai.rain

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONArray
import org.json.JSONObject

/**
 * Logins the person saved in RAIN's browser. Sealed with a key in the
 * phone's Keystore, left out of backups, and never shown to the model: the
 * browser fills them into the page itself, and only on the site they were
 * saved for (or a part of that same site).
 */
object Logins {
    data class Login(val host: String, val user: String, val pass: String)

    /** What the settings list shows: the site and the name, never the password. */
    data class Saved(val host: String, val user: String)

    private var store: KeyStore? = null
    private var cache: List<Login>? = null

    /** The saved logins, for the settings list. */
    val saved = MutableStateFlow<List<Saved>>(emptyList())

    fun init(context: Context) {
        if (store != null) return
        store = KeyStore(context.applicationContext, "rain_logins")
        saved.value = all().map { Saved(it.host, it.user) }
    }

    /** The site a login belongs to: the page's host without "www.". */
    fun siteOf(address: String): String? = runCatching {
        val uri = android.net.Uri.parse(address)
        if (uri.scheme != "https") return null
        uri.host?.lowercase()?.removePrefix("www.")?.takeIf { it.contains('.') }
    }.getOrNull()

    /** Logins for this page: saved for its host, or for the site it is part of. */
    fun forPage(address: String): List<Login> {
        val host = siteOf(address) ?: return emptyList()
        return all().filter { host == it.host || host.endsWith("." + it.host) }
    }

    fun save(host: String, user: String, pass: String) {
        if (pass.isEmpty()) return
        val next = all().filterNot { it.host == host && it.user == user } + Login(host, user, pass)
        write(next)
    }

    fun remove(host: String, user: String) = write(all().filterNot { it.host == host && it.user == user })

    fun has(host: String, user: String, pass: String) = all().any { it.host == host && it.user == user && it.pass == pass }

    private fun all(): List<Login> {
        cache?.let { return it }
        val raw = store?.get("all") ?: return emptyList()
        val list = runCatching {
            val array = JSONArray(raw)
            (0 until array.length()).map {
                val o = array.getJSONObject(it)
                Login(o.getString("host"), o.optString("user"), o.getString("pass"))
            }
        }.getOrDefault(emptyList())
        cache = list
        return list
    }

    private fun write(list: List<Login>) {
        val array = JSONArray()
        list.forEach { array.put(JSONObject().put("host", it.host).put("user", it.user).put("pass", it.pass)) }
        store?.put("all", if (list.isEmpty()) null else array.toString())
        cache = list
        saved.value = list.map { Saved(it.host, it.user) }.sortedBy { it.host }
    }
}
