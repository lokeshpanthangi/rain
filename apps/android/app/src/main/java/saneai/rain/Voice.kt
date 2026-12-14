package saneai.rain

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.Locale

/**
 * The phone's own speech, with no server of RAIN's in between: the mic turns
 * speech into text with Android's recogniser (on the phone itself where the
 * phone offers that), and replies are read with the phone's built-in voice,
 * preferring one that works offline. Nothing runs until the person asks, and
 * the recogniser is let go as soon as it stops, to spare memory and battery.
 * Call everything here from the main thread.
 */
class Voice(private val context: Context) {
    private val listeningFlow = MutableStateFlow(false)
    val listening: StateFlow<Boolean> = listeningFlow.asStateFlow()

    private val levelFlow = MutableStateFlow(0f)
    /** How loud the person is, 0 to 1, while listening. */
    val level: StateFlow<Float> = levelFlow.asStateFlow()

    private val speakingFlow = MutableStateFlow<String?>(null)
    /** The key of the text being read aloud now, if any. */
    val speaking: StateFlow<String?> = speakingFlow.asStateFlow()

    private var recognizer: SpeechRecognizer? = null
    private var triedOnDevice = false

    fun canListen(): Boolean = SpeechRecognizer.isRecognitionAvailable(context)

    /**
     * Listen once. [onWords] gets the words so far as they come; [onDone]
     * gets the final words, or null when nothing was heard; [onError] gets
     * a sentence to show.
     */
    fun listen(onWords: (String) -> Unit, onDone: (String?) -> Unit, onError: (String) -> Unit) {
        stopSpeaking()
        stopListening()
        val onDevice = Build.VERSION.SDK_INT >= 31 && !triedOnDevice &&
            SpeechRecognizer.isOnDeviceRecognitionAvailable(context)
        val rec = if (onDevice && Build.VERSION.SDK_INT >= 31) {
            SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        } else {
            SpeechRecognizer.createSpeechRecognizer(context)
        }
        recognizer = rec
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.getDefault().toLanguageTag())
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        }
        // A recogniser that was stopped can still call back once. Only the
        // current one may change anything, or a late call from the last one
        // would end the session the person just started.
        fun current() = recognizer === rec
        rec.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) {
                if (current()) listeningFlow.value = true
            }

            override fun onBeginningOfSpeech() = Unit

            override fun onRmsChanged(rmsdB: Float) {
                if (!current()) return
                // Roughly -2 dB (quiet) to 10 dB (speaking up).
                levelFlow.value = ((rmsdB + 2f) / 12f).coerceIn(0f, 1f)
            }

            override fun onBufferReceived(buffer: ByteArray?) = Unit

            override fun onEndOfSpeech() {
                if (current()) levelFlow.value = 0f
            }

            override fun onError(error: Int) {
                if (!current()) return
                val unavailable = error == 12 || error == 13 // language not supported / unavailable
                if (onDevice && unavailable) {
                    // The phone has no offline model for this language yet: use its usual recogniser.
                    triedOnDevice = true
                    listen(onWords, onDone, onError)
                    return
                }
                finish()
                when (error) {
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> onDone(null)
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS ->
                        onError("The microphone isn't allowed. You can allow it in the phone's settings.")
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT ->
                        onError("This phone needs the internet to turn speech into text for this language.")
                    else -> onError("The phone couldn't turn that into text. Try again.")
                }
            }

            override fun onResults(results: Bundle?) {
                if (!current()) return
                val words = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                finish()
                onDone(words?.takeIf { it.isNotBlank() })
            }

            override fun onPartialResults(partialResults: Bundle?) {
                if (!current()) return
                partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                    ?.takeIf { it.isNotBlank() }
                    ?.let(onWords)
            }

            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })
        listeningFlow.value = true
        rec.startListening(intent)
    }

    /** Stop listening and use what was heard so far. */
    fun stopListening() {
        recognizer?.let {
            it.stopListening()
            it.destroy()
        }
        recognizer = null
        listeningFlow.value = false
        levelFlow.value = 0f
    }

    private fun finish() {
        recognizer?.destroy()
        recognizer = null
        listeningFlow.value = false
        levelFlow.value = 0f
    }

    private var tts: TextToSpeech? = null
    private var ttsReady = false
    private var waiting: Pair<String, String>? = null

    /** Read [text] aloud with the phone's own voice. [key] says which message it is. */
    fun speak(key: String, text: String) {
        val clean = plain(text)
        if (clean.isBlank()) return
        val engine = tts
        if (engine == null || !ttsReady) {
            waiting = key to clean
            if (engine == null) startTts()
            return
        }
        engine.stop()
        speakingFlow.value = key
        val max = TextToSpeech.getMaxSpeechInputLength().coerceAtMost(3000)
        val parts = chunks(clean, max)
        parts.forEachIndexed { i, part ->
            val id = if (i == parts.lastIndex) "$key#last" else "$key#$i"
            engine.speak(part, if (i == 0) TextToSpeech.QUEUE_FLUSH else TextToSpeech.QUEUE_ADD, null, id)
        }
    }

    fun stopSpeaking() {
        waiting = null
        tts?.stop()
        speakingFlow.value = null
    }

    private fun startTts() {
        tts = TextToSpeech(context.applicationContext) { status ->
            val engine = tts ?: return@TextToSpeech
            if (status != TextToSpeech.SUCCESS) {
                tts = null
                waiting = null
                return@TextToSpeech
            }
            ttsReady = true
            val here = Locale.getDefault()
            // Prefer a voice for this language that needs no internet.
            runCatching {
                engine.voices
                    ?.filter { !it.isNetworkConnectionRequired && it.locale.language == here.language }
                    ?.sortedWith(compareBy({ it.locale.country != here.country }, { -it.quality }))
                    ?.firstOrNull()
                    ?.let { engine.voice = it }
            }
            engine.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(utteranceId: String?) = Unit

                override fun onDone(utteranceId: String?) {
                    if (utteranceId?.endsWith("#last") == true) speakingFlow.value = null
                }

                @Deprecated("Kept for older phones")
                override fun onError(utteranceId: String?) {
                    speakingFlow.value = null
                }
            })
            waiting?.let { (key, text) ->
                waiting = null
                speak(key, text)
            }
        }
    }

    fun shutdown() {
        stopListening()
        tts?.shutdown()
        tts = null
        ttsReady = false
    }

    private companion object {
        /** Markdown marks read badly aloud. */
        fun plain(text: String): String = text
            .replace(Regex("```[\\s\\S]*?```"), " ")
            .replace(Regex("\\[([^\\]]+)]\\([^)]*\\)"), "$1")
            .replace(Regex("[*_#>`]+"), "")
            .replace(Regex("\\s+"), " ")
            .trim()

        fun chunks(text: String, max: Int): List<String> {
            if (text.length <= max) return listOf(text)
            val out = mutableListOf<String>()
            val sb = StringBuilder()
            for (sentence in text.split(Regex("(?<=[.!?])\\s+"))) {
                if (sb.length + sentence.length + 1 > max && sb.isNotEmpty()) {
                    out += sb.toString()
                    sb.clear()
                }
                if (sentence.length > max) {
                    sentence.chunked(max).forEach { out += it }
                } else {
                    if (sb.isNotEmpty()) sb.append(' ')
                    sb.append(sentence)
                }
            }
            if (sb.isNotEmpty()) out += sb.toString()
            return out
        }
    }
}
