import Foundation
import Observation
import UIKit

/// What the screens show while RAIN uses tools: the action waiting for a
/// yes or no, and what RAIN is doing now.
@MainActor @Observable
final class Asking {
    static let shared = Asking()

    /// The action to ask about now, if any.
    var request: ToolApproval?
    /// What RAIN is doing now, like "Reading saneai.in".
    var doing: String?

    @ObservationIgnored fileprivate var answer: ((Bool) -> Void)?

    func reply(_ yes: Bool) {
        let send = answer
        answer = nil
        request = nil
        send?(yes)
    }
}

/// The setting that turns web search and page reading on or off.
let webAccessSetting = "web_access"

/// What the core asks of the app while it uses tools: the Keychain, the
/// person's yes for actions, and what's happening now. Routines in the
/// background use `quiet`, which never allows an action.
final class AppTools: ToolHost, @unchecked Sendable {
    static let shared = AppTools(background: false)
    static let quiet = AppTools(background: true)
    static let searchKey = webSearchSecretName()

    private let background: Bool
    private init(background: Bool) { self.background = background }

    func secret(name: String) -> String? { Keys.get(name) }

    func saveSecret(name: String, value: String?) { Keys.put(name, value) }

    func approve(request: ToolApproval) -> Bool {
        // The core always calls from a worker thread; waiting on the main
        // thread would freeze the screen, so that counts as no.
        if background || Thread.isMainThread { return false }
        let done = DispatchSemaphore(value: 0)
        let box = Answer()
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                let ask = Asking.shared
                ask.reply(false)
                ask.request = request
                ask.answer = { yes in
                    box.set(yes)
                    done.signal()
                }
            }
        }
        // No answer in five minutes counts as no.
        if done.wait(timeout: .now() + 300) == .timedOut {
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    if Asking.shared.request == request { Asking.shared.reply(false) }
                }
            }
            return false
        }
        return box.get()
    }

    func remindersChanged() {
        Reminders.sync()
        Routines.schedule()
    }

    /// iPhone apps can't set a Clock alarm, so the assistant sets a reminder instead.
    func setAlarm(hour: UInt8, minute: UInt8, label: String) -> Bool { false }

    // iPhone apps can't read SMS, so texts are never offered here.
    func canReadTexts() -> Bool { false }

    func textMessages(since: Int64, limit: UInt32) -> [TextMessage] { [] }

    // Only with the person there to watch and take over, never in the background.
    func hasBrowser() -> Bool { !background }

    /// Places and the map are Android only for now.
    func location() -> GeoPoint? { nil }

    func routeReady() {}

    func browser(command: BrowserCommand) -> BrowserPage {
        if Thread.isMainThread {
            return BrowserPage(url: "", title: "", snapshot: "", error: "The browser can't be used from here.", held: false)
        }
        let browser = DispatchQueue.main.sync { MainActor.assumeIsolated { Browser.shared } }
        return browser.run(command)
    }

    func runCode(run: CodeRun) -> CodeResult { CodeBox.shared.run(run) }

    /// Background helpers run on Android first; the iPhone keeps long work in the chat.
    func canRunJobs() -> Bool { false }

    func startJob(id: String) -> Bool { false }

    func jobChanged(id: String) {}

    func chatChanged(conversationId: String) {}

    func appSettings() -> [AppSetting] { [] }

    func setAppSetting(key: String, value: String) -> String? {
        "This setting isn't on iPhone yet."
    }

    func openLink(url: String) -> Bool {
        guard url.hasPrefix("https://"), let link = URL(string: url) else { return false }
        DispatchQueue.main.async { UIApplication.shared.open(link) }
        return true
    }

    func onActivity(text: String) {
        guard !background else { return }
        DispatchQueue.main.async { MainActor.assumeIsolated { Asking.shared.doing = text } }
    }

    private final class Answer: @unchecked Sendable {
        private let lock = NSLock()
        private var yes = false
        func set(_ value: Bool) { lock.lock(); yes = value; lock.unlock() }
        func get() -> Bool { lock.lock(); defer { lock.unlock() }; return yes }
    }
}
