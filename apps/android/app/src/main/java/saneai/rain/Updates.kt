package saneai.rain

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONObject

/**
 * RAIN updates itself from saneai.in: it reads the small version note next
 * to the download, offers "Update available", downloads the new app, checks
 * it against the note and against RAIN's own signing key, then hands it to
 * Android's installer. Once RAIN has installed itself once, Android 12 and
 * later let later updates go in without a tap ("auto-update"); before that,
 * or on older phones, Android shows its own Install button.
 */
object Updates {
    /** The version note on the site; only what's live there is offered. */
    const val FEED = "https://saneai.in/download/version.json"
    private const val SITE = "saneai.in"
    const val CHANNEL = "rain.updates"
    private const val NOTE = 7800
    private const val STORE = "rain_updates"
    private const val TAG = "RAIN-UPDATE"

    /** A newer RAIN on the site. */
    data class Offer(val version: String, val code: Long, val apk: String, val sha256: String, val size: Long) {
        val shown: String get() = version.replace("-beta", " Beta")
    }

    enum class Step { Idle, Checking, Downloading, Installing, Failed, NeedsFreshInstall }

    val offer = MutableStateFlow<Offer?>(null)
    val step = MutableStateFlow(Step.Idle)
    /** 0 to 1 while the new app downloads. */
    val progress = MutableStateFlow(0f)
    /** The person tapped Later: the banner waits until RAIN opens again. */
    val later = MutableStateFlow(false)
    /** What went wrong, in a line, when [step] is Failed. */
    val problem = MutableStateFlow<String?>(null)

    /** The download on saneai.in is the "site" build; the "full" build and test builds never update from it. */
    val available: Boolean get() = BuildConfig.FLAVOR == "site" && !BuildConfig.DEBUG

    private fun store(context: Context) = context.getSharedPreferences(STORE, Context.MODE_PRIVATE)

    /** Updates download and install by themselves when they can. On by default. */
    fun auto(context: Context): Boolean = store(context).getBoolean("auto", true)

    fun setAuto(context: Context, on: Boolean) {
        store(context).edit().putBoolean("auto", on).apply()
        schedule(context)
    }

    fun channel(context: Context) {
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, "Updates", NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = "A new version of RAIN is ready to install." },
        )
    }

    /** Looks for a new version twice a day, on Wi-Fi when it would download by itself. */
    fun schedule(context: Context) {
        if (!available) return
        val request = PeriodicWorkRequestBuilder<UpdateWorker>(12, TimeUnit.HOURS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .addTag("rain.update")
            .build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork("rain.update", ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    /** The version note, read from its text. Null when it isn't one, or isn't newer than [current]. */
    fun parse(text: String, current: Long): Offer? = runCatching {
        val o = JSONObject(text)
        val apk = o.getString("apk")
        val sum = o.getString("sha256").lowercase()
        val offer = Offer(o.getString("version"), o.getLong("code"), apk, sum, o.optLong("size", 0))
        offer.takeIf {
            it.code > current &&
                it.version.isNotBlank() && it.version.length <= 40 &&
                Regex("[0-9a-f]{64}").matches(sum) &&
                apk.startsWith("/") && !apk.startsWith("//") && apk.endsWith(".apk")
        }
    }.getOrNull()

    private fun currentCode(context: Context): Long = runCatching {
        val info = context.packageManager.getPackageInfo(context.packageName, 0)
        if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else versionCodeOld(info)
    }.getOrDefault(Long.MAX_VALUE)

    @Suppress("DEPRECATION")
    private fun versionCodeOld(info: PackageInfo): Long = info.versionCode.toLong()

    /** Reads the note on the site. Blocking: call it off the main thread. */
    fun check(context: Context): Offer? {
        if (!available) return null
        step.compareAndSet(Step.Idle, Step.Checking)
        val got = runCatching {
            val c = (URL(FEED).openConnection() as HttpURLConnection).apply {
                connectTimeout = 10_000
                readTimeout = 10_000
                useCaches = false
                setRequestProperty("Cache-Control", "no-cache")
            }
            try {
                if (c.responseCode != 200) null else c.inputStream.bufferedReader().use { it.readText().take(4_000) }
            } finally {
                c.disconnect()
            }
        }.getOrNull()
        val found = got?.let { parse(it, currentCode(context)) }
        offer.value = found
        if (step.value == Step.Checking) step.value = Step.Idle
        store(context).edit().putLong("checked", System.currentTimeMillis()).apply()
        return found
    }

    private fun file(context: Context, offer: Offer) =
        File(context.cacheDir, "updates").apply { mkdirs() }.resolve("rain-${offer.code}.apk")

    /** Downloads the new app and checks its sum. Blocking. Returns the file, or null. */
    fun download(context: Context, offer: Offer): File? {
        val target = file(context, offer)
        if (target.exists() && sha256(target) == offer.sha256) return target
        step.value = Step.Downloading
        progress.value = 0f
        File(context.cacheDir, "updates").listFiles()?.forEach { if (it != target) it.delete() }
        val ok = runCatching {
            val c = (URL("https://$SITE${offer.apk}").openConnection() as HttpURLConnection).apply {
                connectTimeout = 15_000
                readTimeout = 30_000
                useCaches = false
            }
            try {
                if (c.responseCode != 200) error("The site answered ${c.responseCode}")
                // Only from saneai.in itself, even after a redirect.
                if (c.url.host != SITE || c.url.protocol != "https") error("The download moved away from $SITE")
                val total = c.contentLengthLong.takeIf { it > 0 } ?: offer.size
                if (total > 200L * 1024 * 1024) error("The download is too big")
                val part = File(target.path + ".part")
                c.inputStream.use { input ->
                    part.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        var done = 0L
                        while (true) {
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                            done += n
                            if (done > 200L * 1024 * 1024) error("The download is too big")
                            if (total > 0) progress.value = (done.toFloat() / total).coerceIn(0f, 1f)
                        }
                    }
                }
                if (sha256(part) != offer.sha256) {
                    part.delete()
                    error("The download didn't match the site's checksum")
                }
                part.renameTo(target)
            } finally {
                c.disconnect()
            }
        }
        return if (ok.isSuccess && target.exists()) {
            step.value = Step.Idle
            target
        } else {
            fail(ok.exceptionOrNull()?.message ?: "The download didn't finish")
            null
        }
    }

    private fun sha256(f: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        f.inputStream().use { input ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                md.update(buf, 0, n)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }

    /** True when the new app is signed with the same key as this one, so it installs over it. */
    fun sameKey(context: Context, apk: File): Boolean = runCatching {
        val pm = context.packageManager
        if (Build.VERSION.SDK_INT >= 28) {
            val theirs = pm.getPackageArchiveInfo(apk.path, PackageManager.GET_SIGNING_CERTIFICATES)
                ?.signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet().orEmpty()
            val mine = pm.getPackageInfo(context.packageName, PackageManager.GET_SIGNING_CERTIFICATES)
                .signingInfo?.apkContentsSigners?.map { it.toCharsString() }?.toSet().orEmpty()
            val pkg = pm.getPackageArchiveInfo(apk.path, 0)?.packageName
            theirs.isNotEmpty() && theirs == mine && pkg == context.packageName
        } else {
            @Suppress("DEPRECATION")
            val theirs: PackageInfo? = pm.getPackageArchiveInfo(apk.path, PackageManager.GET_SIGNATURES)
            @Suppress("DEPRECATION")
            val mine = pm.getPackageInfo(context.packageName, PackageManager.GET_SIGNATURES)
            @Suppress("DEPRECATION")
            val a = theirs?.signatures?.map { it.toCharsString() }?.toSet().orEmpty()
            @Suppress("DEPRECATION")
            val b = mine.signatures?.map { it.toCharsString() }?.toSet().orEmpty()
            a.isNotEmpty() && a == b && theirs?.packageName == context.packageName
        }
    }.getOrDefault(false)

    /** RAIN may hand apps to Android's installer (the person allows it once in Settings). */
    fun mayInstall(context: Context): Boolean =
        Build.VERSION.SDK_INT < 26 || context.packageManager.canRequestPackageInstalls()

    /** Opens the Settings page where the person lets RAIN install its updates. */
    fun allowIntent(context: Context): Intent =
        Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /**
     * Hands the checked app to Android's installer. Silent when Android allows
     * it (Android 12+, and RAIN installed the version it updates); otherwise
     * Android asks with its own Install button.
     */
    fun install(context: Context, apk: File): Boolean {
        if (!sameKey(context, apk)) {
            step.value = Step.NeedsFreshInstall
            problem.value = "This version is signed with a different key, so Android won't install it over this one."
            return false
        }
        step.value = Step.Installing
        return runCatching {
            val pi = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(context.packageName)
                if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                setSize(apk.length())
            }
            val id = pi.createSession(params)
            pi.openSession(id).use { session ->
                session.openWrite("rain.apk", 0, apk.length()).use { out ->
                    apk.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                val done = PendingIntent.getBroadcast(
                    context, id,
                    Intent(context, UpdateResult::class.java).setPackage(context.packageName),
                    PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                )
                session.commit(done.intentSender)
            }
        }.onFailure { fail(it.message ?: "Android's installer didn't take the update") }.isSuccess
    }

    fun fail(why: String) {
        Log.w(TAG, why)
        problem.value = why
        step.value = Step.Failed
    }

    /** RAIN is busy for the person: a reply, something playing, or a job. An update waits. */
    fun busy(): Boolean = Work.replies.value > 0 || Work.playing.value != null

    /** "Update ready": tapping it opens RAIN, where Install finishes it. */
    fun notifyReady(context: Context, offer: Offer, install: Intent? = null) {
        if (!RoutineRunner.notesAllowed(context)) return
        val open = if (install != null) {
            PendingIntent.getActivity(context, NOTE, install, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        } else {
            RoutineRunner.openApp(context, "update", NOTE)
        }
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK)
            .setLargeIcon(RoutineRunner.face(context))
            .setContentTitle("Update available")
            .setContentText("RAIN ${offer.shown} is ready to install")
            .setAutoCancel(true)
            .setContentIntent(open)
            .addAction(0, "Install", open)
            .build()
        runCatching { androidx.core.app.NotificationManagerCompat.from(context).notify(NOTE, note) }
    }

    fun notifyDone(context: Context) {
        if (!RoutineRunner.notesAllowed(context)) return
        val note = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(NOTE_INK)
            .setContentTitle("RAIN updated")
            .setContentText("You're on ${BuildConfig.VERSION_NAME.replace("-beta", " Beta")} now")
            .setAutoCancel(true)
            .setContentIntent(RoutineRunner.openApp(context, null, NOTE + 1))
            .build()
        runCatching { androidx.core.app.NotificationManagerCompat.from(context).notify(NOTE, note) }
    }

    /** RAIN started after an update it installed itself: say so once. */
    fun afterReplace(context: Context) {
        val s = store(context)
        val last = s.getLong("ran", 0)
        val now = currentCode(context)
        if (last in 1 until now && s.getBoolean("installing", false)) notifyDone(context)
        s.edit().putLong("ran", now).putBoolean("installing", false).apply()
        File(context.cacheDir, "updates").deleteRecursively()
    }

    internal fun markInstalling(context: Context) {
        store(context).edit().putBoolean("installing", true).apply()
    }
}

/** Android's installer reports back: done, needs the person's tap, or failed. */
class UpdateResult : BroadcastReceiver() {
    private fun ask(intent: Intent): Intent? =
        if (Build.VERSION.SDK_INT >= 33) {
            intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(Intent.EXTRA_INTENT)
        }

    override fun onReceive(context: Context, intent: Intent) {
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val ask: Intent = ask(intent) ?: return
                ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                Updates.step.value = Updates.Step.Idle
                if (Jobs.visible) {
                    Updates.markInstalling(context)
                    runCatching { context.startActivity(ask) }.onFailure { Updates.offer.value?.let { Updates.notifyReady(context, it, ask) } }
                } else {
                    Updates.offer.value?.let { Updates.notifyReady(context, it, ask) }
                }
            }
            PackageInstaller.STATUS_SUCCESS -> Updates.step.value = Updates.Step.Idle
            else -> Updates.fail(
                intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)?.take(120) ?: "Android's installer stopped the update",
            )
        }
    }
}

/**
 * Twice a day: is there a newer RAIN? With auto-update on, it downloads on
 * Wi-Fi and installs when RAIN isn't busy; Android may still ask for a tap.
 */
class UpdateWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val app = applicationContext
        val offer = Updates.check(app) ?: return Result.success()
        if (!Updates.auto(app) || Updates.busy() || !Updates.mayInstall(app)) {
            Updates.notifyReady(app, offer)
            return Result.success()
        }
        val cm = app.getSystemService(android.net.ConnectivityManager::class.java)
        if (cm.isActiveNetworkMetered) {
            Updates.notifyReady(app, offer)
            return Result.success()
        }
        val apk = Updates.download(app, offer) ?: return Result.retry()
        if (Updates.busy()) {
            Updates.notifyReady(app, offer)
            return Result.success()
        }
        Updates.markInstalling(app)
        if (!Updates.install(app, apk)) Updates.notifyReady(app, offer)
        return Result.success()
    }
}
