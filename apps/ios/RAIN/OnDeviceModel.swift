import Foundation
#if canImport(FoundationModels)
import FoundationModels
#endif

/// Apple's on-device model (Apple Intelligence, iOS 26 and later) behind the
/// core's LocalModel hook. Nothing leaves the phone.
final class OnDeviceModel: LocalModel, @unchecked Sendable {
    static let shared = OnDeviceModel()

    private static let maxChars = 6_000

    func describe() -> String {
        #if canImport(FoundationModels)
        if #available(iOS 26.0, *) {
            switch SystemLanguageModel.default.availability {
            case .available:
                return "Apple Intelligence is ready on this iPhone. Replies never leave it."
            case .unavailable(.deviceNotEligible):
                return "This iPhone can't run Apple Intelligence. Pick a cloud model instead."
            case .unavailable(.appleIntelligenceNotEnabled):
                return "Turn on Apple Intelligence in the Settings app to use it here."
            case .unavailable(.modelNotReady):
                return "Apple Intelligence is still downloading. Try again later."
            case .unavailable:
                return "Apple Intelligence isn't available right now."
            }
        }
        #endif
        return "On-device replies need iOS 26 with Apple Intelligence."
    }

    func isAvailable() -> Bool {
        #if canImport(FoundationModels)
        if #available(iOS 26.0, *) {
            return SystemLanguageModel.default.isAvailable
        }
        #endif
        return false
    }

    func generate(instructions: String, turns: [ChatTurn], listener: ReplyListener) throws -> String {
        #if canImport(FoundationModels)
        if #available(iOS 26.0, *) {
            let prompt = Self.transcript(turns)
            let box = Outcome()
            let done = DispatchSemaphore(value: 0)
            Task.detached {
                do {
                    let session = LanguageModelSession(instructions: instructions)
                    var sent = ""
                    for try await snapshot in session.streamResponse(to: prompt) {
                        let text = snapshot.content
                        guard text.count > sent.count, text.hasPrefix(sent) else { continue }
                        let piece = String(text.dropFirst(sent.count))
                        sent = text
                        if !listener.onText(text: piece) { break }
                    }
                    box.result = .success(sent)
                } catch {
                    box.result = .failure(error)
                }
                done.signal()
            }
            done.wait()
            switch box.result {
            case .success(let text): return text
            case .failure(let error): throw RainError.Model(reason: "The on-device model couldn't answer: \(error.localizedDescription)")
            case .none: throw RainError.Model(reason: "The on-device model couldn't answer.")
            }
        }
        #endif
        throw RainError.NoLocalModel
    }

    /// The chat as a plain transcript, newest turns kept when it runs long.
    private static func transcript(_ turns: [ChatTurn]) -> String {
        var kept: [String] = []
        var size = 0
        for turn in turns.reversed() {
            let line = (turn.role == .assistant ? "RAIN: " : "Person: ") + turn.text
            if size + line.count > maxChars && !kept.isEmpty { break }
            kept.insert(line, at: 0)
            size += line.count
        }
        return kept.joined(separator: "\n\n") + "\n\nRAIN:"
    }

    private final class Outcome: @unchecked Sendable {
        var result: Result<String, Error>?
    }
}
