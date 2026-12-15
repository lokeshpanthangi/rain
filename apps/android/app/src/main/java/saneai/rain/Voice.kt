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

    /** Words heard in earlier stretches of this session, before the last pause. */
    private var heard = ""
    private var session = 0

    /**
     * Listen until [stopListening]: a pause doesn't end it. The phone's
     * recogniser stops after a short silence, so each time it does, what it
     * heard is kept and a new one starts. [onWords] gets everything heard so
     * far, as it comes; [onError] gets a sentence to show.
     */
    fun listen(onWords: (String) -> Unit, onError: (String) -> Unit) {
        stopSpeaking()
        stopListening()
        heard = ""
        val mine = ++session
        listeningFlow.value = true
        stretch(mine, onWords, onError)
    }

    private fun join(a: String, b: String) = listOf(a, b).filter { it.isNotBlank() }.joinToString(" ")

    private fun stretch(mine: Int, onWords: (String) -> Unit, onError: (String) -> Unit) {
        if (mine != session) return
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
            // Ask for longer pauses; recognisers that ignore this just restart.
            putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 6000L)
            putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_POSSIBLY_COMPLETE_SILENCE_LENGTH_MILLIS, 6000L)
        }
        // A recogniser that was stopped can still call back once. Only the
        // current one may change anything.
        fun current() = recognizer === rec && mine == session
        fun again() {
            rec.destroy()
            if (current()) {
                recognizer = null
                stretch(mine, onWords, onError)
            }
        }
        rec.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) = Unit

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
                    again()
                    return
                }
                when (error) {
                    // Silence, or a pause: keep listening.
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> again()
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> {
                        finish(); onError("The microphone isn't allowed. You can allow it in the phone's settings.")
                    }
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> {
                        finish(); onError("This phone needs the internet to turn speech into text for this language.")
                    }
                    else -> { finish(); onError("The phone couldn't turn that into text. Try again.") }
                }
            }

            override fun onResults(results: Bundle?) {
                if (!current()) return
                val words = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                if (!words.isNullOrBlank()) {
                    heard = join(heard, words)
                    onWords(heard)
                }
                again()
            }

            override fun onPartialResults(partialResults: Bundle?) {
                if (!current()) return
                partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()
                    ?.takeIf { it.isNotBlank() }
                    ?.let { onWords(join(heard, it)) }
            }

            override fun onEvent(eventType: Int, params: Bundle?) = Unit
        })
        rec.startListening(intent)
    }

    /** Stop listening. What was heard is already in the message box. */
    fun stopListening() {
        session++
        recognizer?.let {
            it.stopListening()
            it.destroy()
        }
        recognizer = null
        listeningFlow.value = false
        levelFlow.value = 0f
    }

    private fun finish() {
        session++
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
