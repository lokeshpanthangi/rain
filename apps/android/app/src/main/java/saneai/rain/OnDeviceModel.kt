package saneai.rain

import com.google.mlkit.genai.common.FeatureStatus
import com.google.mlkit.genai.prompt.Generation
import kotlinx.coroutines.flow.takeWhile
import kotlinx.coroutines.runBlocking
import uniffi.rain_core.ChatTurn
import uniffi.rain_core.LocalModel
import uniffi.rain_core.RainException
import uniffi.rain_core.ReplyListener
import uniffi.rain_core.Role

/**
 * Gemini Nano on the phone, through ML Kit's Prompt API. Phones without it
 * report it as unavailable and RAIN suggests a cloud model instead.
 *
 * The core calls this on a background thread and waits, so blocking here is
 * fine.
 */
object OnDeviceModel : LocalModel {
    private val model by lazy { Generation.getClient() }

    /** Short status for Settings. */
    fun describe(): String = runCatching {
        when (runBlocking { model.checkStatus() }) {
            FeatureStatus.AVAILABLE -> "Ready on this phone."
            FeatureStatus.DOWNLOADABLE -> "This phone can download it. The app starts the download the first time you use it."
            FeatureStatus.DOWNLOADING -> "Downloading to this phone."
            else -> "This phone doesn't have an on-device model."
        }
    }.getOrDefault("This phone doesn't have an on-device model.")

    override fun isAvailable(): Boolean = runCatching {
        runBlocking {
            when (model.checkStatus()) {
                FeatureStatus.AVAILABLE -> true
                FeatureStatus.DOWNLOADABLE -> {
                    model.download().collect { }
                    model.checkStatus() == FeatureStatus.AVAILABLE
                }
                else -> false
            }
        }
    }.getOrDefault(false)

    override fun generate(instructions: String, turns: List<ChatTurn>, listener: ReplyListener): String {
        val prompt = buildPrompt(instructions, turns)
        val reply = StringBuilder()
        try {
            runBlocking {
                model.generateContentStream(prompt)
                    .takeWhile { chunk ->
                        val piece = chunk.candidates.firstOrNull()?.text.orEmpty()
                        reply.append(piece)
                        piece.isEmpty() || listener.onText(piece)
                    }
                    .collect { }
            }
        } catch (e: Exception) {
            if (reply.isEmpty()) {
                throw RainException.Model(e.message ?: "The on-device model couldn't answer.")
            }
        }
        return reply.toString()
    }

    /** The Prompt API takes one text; the newest turns are kept to fit its window. */
    private fun buildPrompt(instructions: String, turns: List<ChatTurn>): String {
        val lines = turns.map { turn ->
            val who = if (turn.role == Role.ASSISTANT) "Assistant" else "Person"
            "$who: ${turn.text}"
        }
        val kept = ArrayDeque<String>()
        var size = 0
        for (line in lines.asReversed()) {
            if (size + line.length > MAX_CHARS && kept.isNotEmpty()) break
            kept.addFirst(line)
            size += line.length
        }
        return instructions + "\n\n" + kept.joinToString("\n") + "\nAssistant:"
    }

    private const val MAX_CHARS = 6_000
}
