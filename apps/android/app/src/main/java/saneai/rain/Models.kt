package saneai.rain

import uniffi.rain_core.ModelChoice
import uniffi.rain_core.Provider
import uniffi.rain_core.RainCore

/** Which model answers, kept in RAIN's settings; the key comes from [KeyStore]. */
object Models {
    private const val PROVIDER = "model.provider"
    private const val NAME = "model.name"
    private const val ADDRESS = "model.address"

    fun provider(core: RainCore): Provider =
        core.setting(PROVIDER)?.let { saved -> Provider.entries.firstOrNull { it.name == saved } }
            ?: Provider.ECHO

    fun name(core: RainCore): String = core.setting(NAME).orEmpty()

    fun address(core: RainCore): String = core.setting(ADDRESS).orEmpty()

    fun save(core: RainCore, provider: Provider, name: String, address: String) {
        core.setSetting(PROVIDER, provider.name)
        core.setSetting(NAME, name.trim())
        core.setSetting(ADDRESS, address.trim())
    }

    fun keyName(provider: Provider): String = "key." + provider.name.lowercase()

    /** The model for the next call, with its key read from the secure store. */
    fun choice(app: RainApp): ModelChoice {
        val core = app.core
        val provider = provider(core)
        return ModelChoice(
            provider = provider,
            model = name(core),
            apiKey = app.keys.get(keyName(provider)),
            baseUrl = address(core).ifBlank { null },
        )
    }

    fun label(provider: Provider): String = when (provider) {
        Provider.ECHO -> "Try it (echo)"
        Provider.ON_DEVICE -> "On this phone"
        Provider.ANTHROPIC -> "Claude (Anthropic)"
        Provider.OPEN_AI -> "OpenAI or compatible"
        Provider.GEMINI -> "Gemini (Google)"
    }

    fun needsKey(provider: Provider): Boolean =
        provider == Provider.ANTHROPIC || provider == Provider.OPEN_AI || provider == Provider.GEMINI

    fun placeholder(provider: Provider): String = when (provider) {
        Provider.ANTHROPIC -> "claude-haiku-5-5"
        Provider.OPEN_AI -> "Model name"
        Provider.GEMINI -> "Model name"
        else -> ""
    }
}
