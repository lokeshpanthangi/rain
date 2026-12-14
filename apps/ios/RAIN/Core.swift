import Foundation
import Security

/// The one RainCore for the app. It lives in Application Support, which
/// iOS backs up but never shows to other apps.
enum Store {
    static let core: RainCore = {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        do {
            return try RainCore.open(path: dir.appendingPathComponent("rain.db").path)
        } catch {
            fatalError("RAIN couldn't open its storage: \(error)")
        }
    }()
}

/// Model keys, kept in the Keychain on this device only.
enum Keys {
    private static let service = "in.saneai.rain.keys"

    private static func query(_ name: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: name,
        ]
    }

    static func get(_ name: String) -> String? {
        var q = query(name)
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: AnyObject?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let data = out as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func put(_ name: String, _ value: String?) {
        SecItemDelete(query(name) as CFDictionary)
        let clean = value?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !clean.isEmpty else { return }
        var q = query(name)
        q[kSecValueData as String] = Data(clean.utf8)
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
    }

    static func has(_ name: String) -> Bool { get(name) != nil }
}

/// One model to pick from a list: its id, a short name, and a line on what it's for.
struct ModelOption: Identifiable, Hashable {
    let id: String
    let name: String
    let note: String
}

/// A small model that could run on the phone, with what it needs.
struct LocalOption: Identifiable, Hashable {
    var id: String { name }
    let name: String
    let size: String
    let note: String
}

/// Which model answers, kept in RAIN's settings; the key comes from [Keys].
///
/// The picker shows six kinds. "OpenAI-compatible" is the OpenAI wire format
/// at an address the person types, with its own key.
enum Models {
    enum Kind: String, CaseIterable, Identifiable {
        case tryIt = "TRY", phone = "PHONE", anthropic = "ANTHROPIC", openAi = "OPENAI", compatible = "COMPATIBLE", gemini = "GEMINI"
        var id: String { rawValue }
        var label: String {
            switch self {
            case .tryIt: return "Try it"
            case .phone: return "On this iPhone"
            case .anthropic: return "Claude"
            case .openAi: return "OpenAI"
            case .compatible: return "OpenAI-compatible"
            case .gemini: return "Gemini"
            }
        }
        var sub: String {
            switch self {
            case .tryIt: return "Repeats what you say, no model needed"
            case .phone: return "Apple Intelligence, nothing leaves the iPhone"
            case .anthropic: return "Anthropic, with your own key"
            case .openAi: return "With your own key"
            case .compatible: return "Your own address, like OpenRouter, Groq or Ollama"
            case .gemini: return "Google, with your own key"
            }
        }
    }

    private static let kindKey = "model.kind"
    private static let providerKey = "model.provider"
    private static let nameKey = "model.name"
    private static let addressKey = "model.address"

    static let claude = [
        ModelOption(id: "claude-opus-5-5", name: "Opus", note: "Most capable, for hard thinking"),
        ModelOption(id: "claude-sonnet-5-5", name: "Sonnet", note: "Balanced, for everyday work"),
        ModelOption(id: "claude-haiku-5-5", name: "Haiku", note: "Fastest and cheapest"),
    ]

    static let openAiModels = [
        ModelOption(id: "gpt-6.3-astra", name: "GPT-6.3 Astra", note: "Most capable, for hard thinking"),
        ModelOption(id: "gpt-6.2-sol", name: "GPT-6.2 Sol", note: "Balanced, for everyday work"),
        ModelOption(id: "gpt-6-luna", name: "GPT-6 Luna", note: "Fastest and cheapest"),
    ]

    /// Small open models RAIN can run on the phone in a later beta.
    static let local = [
        LocalOption(name: "Gemma 3n E2B", size: "about 1.5 GB", note: "Needs 6 GB of memory"),
        LocalOption(name: "Qwen 3 1.7B", size: "about 1.1 GB", note: "Needs 4 GB of memory"),
        LocalOption(name: "Llama 3.2 3B", size: "about 2 GB", note: "Needs 8 GB of memory"),
    ]

    static func options(_ k: Kind) -> [ModelOption] {
        switch k {
        case .anthropic: return claude
        case .openAi: return openAiModels
        default: return []
        }
    }

    static func provider(_ k: Kind) -> Provider {
        switch k {
        case .tryIt: return .echo
        case .phone: return .onDevice
        case .anthropic: return .anthropic
        case .openAi, .compatible: return .openAi
        case .gemini: return .gemini
        }
    }

    static func code(_ p: Provider) -> String {
        switch p {
        case .echo: return "ECHO"
        case .onDevice: return "ON_DEVICE"
        case .anthropic: return "ANTHROPIC"
        case .openAi: return "OPEN_AI"
        case .gemini: return "GEMINI"
        }
    }

    private static func setting(_ key: String) -> String { ((try? Store.core.setting(key: key)) ?? nil) ?? "" }

    static func kind() -> Kind {
        if let k = Kind(rawValue: setting(kindKey)) { return k }
        // Saved before the picker: work it out from the provider.
        switch setting(providerKey) {
        case "ON_DEVICE": return .phone
        case "ANTHROPIC": return .anthropic
        case "OPEN_AI": return address().isEmpty ? .openAi : .compatible
        case "GEMINI": return .gemini
        default: return .tryIt
        }
    }

    static func name() -> String { setting(nameKey) }
    static func address() -> String { setting(addressKey) }

    static func needsKey(_ k: Kind) -> Bool { k == .anthropic || k == .openAi || k == .gemini }
    static func takesKey(_ k: Kind) -> Bool { needsKey(k) || k == .compatible }

    static func keyName(_ k: Kind) -> String {
        k == .compatible ? "key.compatible" : "key." + code(provider(k)).lowercased()
    }

    static func placeholder(_ k: Kind) -> String {
        switch k {
        case .anthropic: return "claude-…"
        case .openAi: return "gpt-…"
        case .gemini: return "gemini-…"
        case .compatible: return "For example llama3.2"
        default: return ""
        }
    }

    /// The choice as it would be sent, for a test before saving.
    static func choice(_ k: Kind, model: String, address: String, key: String?) -> ModelChoice {
        let a = address.trimmingCharacters(in: .whitespaces)
        let typed = key?.trimmingCharacters(in: .whitespaces) ?? ""
        return ModelChoice(
            provider: provider(k),
            model: model.trimmingCharacters(in: .whitespaces),
            apiKey: typed.isEmpty ? nil : typed,
            baseUrl: k == .compatible && !a.isEmpty ? a : nil
        )
    }

    static func save(_ k: Kind, name: String, address: String) throws {
        try Store.core.setSetting(key: kindKey, value: k.rawValue)
        try Store.core.setSetting(key: providerKey, value: code(provider(k)))
        try Store.core.setSetting(key: nameKey, value: name.trimmingCharacters(in: .whitespaces))
        try Store.core.setSetting(key: addressKey, value: k == .compatible ? address.trimmingCharacters(in: .whitespaces) : "")
    }

    /// The model for the next call, with its key read from the Keychain.
    static func choice() -> ModelChoice {
        let k = kind()
        // A server saved before the picker kept its key under OpenAI's name.
        let key = Keys.get(keyName(k)) ?? (k == .compatible ? Keys.get("key.open_ai") : nil)
        return choice(k, model: name(), address: address(), key: key)
    }
}

/// Text that can be shown as is.
func friendly(_ error: Error) -> String {
    guard let e = error as? RainError else { return "Something went wrong. Try again." }
    switch e {
    case .Storage(let r), .InvalidInput(let r), .Model(let r), .Network(let r), .Callback(let r):
        return r
    case .RateLimited(let r, _):
        return r
    case .NotFound:
        return "That item no longer exists."
    case .NoLocalModel:
        return "This iPhone has no on-device model. Pick a cloud model in Settings."
    }
}

/// Run a core call off the main thread.
func work<T: Sendable>(_ block: @escaping @Sendable () throws -> T) async -> Result<T, Error> {
    await Task.detached(priority: .userInitiated) { Result { try block() } }.value
}

/// A listener that just lets the reply finish.
final class QuietListener: ReplyListener, @unchecked Sendable {
    func onText(text: String) -> Bool { true }
}

private let timeOnly: DateFormatter = {
    let f = DateFormatter(); f.timeStyle = .short; f.dateStyle = .none; return f
}()
private let dateOnly: DateFormatter = {
    let f = DateFormatter(); f.timeStyle = .none; f.dateStyle = .medium; return f
}()

func whenText(_ unix: Int64) -> String {
    let d = Date(timeIntervalSince1970: TimeInterval(unix))
    return Calendar.current.isDateInToday(d) ? timeOnly.string(from: d) : dateOnly.string(from: d)
}

func dateTimeText(_ unix: Int64) -> String {
    let d = Date(timeIntervalSince1970: TimeInterval(unix))
    return dateOnly.string(from: d) + " at " + timeOnly.string(from: d)
}
