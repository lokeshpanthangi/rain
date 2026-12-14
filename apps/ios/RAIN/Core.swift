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

/// Which model answers, kept in RAIN's settings; the key comes from [Keys].
enum Models {
    static let all: [Provider] = [.echo, .onDevice, .anthropic, .openAi, .gemini]

    private static let providerKey = "model.provider"
    private static let nameKey = "model.name"
    private static let addressKey = "model.address"

    static func code(_ p: Provider) -> String {
        switch p {
        case .echo: return "ECHO"
        case .onDevice: return "ON_DEVICE"
        case .anthropic: return "ANTHROPIC"
        case .openAi: return "OPEN_AI"
        case .gemini: return "GEMINI"
        }
    }

    static func provider() -> Provider {
        let saved = (try? Store.core.setting(key: providerKey)) ?? nil
        return all.first { code($0) == saved } ?? .echo
    }

    static func name() -> String { ((try? Store.core.setting(key: nameKey)) ?? nil) ?? "" }
    static func address() -> String { ((try? Store.core.setting(key: addressKey)) ?? nil) ?? "" }

    static func save(_ p: Provider, name: String, address: String) throws {
        try Store.core.setSetting(key: providerKey, value: code(p))
        try Store.core.setSetting(key: nameKey, value: name.trimmingCharacters(in: .whitespaces))
        try Store.core.setSetting(key: addressKey, value: address.trimmingCharacters(in: .whitespaces))
    }

    static func keyName(_ p: Provider) -> String { "key." + code(p).lowercased() }

    static func choice() -> ModelChoice {
        let p = provider()
        let address = address()
        return ModelChoice(provider: p, model: name(), apiKey: Keys.get(keyName(p)), baseUrl: address.isEmpty ? nil : address)
    }

    static func label(_ p: Provider) -> String {
        switch p {
        case .echo: return "Try it (echo)"
        case .onDevice: return "On this iPhone"
        case .anthropic: return "Claude (Anthropic)"
        case .openAi: return "OpenAI or compatible"
        case .gemini: return "Gemini (Google)"
        }
    }

    static func needsKey(_ p: Provider) -> Bool { p == .anthropic || p == .openAi || p == .gemini }

    static func placeholder(_ p: Provider) -> String { p == .anthropic ? "claude-haiku-5-5" : "Model name" }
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
