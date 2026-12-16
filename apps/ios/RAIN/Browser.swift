import Foundation
import Observation
import SwiftUI
import UIKit
import WebKit

/// The phone's own browser, for the assistant to use: one WKWebView with its
/// own website data store, apart from Safari, which Settings can clear. The
/// core decides what may be done; this only does it. Commands come from the
/// chat's worker thread and wait here for the page to settle.
@MainActor @Observable
final class Browser: NSObject, WKNavigationDelegate, WKUIDelegate {
    static let shared = Browser()

    /// The browser has a page open: the chat shows a pill to watch it.
    var active = false
    /// The browser sheet is on screen. Pictures, fonts and video load only then.
    var showing = false {
        didSet { if showing != oldValue { lean(!showing) } }
    }
    /// Sites that keep a sign-in or cookies here, for Connections.
    var sites: [String] = []
    /// The person has taken over; the assistant waits.
    var held = false
    /// Goes up each time the person hands back a browser the assistant was waiting on.
    var handBacks = 0
    /// The assistant tried to act while the person held the browser.
    @ObservationIgnored private var paused = false

    /// The person is done: the browser is the assistant's again, and a paused task goes on.
    func handBack() {
        held = false
        // Minimise: the page stays open for the assistant, the chat comes back.
        showing = false
        if paused {
            paused = false
            handBacks += 1
        }
    }
    /// The assistant is acting in the browser right now.
    var working = false
    /// The colour of the space the assistant works for, so the browser glows in it.
    var space: String?
    /// The person opened the browser themselves, from the button by the tabs.
    @ObservationIgnored private var own = false

    /// The browser button: the person browses on their own. While the
    /// assistant is acting, it just shows the page.
    func openForPerson() {
        if !working {
            own = true
            held = true
            if web == nil || url.isEmpty, let start = URL(string: "https://www.google.com/") {
                webView().load(URLRequest(url: start))
                active = true
            }
        }
        showing = true
    }

    /// The person typed in the address bar: a web address, or else a search.
    func visit(_ text: String) {
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty else { return }
        let looksLikeAddress = !words.contains(" ") && words.contains(".")
        var target: URL?
        if looksLikeAddress {
            target = URL(string: words.hasPrefix("http://") || words.hasPrefix("https://") ? words : "https://" + words)
        }
        if target == nil {
            var parts = URLComponents(string: "https://www.google.com/search")!
            parts.queryItems = [URLQueryItem(name: "q", value: words)]
            target = parts.url
        }
        guard let target else { return }
        webView().load(URLRequest(url: target))
        active = true
    }

    func goBack() { if let web, web.canGoBack { web.goBack() } }

    /// The sheet was closed: a browser the person opened goes back to the assistant.
    func sheetClosed() {
        if own {
            own = false
            handBack()
        } else {
            showing = false
        }
    }
    var url = ""
    var title = ""

    @ObservationIgnored private var web: WKWebView?
    @ObservationIgnored private var loading = false
    @ObservationIgnored private var loaded: (() -> Void)?
    @ObservationIgnored private let script = browserScript()
    @ObservationIgnored private var lastUse = Date()
    @ObservationIgnored private var leanRules: WKContentRuleList?
    @ObservationIgnored private var idle: Task<Void, Never>?

    /// Ten idle minutes and the page is let go; sign-ins stay on disk.
    private static let idleSeconds: UInt64 = 600

    private var store: WKWebsiteDataStore { WKWebsiteDataStore(forIdentifier: Self.storeID) }

    /// RAIN's own store: sign-ins here stay apart from Safari and other apps.
    private static let storeID = UUID(uuidString: "6E1C8F2A-3B5D-4E7A-9C10-5A2B7D3E4F61")!

    func webView() -> WKWebView {
        if let web { return web }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = WKWebsiteDataStore(forIdentifier: Self.storeID)
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.allowsInlineMediaPlayback = true
        // Before each page's own scripts: note what it listens to taps on.
        config.userContentController.addUserScript(
            WKUserScript(source: browserStartScript(), injectionTime: .atDocumentStart, forMainFrameOnly: false)
        )
        let view = WKWebView(frame: UIScreen.main.bounds, configuration: config)
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = false
        web = view
        lean(!showing)
        Self.keepOffBackups()
        return view
    }

    /// While nobody watches, pictures, fonts, video, sound and ad servers are skipped.
    private func lean(_ on: Bool) {
        guard let web else { return }
        let content = web.configuration.userContentController
        if !on {
            if let leanRules { content.remove(leanRules) }
            return
        }
        if let leanRules { content.add(leanRules); return }
        WKContentRuleListStore.default().compileContentRuleList(
            forIdentifier: "rain.lean.1",
            encodedContentRuleList: Self.leanJSON
        ) { list, _ in
            Task { @MainActor in
                guard let list else { return }
                self.leanRules = list
                if !self.showing, let web = self.web { web.configuration.userContentController.add(list) }
            }
        }
    }

    private static let adHosts = [
        "doubleclick.net", "googlesyndication.com", "googleadservices.com", "google-analytics.com",
        "googletagmanager.com", "googletagservices.com", "adservice.google.com", "amazon-adsystem.com",
        "facebook.net", "scorecardresearch.com", "taboola.com", "outbrain.com", "criteo.com", "criteo.net",
        "adnxs.com", "rubiconproject.com", "pubmatic.com", "openx.net", "hotjar.com", "segment.io",
        "mixpanel.com", "quantserve.com", "moatads.com", "chartbeat.com",
    ]

    private static let leanJSON: String = {
        var rules: [[String: Any]] = [[
            "trigger": ["url-filter": ".*", "resource-type": ["image", "font", "media"]],
            "action": ["type": "block"],
        ]]
        for host in adHosts {
            let escaped = host.replacingOccurrences(of: ".", with: "\\.")
            rules.append([
                "trigger": ["url-filter": "^[^:]+://+([^:/]+\\.)?\(escaped)[:/]"],
                "action": ["type": "block"],
            ])
        }
        let data = (try? JSONSerialization.data(withJSONObject: rules)) ?? Data("[]".utf8)
        return String(decoding: data, as: UTF8.self)
    }()

    /// The browser's sign-ins stay on this iPhone: its data is left out of backups.
    private static func keepOffBackups() {
        var dir = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("WebKit", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? dir.setResourceValues(values)
    }

    /// Lets an idle page go after ten minutes to free memory. Sign-ins stay.
    private func scheduleIdle() {
        lastUse = Date()
        idle?.cancel()
        idle = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: Self.idleSeconds * 1_000_000_000)
            guard let self, !Task.isCancelled, !self.showing, !self.held, !self.working else { return }
            self.web?.stopLoading()
            self.web = nil
            self.active = false
        }
    }

    /// The sites that remember you in this browser.
    func loadSites() {
        store.fetchDataRecords(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes()) { records in
            let names = Set(records.map(\.displayName)).sorted()
            Task { @MainActor in self.sites = names }
        }
    }

    /// Signs out of one site: its cookies and stored data go.
    func forget(_ site: String) {
        let store = self.store
        store.fetchDataRecords(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes()) { records in
            let gone = records.filter { $0.displayName == site }
            store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), for: gone) {
                Task { @MainActor in self.sites.removeAll { $0 == site } }
            }
        }
    }

    /// Sites that refuse to sign people in inside an app's browser.
    static func refusesSignIn(_ address: String) -> Bool {
        guard let host = URL(string: address)?.host?.lowercased() else { return false }
        return host == "accounts.google.com" || host.hasSuffix(".accounts.google.com")
    }

    // Only web pages: tel:, mailto: and app links don't leave this browser.
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        let scheme = action.request.url?.scheme?.lowercased() ?? ""
        return ["http", "https", "about"].contains(scheme) ? .allow : .cancel
    }

    func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
        loading = true
        url = webView.url?.absoluteString ?? url
    }

    // The new page is on screen: enough to start reading it.
    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        url = webView.url?.absoluteString ?? url
        let done = loaded
        loaded = nil
        done?()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        finished(webView)
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        finished(webView)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        finished(webView)
    }

    private func finished(_ view: WKWebView) {
        loading = false
        url = view.url?.absoluteString ?? url
        title = view.title ?? ""
        let done = loaded
        loaded = nil
        done?()
    }

    // No camera or microphone for pages.
    func webView(
        _ webView: WKWebView,
        requestMediaCapturePermissionFor origin: WKSecurityOrigin,
        initiatedByFrame frame: WKFrameInfo,
        type: WKMediaCaptureType
    ) async -> WKPermissionDecision { .deny }

    /// Clear everything sites stored here: cookies, sign-ins, storage, cache.
    func clear() {
        web?.stopLoading()
        web?.load(URLRequest(url: URL(string: "about:blank")!))
        WKWebsiteDataStore(forIdentifier: Self.storeID).removeData(
            ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(),
            modifiedSince: .distantPast
        ) {}
        web = nil
        url = ""
        title = ""
        active = false
        showing = false
        held = false
        paused = false
        sites = []
    }

    /// Close the page; sign-ins stay until the person clears them.
    func close() {
        web?.stopLoading()
        web = nil
        active = false
        showing = false
        held = false
        paused = false
    }

    // MARK: Commands from the worker thread

    /// Do one command and return the page after it. Never on the main thread.
    nonisolated func run(_ command: BrowserCommand) -> BrowserPage {
        if Thread.isMainThread { return Self.failed("The browser can't be used from here.", "", "") }
        // Closing works even while the person holds the browser: they asked for it.
        if case .close = command {
            _ = onMain { done in self.close(); done(true) }
            return BrowserPage(url: "", title: "", snapshot: "", error: nil, held: false)
        }
        guard let state = onMain({ done in
            if self.held { self.paused = true }
            done((self.held, self.url, self.title))
        }) else {
            return Self.failed("The browser didn't answer.", "", "")
        }
        if state.0 { return BrowserPage(url: state.1, title: state.2, snapshot: "", error: nil, held: true) }
        _ = onMain { done in self.working = true; done(true) }
        defer { _ = onMain { done in self.working = false; self.scheduleIdle(); done(true) } }

        switch command {
        case .open(let address):
            guard let target = URL(string: address) else { return failed("That isn't a web address.") }
            let wait = Waiter()
            _ = onMain { done in
                self.loaded = { wait.signal() }
                self.webView().load(URLRequest(url: target))
                self.active = true
                done(true)
            }
            if !settle(wait) { return failed("The page took too long to load.") }
        case .read:
            if !hasPage() { return failed("No page is open. Open one first.") }
        case .tap(let target):
            if let problem = act("window.__rain.tap(\(quote(target)))") { return problem }
        case .type(let target, let text, let submit):
            if let problem = act("window.__rain.type(\(quote(target)), \(quote(text)), \(submit))") { return problem }
        case .scroll(let down):
            if let problem = act("window.__rain.scroll(\(down))") { return problem }
        case .back:
            let wait = Waiter()
            let went = onMain { done in
                guard let web = self.web, web.canGoBack else { return done(false) }
                self.loaded = { wait.signal() }
                web.goBack()
                done(true)
            }
            if went != true { return failed("There's no page to go back to.") }
            _ = settle(wait)
        case .show:
            if !hasPage() { return failed("No page is open. Open one first.") }
            _ = onMain { done in self.showing = true; done(true) }
        case .secret:
            // RAIN's own password box isn't on the iPhone yet: the person types it in the page.
            return failed("On the iPhone the person types passwords and codes in the page themselves for now. Ask them to, then carry on.")
        case .close:
            break
        }
        return snapshot()
    }

    private nonisolated func hasPage() -> Bool {
        onMain { done in done(self.web != nil) } ?? false
    }

    /// Run an action in the page, then wait for anything it set loading.
    private nonisolated func act(_ js: String) -> BrowserPage? {
        if !hasPage() { return failed("No page is open. Open one first.") }
        let wait = Waiter()
        _ = onMain { done in self.loaded = { wait.signal() }; done(true) }
        guard let answer = eval(js) else { return failed("The page didn't answer.") }
        if let error = answer["error"] as? String, !error.isEmpty { return failed(error) }
        // A tap may start a new page a moment later.
        var busy = false
        for _ in 0..<5 {
            busy = onMain { done in done(self.loading) } ?? false
            if busy { break }
            Thread.sleep(forTimeInterval: 0.06)
        }
        if busy { _ = settle(wait) } else { ready() }
        return nil
    }

    private nonisolated func settle(_ wait: Waiter) -> Bool {
        let done = wait.wait(seconds: 20)
        ready()
        return done
    }

    /// Pages built by scripts keep drawing after they show. Look every 120 ms
    /// and go on once the text is the same twice, or after 1.5 seconds.
    private nonisolated func ready() {
        var last = -1
        let until = Date().addingTimeInterval(1.5)
        while Date() < until {
            let raw: Int?? = onMain { done in
                guard let web = self.web else { return done(nil) }
                web.evaluateJavaScript(
                    "(document.readyState=='loading'?-1:(document.body?document.body.innerText.length:0))"
                ) { value, _ in done((value as? NSNumber)?.intValue) }
            }
            guard let now = raw ?? nil else { return }
            if now >= 0 && now == last { return }
            last = now
            Thread.sleep(forTimeInterval: 0.12)
        }
    }

    private nonisolated func snapshot() -> BrowserPage {
        guard let snap = eval("window.__rain.snap()") else { return failed("The page couldn't be read.") }
        let fallback = onMain { done in done((self.url, self.title)) } ?? ("", "")
        let address = (snap["url"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? fallback.0
        let name = (snap["title"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? fallback.1
        _ = onMain { done in self.url = address; self.title = name; done(true) }
        let held = onMain { done in done(self.held) } ?? false
        return BrowserPage(url: address, title: name, snapshot: snap["text"] as? String ?? "", error: nil, held: held)
    }

    /// Run script in the page (adding RAIN's helper first) and read its JSON.
    private nonisolated func eval(_ js: String) -> [String: Any]? {
        let raw: String?? = onMain { done in
            guard let web = self.web else { return done(nil) }
            web.evaluateJavaScript("\(self.script)\n;\(js)") { value, _ in done(value as? String) }
        }
        guard let text = raw ?? nil, let data = text.data(using: .utf8) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private nonisolated func quote(_ text: String) -> String {
        let data = (try? JSONSerialization.data(withJSONObject: [text])) ?? Data("[\"\"]".utf8)
        let array = String(decoding: data, as: UTF8.self)
        return String(array.dropFirst().dropLast())
    }

    private nonisolated func failed(_ reason: String) -> BrowserPage {
        let state = onMain { done in done((self.url, self.title, self.held)) } ?? ("", "", false)
        return BrowserPage(url: state.0, title: state.1, snapshot: "", error: reason, held: state.2)
    }

    private nonisolated static func failed(_ reason: String, _ url: String, _ title: String) -> BrowserPage {
        BrowserPage(url: url, title: title, snapshot: "", error: reason, held: false)
    }

    /// Run `body` on the main thread and wait up to 20 seconds for its answer.
    private nonisolated func onMain<T>(_ body: @escaping @MainActor (@escaping (T) -> Void) -> Void) -> T? {
        let box = Box<T>()
        let done = DispatchSemaphore(value: 0)
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                body { value in
                    if box.set(value) { done.signal() }
                }
            }
        }
        return done.wait(timeout: .now() + 20) == .timedOut ? nil : box.get()
    }

    private final class Box<T>: @unchecked Sendable {
        private let lock = NSLock()
        private var value: T?
        private var filled = false
        func set(_ new: T) -> Bool {
            lock.lock(); defer { lock.unlock() }
            if filled { return false }
            value = new
            filled = true
            return true
        }
        func get() -> T? { lock.lock(); defer { lock.unlock() }; return value }
    }

    private final class Waiter: @unchecked Sendable {
        private let semaphore = DispatchSemaphore(value: 0)
        func signal() { semaphore.signal() }
        func wait(seconds: Double) -> Bool { semaphore.wait(timeout: .now() + seconds) == .success }
    }
}

/// The WKWebView in SwiftUI.
struct BrowserPageView: UIViewRepresentable {
    func makeUIView(context: Context) -> WKWebView { Browser.shared.webView() }
    func updateUIView(_ view: WKWebView, context: Context) {}
    static func dismantleUIView(_ view: WKWebView, coordinator: ()) {
        view.removeFromSuperview()
        view.frame = UIScreen.main.bounds
    }
}

/// The browser on screen: the person watches, and can take control to sign
/// in or type a password, card or code, which the assistant never types.
struct BrowserSheet: View {
    var name: String
    @State private var browser = Browser.shared
    @State private var about = false
    @State private var typing = false
    @State private var typed = ""
    @FocusState private var addressFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button { browser.sheetClosed() } label: {
                    Image(systemName: "xmark").font(.system(size: 15, weight: .bold))
                        .frame(width: 40, height: 40)
                        .background(Theme.s1, in: Circle())
                }
                .buttonStyle(Pressable())
                .foregroundStyle(Theme.ink)
                .accessibilityLabel("Hide the browser")
                if browser.held {
                    Button { browser.goBack() } label: {
                        Image(systemName: "chevron.left").font(.system(size: 15, weight: .bold))
                            .frame(width: 40, height: 40)
                            .background(Theme.s1, in: Circle())
                    }
                    .buttonStyle(Pressable())
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel("Back")
                }
                if typing && browser.held {
                    TextField("Search or type an address", text: $typed)
                        .font(.rain(16))
                        .keyboardType(.webSearch)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .submitLabel(.go)
                        .focused($addressFocused)
                        .onSubmit { browser.visit(typed); typing = false }
                        .padding(.horizontal, 16).frame(height: 44)
                        .background(Theme.s1, in: Capsule())
                        .onAppear { addressFocused = true }
                } else {
                HStack(spacing: 8) {
                    if browser.url.hasPrefix("https://") {
                        Image(systemName: "lock.fill").font(.system(size: 11)).foregroundStyle(Theme.muted)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(host(browser.url).isEmpty ? "Browser" : host(browser.url))
                            .font(.rain(14).weight(.bold)).foregroundStyle(Theme.ink).lineLimit(1)
                        if !browser.title.isEmpty {
                            Text(browser.title).font(.rain(12)).foregroundStyle(Theme.muted).lineLimit(1)
                        }
                    }
                }
                .padding(.horizontal, 14).padding(.vertical, 7)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Theme.s1, in: Capsule())
                .contentShape(Capsule())
                .onTapGesture { if browser.held { typed = ""; typing = true } }
                }
                Menu {
                    Button("About this browser") { about = true }
                    Button("Close page") { browser.close() }
                    Button("Clear sign-ins") { browser.clear() }
                } label: {
                    Image(systemName: "ellipsis").font(.system(size: 15, weight: .bold))
                        .frame(width: 40, height: 40)
                        .background(Theme.s1, in: Circle())
                        .foregroundStyle(Theme.ink)
                }
                .accessibilityLabel("More")
                Button(browser.held ? "Hand back" : "Take control") { if browser.held { browser.handBack() } else { browser.held = true } }
                    .font(.rain(15).weight(.semibold))
                    .padding(.horizontal, 16).frame(height: 40)
                    .foregroundStyle(browser.held ? Theme.bg : Theme.ink)
                    .background(browser.held ? Theme.ink : Color.clear, in: Capsule())
                    .overlay(Capsule().stroke(Theme.line2, lineWidth: browser.held ? 0 : 1))
                    .buttonStyle(Pressable())
            }
            .padding(.horizontal, 12).padding(.vertical, 10)
            if Browser.refusesSignIn(browser.url) {
                Button { about = true } label: {
                    HStack {
                        Text("Gmail and Google Calendar connect in Connections").font(.rain(13)).foregroundStyle(Theme.ink2).lineLimit(1)
                        Spacer(minLength: 8)
                        Text("Why").font(.rain(13).weight(.bold)).foregroundStyle(Theme.ink)
                    }
                    .padding(.horizontal, 14).padding(.vertical, 8)
                    .background(Theme.s1, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
                }
                .buttonStyle(Pressable())
                .padding(.horizontal, 12).padding(.bottom, 8)
            }
            ZStack {
                BrowserPageView()
                if !browser.held {
                    // Watching only: the page takes no touches until the person takes control.
                    Color.clear.contentShape(Rectangle()).onTapGesture {}
                        .accessibilityLabel("Page, watching only")
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 26, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 26, style: .continuous).stroke(browser.held ? Theme.ink : Theme.line, lineWidth: browser.held ? 2 : 1))
            // Glows in the space's colour while the assistant acts on the page.
            .agentGlow(browser.working, color: Theme.glow(browser.space), corner: 26)
            .padding(.horizontal, 10).padding(.bottom, 10)
        }
        .background(Theme.bg.ignoresSafeArea())
        .alert("\(name)'s browser", isPresented: $about) {
            Button("Got it", role: .cancel) {}
        } message: {
            Text("It's kept apart from Safari. \(name) never types passwords, cards or codes: take control to type them yourself.\n\nGoogle doesn't allow signing in inside apps. Connect Gmail and Google Calendar in Connections instead.")
        }
    }

    private func host(_ address: String) -> String {
        guard let host = URL(string: address)?.host else { return "" }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
}

/// Above the message bar while the browser has a page: tap to watch.
struct BrowserPill: View {
    var name: String
    @State private var browser = Browser.shared

    var body: some View {
        if browser.active && !browser.showing {
            Button { browser.showing = true } label: {
                HStack(spacing: 10) {
                    Image(systemName: "globe").font(.system(size: 15)).foregroundStyle(Theme.ink2)
                    Text(browser.held ? "You have the browser" : "\(name) has a page open")
                        .font(.rain(14)).foregroundStyle(Theme.ink).lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    Text("Watch").font(.rain(14).weight(.bold)).foregroundStyle(Theme.ink)
                }
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(Theme.s1, in: Capsule())
                .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
                .agentGlow(browser.working, color: Theme.glow(browser.space), corner: 26)
            }
            .buttonStyle(Pressable())
        }
    }
}
