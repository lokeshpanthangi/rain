import AVFoundation
import Foundation
import Observation
import Speech

/// Speaking and listening with the iPhone's own speech tools. The mic is
/// only on while the person is speaking; words are turned into text on the
/// iPhone where it can. Replies are read aloud with the system voice.
@MainActor @Observable
final class Voice: NSObject {
    static let shared = Voice()

    private(set) var listening = false
    /// How loud the person is speaking, 0 to 1, for the bars.
    private(set) var level: Float = 0
    /// The message being read aloud, if any.
    private(set) var speaking: String?

    @ObservationIgnored private let engine = AVAudioEngine()
    @ObservationIgnored private var request: SFSpeechAudioBufferRecognitionRequest?
    @ObservationIgnored private var task: SFSpeechRecognitionTask?
    @ObservationIgnored private var lastWords = ""
    @ObservationIgnored private let synth = AVSpeechSynthesizer()

    override private init() {
        super.init()
        synth.delegate = self
    }

    /// Asks for speech and mic access if needed; answers whether both are allowed.
    func allow() async -> Bool {
        let speech: Bool = await withCheckedContinuation { done in
            SFSpeechRecognizer.requestAuthorization { done.resume(returning: $0 == .authorized) }
        }
        guard speech else { return false }
        return await AVAudioApplication.requestRecordPermission()
    }

    /// Words heard in earlier stretches, before the recogniser closed one.
    @ObservationIgnored private var heard = ""
    @ObservationIgnored private var onWords: ((String) -> Void)?
    @ObservationIgnored private var onError: ((String) -> Void)?
    /// Stretches in a row that ended in an error with nothing heard.
    @ObservationIgnored private var failures = 0
    @ObservationIgnored private var online = false
    @ObservationIgnored private var recognizer: SFSpeechRecognizer?
    @ObservationIgnored private let feed = Feed()

    /// Listens until `stopListening()`: a pause doesn't end it. When the
    /// recogniser closes a stretch after a silence, its words are kept and a
    /// new stretch starts on the same mic. `onWords` gets everything heard so far.
    func listen(onWords: @escaping (String) -> Void, onError: @escaping (String) -> Void) {
        stopSpeaking()
        if listening { end() }
        guard let recognizer = SFSpeechRecognizer(), recognizer.isAvailable else {
            onError("Speech recognition isn't available on this iPhone right now.")
            return
        }
        // Offline first: words are turned into text on the iPhone. Apple's
        // online speech hears the mic only when the person has allowed it.
        online = UserDefaults.standard.bool(forKey: Prefs.speechOnline)
        if !recognizer.supportsOnDeviceRecognition && !online {
            onError("This iPhone has no offline speech for this language. Turn on Online speech to text in Settings to use the mic.")
            return
        }
        self.onError = onError
        failures = 0
        do {
            let session = AVAudioSession.sharedInstance()
            try session.setCategory(.record, mode: .measurement, options: .duckOthers)
            try session.setActive(true, options: .notifyOthersOnDeactivation)
            self.recognizer = recognizer
            self.onWords = onWords
            heard = ""
            lastWords = ""
            let input = engine.inputNode
            let format = input.outputFormat(forBus: 0)
            input.removeTap(onBus: 0)
            let feed = self.feed
            input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
                feed.append(buffer)
                let loud = Voice.loudness(buffer)
                Task { @MainActor in self?.level = loud }
            }
            engine.prepare()
            try engine.start()
            listening = true
            stretch()
        } catch {
            end()
            onError("The mic couldn't start. Try again.")
        }
    }

    private func join(_ a: String, _ b: String) -> String {
        [a, b].filter { !$0.isEmpty }.joined(separator: " ")
    }

    /// One recognition task. When it ends on its own, keep its words and start the next.
    private func stretch() {
        guard listening, let recognizer else { return }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.shouldReportPartialResults = true
        request.addsPunctuation = true
        request.requiresOnDeviceRecognition = recognizer.supportsOnDeviceRecognition || !online
        self.request = request
        feed.set(request)
        lastWords = ""
        task = recognizer.recognitionTask(with: request) { [weak self] result, error in
            let words = result?.bestTranscription.formattedString
            let final = result?.isFinal ?? false
            Task { @MainActor in
                guard let self, self.request === request else { return }
                if let words {
                    self.lastWords = words
                    self.failures = 0
                    self.onWords?(self.join(self.heard, words))
                }
                if error != nil && words == nil && self.lastWords.isEmpty {
                    self.failures += 1
                    if self.failures >= 4 {
                        let tell = self.onError
                        let nothing = self.heard.isEmpty
                        self.task = nil
                        self.request = nil
                        self.end()
                        if nothing { tell?("The iPhone's speech stopped before it caught your words. Try the mic again.") }
                        return
                    }
                }
                if final || error != nil {
                    self.heard = self.join(self.heard, self.lastWords)
                    self.task = nil
                    self.request = nil
                    // Still listening: the pause didn't mean stop.
                    if self.listening { self.stretch() }
                }
            }
        }
    }

    /// Stops the mic. What was heard is already in the message box.
    func stopListening() {
        guard listening else { return }
        end()
    }

    private func end() {
        listening = false
        engine.stop()
        engine.inputNode.removeTap(onBus: 0)
        feed.set(nil)
        request?.endAudio()
        task?.finish()
        task = nil
        request = nil
        onWords = nil
        onError = nil
        level = 0
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    nonisolated private static func loudness(_ buffer: AVAudioPCMBuffer) -> Float {
        guard let data = buffer.floatChannelData?[0] else { return 0 }
        let n = Int(buffer.frameLength)
        guard n > 0 else { return 0 }
        var sum: Float = 0
        for i in 0..<n { sum += data[i] * data[i] }
        let rms = (sum / Float(n)).squareRoot()
        return min(1, rms * 12)
    }

    func speak(key: String, text: String) {
        stopSpeaking()
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .spokenAudio, options: .duckOthers)
        try? AVAudioSession.sharedInstance().setActive(true)
        let plain = text
            .replacingOccurrences(of: "[*_`#>]+", with: "", options: .regularExpression)
            .replacingOccurrences(of: "\\[([^\\]]+)\\]\\([^)]+\\)", with: "$1", options: .regularExpression)
        let words = AVSpeechUtterance(string: plain)
        words.voice = AVSpeechSynthesisVoice(language: Locale.current.identifier.replacingOccurrences(of: "_", with: "-"))
            ?? AVSpeechSynthesisVoice(language: "en-US")
        speaking = key
        synth.speak(words)
    }

    func stopSpeaking() {
        if synth.isSpeaking { synth.stopSpeaking(at: .immediate) }
        speaking = nil
    }
}

extension Voice: AVSpeechSynthesizerDelegate {
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        Task { @MainActor in
            if !synthesizer.isSpeaking { self.speaking = nil }
        }
    }
}

/// Small choices about how the app looks and behaves. Nothing secret here.
enum Prefs {
    static let look = "ui.look"
    static let size = "ui.size"
    static let setUp = "ui.setUp"
    static let readAloud = "ui.readAloud"
    /// Let Apple's online speech hear the mic when the iPhone has no offline speech. Off unless turned on.
    static let speechOnline = "ui.speechOnline"
    static let mainChat = "ui.mainChat"
    /// Tappable replies under each answer; on unless turned off (stored as "off").
    static let suggestOff = "ui.suggestOff"
}

/// Hands mic audio to whichever recognition request is current. The mic's
/// tap runs off the main thread, so the swap is behind a lock.
final class Feed: @unchecked Sendable {
    private let lock = NSLock()
    private var request: SFSpeechAudioBufferRecognitionRequest?

    func set(_ request: SFSpeechAudioBufferRecognitionRequest?) {
        lock.lock(); self.request = request; lock.unlock()
    }

    func append(_ buffer: AVAudioPCMBuffer) {
        lock.lock(); let r = request; lock.unlock()
        r?.append(buffer)
    }
}
