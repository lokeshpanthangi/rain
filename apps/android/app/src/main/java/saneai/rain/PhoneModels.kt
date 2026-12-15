package saneai.rain

import android.app.ActivityManager
import android.app.DownloadManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Uri
import android.os.StatFs
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import uniffi.rain_core.PhoneModel
import java.io.File
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.concurrent.thread

/**
 * Open models downloaded to the phone. The list, the hashes and the engine
 * live in the core; this side downloads the file with the phone's own
 * download manager, which keeps going after RAIN is closed, picks up again
 * after the network drops, and shows its progress in the notifications.
 */
object PhoneModels {
    /** Where a download stands, for the picker. */
    sealed interface State {
        data class Downloading(val percent: Int, val waitingForWifi: Boolean) : State
        data object Checking : State
        data class Failed(val reason: String) : State
    }

    private const val PREFS = "rain.downloads"
    private const val FOLDER = "models"

    private val _states = MutableStateFlow<Map<String, State>>(emptyMap())
    val states: StateFlow<Map<String, State>> = _states

    /** Bumped when a model is installed or removed, so lists read again. */
    val changed = MutableStateFlow(0)

    fun dir(context: Context): File =
        (context.getExternalFilesDir(FOLDER) ?: context.filesDir.resolve(FOLDER)).also { it.mkdirs() }

    fun memory(context: Context): Long {
        val info = ActivityManager.MemoryInfo()
        context.getSystemService(ActivityManager::class.java).getMemoryInfo(info)
        return info.totalMem
    }

    fun list(app: RainApp): List<PhoneModel> = app.core.phoneModels(memory(app).toULong())

    fun onMobileData(context: Context): Boolean =
        context.getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered

    /** Room left for models, in megabytes. */
    fun freeMb(context: Context): Long = StatFs(dir(context).path).availableBytes / 1_000_000

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /**
     * Starts the download. With [mobileData] false it waits for Wi-Fi. When it
     * finishes and checks out, RAIN switches to the model.
     */
    fun download(app: RainApp, model: PhoneModel, mobileData: Boolean): String? {
        if (!model.runsHere) return "${model.name} can't run on this phone yet."
        if (freeMb(app) < model.sizeMb.toLong() + 300) {
            return "There isn't room for ${model.name}. It needs about ${size(model.sizeMb)} free."
        }
        val manager = app.getSystemService(DownloadManager::class.java)
        cancel(app, model.id)
        val part = File(dir(app), "${model.id}.gguf.part")
        part.delete()
        val request = DownloadManager.Request(Uri.parse(model.url))
            .setTitle("${model.name} for RAIN")
            .setDescription("A model that runs on this phone")
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
            .setAllowedOverMetered(mobileData)
            .setAllowedOverRoaming(false)
            .setDestinationUri(Uri.fromFile(part))
        val id = runCatching { manager.enqueue(request) }.getOrElse { return "The download didn't start: ${it.friendlyText()}" }
        prefs(app).edit().putLong(model.id, id).apply()
        update(model.id, State.Downloading(0, !mobileData && onMobileData(app)))
        return null
    }

    fun cancel(context: Context, id: String) {
        val saved = prefs(context).getLong(id, -1L)
        if (saved >= 0) context.getSystemService(DownloadManager::class.java).remove(saved)
        prefs(context).edit().remove(id).apply()
        File(dir(context), "$id.gguf.part").delete()
        update(id, null)
    }

    fun delete(app: RainApp, id: String): String? {
        cancel(app, id)
        val result = runCatching { app.core.deletePhoneModel(id) }
        if (Models.kind(app.core) == Models.Kind.PHONE && Models.name(app.core) == id) {
            Models.save(app.core, Models.Kind.PHONE, "", "")
        }
        changed.value++
        return result.exceptionOrNull()?.friendlyText()
    }

    /** Reads progress from the download manager; the picker calls it every second. */
    fun poll(app: RainApp) {
        val manager = app.getSystemService(DownloadManager::class.java)
        val all = prefs(app).all
        for ((model, value) in all) {
            val id = value as? Long ?: continue
            manager.query(DownloadManager.Query().setFilterById(id)).use { c ->
                if (!c.moveToFirst()) {
                    prefs(app).edit().remove(model).apply()
                    update(model, null)
                    return@use
                }
                val status = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS))
                val done = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
                val total = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES))
                val reason = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_REASON))
                when (status) {
                    DownloadManager.STATUS_SUCCESSFUL -> finish(app, model, id)
                    DownloadManager.STATUS_FAILED -> {
                        prefs(app).edit().remove(model).apply()
                        update(model, State.Failed("The download stopped. Try again."))
                    }
                    else -> {
                        val percent = if (total > 0) ((done * 100) / total).toInt() else 0
                        val wifi = status == DownloadManager.STATUS_PAUSED &&
                            reason == DownloadManager.PAUSED_QUEUED_FOR_WIFI
                        if (_states.value[model] !is State.Checking) update(model, State.Downloading(percent, wifi))
                    }
                }
            }
        }
    }

    /** Checks a finished download and switches RAIN to it. Runs once per download. */
    fun finish(app: RainApp, model: String, downloadId: Long) {
        synchronized(this) {
            if (prefs(app).getLong(model, -1L) != downloadId) return
            prefs(app).edit().remove(model).apply()
        }
        update(model, State.Checking)
        // Checking a 3 GB file takes a while: hand it to WorkManager, which
        // finishes it even if RAIN is closed meanwhile.
        val work = OneTimeWorkRequestBuilder<InstallModel>()
            .setInputData(workDataOf(InstallModel.MODEL to model))
            .build()
        WorkManager.getInstance(app).enqueueUniqueWork("model-$model", ExistingWorkPolicy.KEEP, work)
    }

    internal fun install(app: RainApp, model: String) {
        val part = File(dir(app), "$model.gguf.part")
        runCatching { app.core.installPhoneModel(model, part.absolutePath) }
            .onSuccess {
                update(model, null)
                Models.save(app.core, Models.Kind.PHONE, model, "")
                changed.value++
            }
            .onFailure { update(model, State.Failed(it.friendlyText())) }
    }

    private fun update(id: String, state: State?) {
        _states.value = if (state == null) _states.value - id else _states.value + (id to state)
    }

    fun size(mb: ULong): String = if (mb >= 1000u) "%.1f GB".format(mb.toDouble() / 1000) else "$mb MB"

    private fun Throwable.friendlyText(): String = message?.substringAfter("reason=")?.trimEnd(')') ?: "Something went wrong."
}

/** The download manager says a download ended, even with RAIN closed. */
class DownloadDone : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != DownloadManager.ACTION_DOWNLOAD_COMPLETE) return
        val id = intent.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -1L)
        val app = context.applicationContext as? RainApp ?: return
        val ours = context.getSharedPreferences("rain.downloads", Context.MODE_PRIVATE).all.values.any { it == id }
        if (!ours) return
        val pending = goAsync()
        thread(name = "rain-model-done") {
            // Reads the download manager's own status; a finished download is
            // then checked against the maker's hash before it can be used.
            try { PhoneModels.poll(app) } finally { pending.finish() }
        }
    }
}

/** Checks a downloaded model against the maker's file, then switches to it. */
class InstallModel(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val model = inputData.getString(MODEL) ?: return Result.failure()
        val app = applicationContext as RainApp
        withContext(Dispatchers.IO) { PhoneModels.install(app, model) }
        return Result.success()
    }

    companion object {
        const val MODEL = "model"
    }
}
