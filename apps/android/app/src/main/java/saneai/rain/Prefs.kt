package saneai.rain

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import saneai.rain.ui.Look
import saneai.rain.ui.UiSize

/**
 * Small choices about how the app looks and behaves, kept in the phone's
 * plain preferences so the first frame can use them. Nothing secret here.
 */
class Prefs(context: Context) {
    private val store = context.getSharedPreferences("rain_ui", Context.MODE_PRIVATE)

    private val lookFlow = MutableStateFlow(
        store.getString(LOOK, null)?.let { saved -> Look.entries.firstOrNull { it.name == saved } } ?: Look.PHONE,
    )
    val look: StateFlow<Look> = lookFlow.asStateFlow()

    fun setLook(look: Look) {
        lookFlow.value = look
        store.edit().putString(LOOK, look.name).apply()
    }

    private val sizeFlow = MutableStateFlow(
        store.getString(SIZE, null)?.let { saved -> UiSize.entries.firstOrNull { it.name == saved } } ?: UiSize.DEFAULT,
    )
    val size: StateFlow<UiSize> = sizeFlow.asStateFlow()

    fun setSize(size: UiSize) {
        sizeFlow.value = size
        store.edit().putString(SIZE, size.name).apply()
    }

    private val setUpFlow = MutableStateFlow(store.getBoolean(SET_UP, false))
    /** False until the welcome and setup steps are done once. */
    val setUp: StateFlow<Boolean> = setUpFlow.asStateFlow()

    fun finishSetUp() {
        setUpFlow.value = true
        store.edit().putBoolean(SET_UP, true).apply()
    }

    private val readAloudFlow = MutableStateFlow(store.getBoolean(READ_ALOUD, false))
    /** Read each reply aloud when it finishes. Off unless the person turns it on. */
    val readAloud: StateFlow<Boolean> = readAloudFlow.asStateFlow()

    fun setReadAloud(on: Boolean) {
        readAloudFlow.value = on
        store.edit().putBoolean(READ_ALOUD, on).apply()
    }

    private val suggestFlow = MutableStateFlow(store.getBoolean(SUGGEST, true))
    /** Show a few tappable replies under the assistant's answer. On unless turned off. */
    val suggest: StateFlow<Boolean> = suggestFlow.asStateFlow()

    fun setSuggest(on: Boolean) {
        suggestFlow.value = on
        store.edit().putBoolean(SUGGEST, on).apply()
    }

    private val speechOnlineFlow = MutableStateFlow(store.getBoolean(SPEECH_ONLINE, false))
    /** Let the phone's online speech service hear the mic when there's no offline speech. Off unless turned on. */
    val speechOnline: StateFlow<Boolean> = speechOnlineFlow.asStateFlow()

    fun setSpeechOnline(on: Boolean) {
        speechOnlineFlow.value = on
        store.edit().putBoolean(SPEECH_ONLINE, on).apply()
    }

    private val mainChatFlow = MutableStateFlow(store.getString(MAIN_CHAT, null))
    /** The conversation behind "Everything", made on the first message. */
    val mainChat: StateFlow<String?> = mainChatFlow.asStateFlow()

    fun setMainChat(id: String?) {
        mainChatFlow.value = id
        store.edit().putString(MAIN_CHAT, id).apply()
    }


    private val readTextsFlow = MutableStateFlow(store.getBoolean(READ_TEXTS, false))
    /** The assistant may read the phone's text messages. Off unless the person turns it on. */
    val readTexts: StateFlow<Boolean> = readTextsFlow.asStateFlow()

    fun setReadTexts(on: Boolean) {
        readTextsFlow.value = on
        store.edit().putBoolean(READ_TEXTS, on).apply()
    }

    /** RAIN held the assistant role the last time the app looked. */
    var wasAssistant: Boolean
        get() = store.getBoolean(WAS_ASSISTANT, false)
        set(value) = store.edit().putBoolean(WAS_ASSISTANT, value).apply()

    private val textsStoppedFlow = MutableStateFlow(store.getBoolean(TEXTS_STOPPED, false))
    /** Texts stopped because RAIN stopped being the assistant app; the Texts page says so. */
    val textsStopped: StateFlow<Boolean> = textsStoppedFlow.asStateFlow()

    fun setTextsStopped(on: Boolean) {
        textsStoppedFlow.value = on
        store.edit().putBoolean(TEXTS_STOPPED, on).apply()
    }

    private val phoneCalendarFlow = MutableStateFlow(store.getBoolean(PHONE_CALENDAR, false))
    /** The day brief reads the phone's own calendar. Off unless the person turns it on. */
    val phoneCalendar: StateFlow<Boolean> = phoneCalendarFlow.asStateFlow()

    fun setPhoneCalendar(on: Boolean) {
        phoneCalendarFlow.value = on
        store.edit().putBoolean(PHONE_CALENDAR, on).apply()
    }

    private companion object {
        const val READ_TEXTS = "read_texts"
        const val WAS_ASSISTANT = "was_assistant"
        const val TEXTS_STOPPED = "texts_stopped"
        const val PHONE_CALENDAR = "phone_calendar"
        const val LOOK = "look"
        const val SIZE = "ui_size"
        const val SET_UP = "set_up"
        const val READ_ALOUD = "read_aloud"
        const val SPEECH_ONLINE = "speech_online"
        const val SUGGEST = "reply_suggestions"
        const val MAIN_CHAT = "main_chat"
    }
}
