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
    /// The browser sheet is on screen.
    var showing = false
    /// The person has taken over; the assistant waits.
    var held = false
    /// The assistant is acting in the browser right now.
    var working = false
    var url = ""
    var title = ""

    @ObservationIgnored private var web: WKWebView?
    @ObservationIgnored private var loading = false
    @ObservationIgnored private var loaded: (() -> Void)?
    @ObservationIgnored private let script = browserScript()

    /// RAIN's own store: sign-ins here stay apart from Safari and other apps.
    private static let storeID = UUID(uuidString: "6E1C8F2A-3B5D-4E7A-9C10-5A2B7D3E4F61")!

    func webView() -> WKWebView {
        if let web { return web }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = WKWebsiteDataStore(forIdentifier: Self.storeID)
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.mediaTypesRequiringUserActionForPlayback = .all
        config.allowsInlineMediaPlayback = true
        let view = WKWebView(frame: UIScreen.main.bounds, configuration: config)
        view.navigationDelegate = self
        view.uiDelegate = self
        view.allowsBackForwardNavigationGestures = false
        web = view
        return view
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
    }

    /// Close the page; sign-ins stay until the person clears them.
    func close() {
        web?.stopLoading()
        web = nil
        active = false
        showing = false
        held = false
    }

    // MARK: Commands from the worker thread

    /// Do one command and return the page after it. Never on the main thread.
    nonisolated func run(_ command: BrowserCommand) -> BrowserPage {
        if Thread.isMainThread { return Self.failed("The browser can't be used from here.", "", "") }
        guard let state = onMain({ done in done((self.held, self.url, self.title)) }) else {
            return Self.failed("The browser didn't answer.", "", "")
        }
        if state.0 { return BrowserPage(url: state.1, title: state.2, snapshot: "", error: nil, held: true) }
        _ = onMain { done in self.working = true; done(true) }
        defer { _ = onMain { done in self.working = false; done(true) } }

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
        Thread.sleep(forTimeInterval: 0.5)
        let busy = onMain { done in done(self.loading) } ?? false
        if busy { _ = settle(wait) } else { Thread.sleep(forTimeInterval: 0.3) }
        return nil
    }

    private nonisolated func settle(_ wait: Waiter) -> Bool {
        let done = wait.wait(seconds: 20)
        Thread.sleep(forTimeInterval: 0.7)
        return done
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

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 10) {
                Button { browser.showing = false } label: {
                    Image(systemName: "xmark").font(.system(size: 15, weight: .bold))
                        .frame(width: 40, height: 40)
                        .background(Theme.s1, in: Circle())
                }
                .buttonStyle(Pressable())
                .foregroundStyle(Theme.ink)
                .accessibilityLabel("Hide the browser")
                VStack(alignment: .leading, spacing: 2) {
                    Text(browser.title.isEmpty ? "Browser" : browser.title)
                        .font(.rain(16).weight(.bold)).foregroundStyle(Theme.ink).lineLimit(1)
                    Text(host(browser.url)).font(.rain(13)).foregroundStyle(Theme.muted).lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Button(browser.held ? "Hand back" : "Take control") { browser.held.toggle() }
                    .font(.rain(15).weight(.semibold))
                    .padding(.horizontal, 16).frame(height: 40)
                    .foregroundStyle(browser.held ? Theme.bg : Theme.ink)
                    .background(browser.held ? Theme.ink : Color.clear, in: Capsule())
                    .overlay(Capsule().stroke(Theme.line2, lineWidth: browser.held ? 0 : 1))
                    .buttonStyle(Pressable())
            }
            .padding(.horizontal, 12).padding(.vertical, 8)
            Text(
                browser.held
                    ? "You have the browser. \(name) waits until you hand it back. Type passwords, cards and codes here yourself."
                    : browser.working
                        ? "\(name) is using this page."
                        : "\(name)'s browser, kept apart from Safari. Take control to sign in or type something private."
            )
            .font(.rain(13)).foregroundStyle(Theme.ink2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16).padding(.bottom, 8)
            ZStack {
                BrowserPageView()
                if !browser.held {
                    // Watching only: the page takes no touches until the person takes control.
                    Color.clear.contentShape(Rectangle()).onTapGesture {}
                        .accessibilityLabel("Page, watching only")
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).stroke(Theme.line, lineWidth: 1))
            .padding(.horizontal, 8)
            HStack(spacing: 10) {
                sheetButton("Close page") { browser.close() }
                sheetButton("Clear sign-ins") { browser.clear() }
            }
            .padding(12)
        }
        .background(Theme.bg.ignoresSafeArea())
    }

    private func sheetButton(_ label: String, _ action: @escaping () -> Void) -> some View {
        Button(label, action: action)
            .font(.rain(15).weight(.semibold))
            .frame(maxWidth: .infinity).frame(height: 44)
            .foregroundStyle(Theme.ink)
            .overlay(Capsule().stroke(Theme.line2, lineWidth: 1))
            .buttonStyle(Pressable())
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
            }
            .buttonStyle(Pressable())
        }
    }
}
