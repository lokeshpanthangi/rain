package saneai.rain

import uniffi.rain_core.ModelChoice
import uniffi.rain_core.Provider
import uniffi.rain_core.RainCore

/** One model to pick from a list: its id, a short name, and a line on what it's for. */
data class ModelOption(val id: String, val name: String, val note: String)

/** A small model that could run on the phone, with what it needs. */
data class LocalOption(val name: String, val size: String, val note: String)

/**
 * Which model answers, kept in RAIN's settings; the key comes from [KeyStore].
 *
 * The picker shows six kinds. "OpenAI-compatible" is the OpenAI wire format at
 * an address the person types, with its own key, so it never mixes with a
 * saved OpenAI key.
 */
object Models {
    enum class Kind(val label: String, val sub: String) {
        TRY("Try it", "Repeats what you say, no model needed"),
        PHONE("On this phone", "Runs here, nothing leaves the phone"),
        ANTHROPIC("Claude", "Anthropic, with your own key"),
        OPENAI("OpenAI", "With your own key"),
        COMPATIBLE("OpenAI-compatible", "Your own address, like OpenRouter, Groq or Ollama"),
        GEMINI("Gemini", "Google, with your own key"),
    }

    private const val KIND = "model.kind"
    private const val PROVIDER = "model.provider"
    private const val NAME = "model.name"
    private const val ADDRESS = "model.address"

    val claude = listOf(
        ModelOption("claude-opus-5-5", "Opus", "Most capable, for hard thinking"),
        ModelOption("claude-sonnet-5-5", "Sonnet", "Balanced, for everyday work"),
        ModelOption("claude-haiku-5-5", "Haiku", "Fastest and cheapest"),
    )

    val openAi = listOf(
        ModelOption("gpt-6.3-astra", "GPT-6.3 Astra", "Most capable, for hard thinking"),
        ModelOption("gpt-6.2-sol", "GPT-6.2 Sol", "Balanced, for everyday work"),
        ModelOption("gpt-6-luna", "GPT-6 Luna", "Fastest and cheapest"),
    )

    val gemini = emptyList<ModelOption>()

    /** Small open models RAIN can run on the phone in a later beta. */
    val local = listOf(
        LocalOption("Gemma 3n E2B", "about 1.5 GB", "Needs a phone with 6 GB of memory"),
        LocalOption("Qwen 3 1.7B", "about 1.1 GB", "Needs 4 GB of memory"),
        LocalOption("Llama 3.2 3B", "about 2 GB", "Needs 8 GB of memory"),
    )

    fun options(kind: Kind): List<ModelOption> = when (kind) {
        Kind.ANTHROPIC -> claude
        Kind.OPENAI -> openAi
        Kind.GEMINI -> gemini
        else -> emptyList()
    }

    fun provider(kind: Kind): Provider = when (kind) {
        Kind.TRY -> Provider.ECHO
        Kind.PHONE -> Provider.ON_DEVICE
        Kind.ANTHROPIC -> Provider.ANTHROPIC
        Kind.OPENAI, Kind.COMPATIBLE -> Provider.OPEN_AI
        Kind.GEMINI -> Provider.GEMINI
    }

    fun kind(core: RainCore): Kind {
        core.setting(KIND)?.let { saved -> Kind.entries.firstOrNull { it.name == saved }?.let { return it } }
        // Saved before the picker: work it out from the provider.
        return when (core.setting(PROVIDER)) {
            Provider.ON_DEVICE.name -> Kind.PHONE
            Provider.ANTHROPIC.name -> Kind.ANTHROPIC
            Provider.OPEN_AI.name -> if (address(core).isNotBlank()) Kind.COMPATIBLE else Kind.OPENAI
            Provider.GEMINI.name -> Kind.GEMINI
            else -> Kind.TRY
        }
    }

    fun name(core: RainCore): String = core.setting(NAME).orEmpty()

    fun address(core: RainCore): String = core.setting(ADDRESS).orEmpty()

    fun needsKey(kind: Kind): Boolean = kind == Kind.ANTHROPIC || kind == Kind.OPENAI || kind == Kind.GEMINI

    fun takesKey(kind: Kind): Boolean = needsKey(kind) || kind == Kind.COMPATIBLE

    fun keyName(kind: Kind): String = when (kind) {
        Kind.COMPATIBLE -> "key.compatible"
        else -> "key." + provider(kind).name.lowercase()
    }

    fun placeholder(kind: Kind): String = when (kind) {
        Kind.ANTHROPIC -> "claude-…"
        Kind.OPENAI -> "gpt-…"
        Kind.GEMINI -> "gemini-…"
        Kind.COMPATIBLE -> "For example llama3.2"
        else -> ""
    }

    /** The choice as it would be sent, for a test before saving. */
    fun choiceOf(kind: Kind, model: String, address: String, key: String?): ModelChoice = ModelChoice(
        provider = provider(kind),
        model = model.trim(),
        apiKey = key?.takeIf { it.isNotBlank() },
        baseUrl = address.trim().takeIf { kind == Kind.COMPATIBLE && it.isNotEmpty() },
    )

    fun save(core: RainCore, kind: Kind, model: String, address: String) {
        core.setSetting(KIND, kind.name)
        core.setSetting(PROVIDER, provider(kind).name)
        core.setSetting(NAME, model.trim())
        core.setSetting(ADDRESS, if (kind == Kind.COMPATIBLE) address.trim() else "")
    }

    /** The model for the next call, with its key read from the secure store. */
    fun choice(app: RainApp): ModelChoice {
        val core = app.core
        val kind = kind(core)
        // A server saved before the picker kept its key under OpenAI's name.
        val key = app.keys.get(keyName(kind))
            ?: if (kind == Kind.COMPATIBLE) app.keys.get("key.open_ai") else null
        return choiceOf(kind, name(core), address(core), key)
    }

    /** A short line for the header or Settings: which model answers. */
    fun label(core: RainCore): String {
        val kind = kind(core)
        val id = name(core)
        val named = options(kind).firstOrNull { it.id == id }?.name ?: id
        return when (kind) {
            Kind.TRY, Kind.PHONE -> kind.label
            else -> if (named.isBlank()) kind.label else "${kind.label} · $named"
        }
    }
}
