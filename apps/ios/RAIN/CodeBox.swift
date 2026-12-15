import Foundation
import WebKit

/// Where a skill's Python and JavaScript run: a hidden WKWebView on a private
/// address of its own (rainbox://box/). It serves the page, the skill's files
/// (read-only) and Python (downloaded once from Pyodide's site and kept), and
/// refuses everything else, so code inside can't reach the internet or files.
final class CodeBox: NSObject, WKScriptMessageHandler, WKURLSchemeHandler, @unchecked Sendable {
    static let shared = CodeBox()

    private let lock = NSLock()
    private let runLock = NSLock()
    private var web: WKWebView?
    private var folder: URL?
    private var token = ""
    private var answer: String?
    private var answered = DispatchSemaphore(value: 0)
    private var pageReady = false

    fileprivate static let root = "rainbox://box/"

    /// Run one piece of code; blocks the calling (worker) thread.
    func run(_ job: CodeRun) -> CodeResult {
        if Thread.isMainThread {
            return CodeResult(output: "", error: "Code can't run from here.", made: [])
        }
        runLock.lock()
        defer { runLock.unlock() }
        let firstPython = job.language == "python"
            && !FileManager.default.fileExists(atPath: Self.pythonDir.appendingPathComponent("pyodide.asm.wasm").path)
        let seconds: Double = firstPython ? 240 : 120
        let token = UUID().uuidString
        lock.lock()
        self.token = token
        answer = nil
        answered = DispatchSemaphore(value: 0)
        folder = job.folder.isEmpty ? nil : URL(fileURLWithPath: job.folder)
        let waitOn = answered
        lock.unlock()

        let spec: [String: Any] = ["language": job.language, "code": job.code, "input": job.input, "files": job.files]
        guard let data = try? JSONSerialization.data(withJSONObject: spec),
              let specText = String(data: data, encoding: .utf8),
              let tokenData = try? JSONSerialization.data(withJSONObject: [token]),
              let tokenText = String(data: tokenData, encoding: .utf8)
        else { return CodeResult(output: "", error: "The code couldn't be sent to the code box.", made: []) }
        let call = "window.rainRun(\(tokenText)[0], \(specText))"

        // Open the page if needed, wait for it, then start the run.
        let opened = DispatchSemaphore(value: 0)
        DispatchQueue.main.async { MainActor.assumeIsolated { self.open { opened.signal() } } }
        if opened.wait(timeout: .now() + 30) == .timedOut {
            DispatchQueue.main.async { MainActor.assumeIsolated { self.close() } }
            return CodeResult(output: "", error: "The code box didn't start.", made: [])
        }
        DispatchQueue.main.async { MainActor.assumeIsolated { self.web?.evaluateJavaScript(call, completionHandler: nil) } }
        let timedOut = waitOn.wait(timeout: .now() + seconds) == .timedOut
        lock.lock()
        let text = answer
        folder = nil
        self.token = ""
        lock.unlock()
        if timedOut || text == nil {
            DispatchQueue.main.async { MainActor.assumeIsolated { self.close() } }
            return CodeResult(output: "", error: "It ran for more than \(Int(seconds / 60)) minutes and was stopped.", made: [])
        }
        return read(text ?? "", token: token, out: URL(fileURLWithPath: job.outDir))
    }

    private func read(_ text: String, token: String, out: URL) -> CodeResult {
        guard let data = text.data(using: .utf8),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["token"] as? String == token
        else { return CodeResult(output: "", error: "The code box answered for another run.", made: []) }
        try? FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
        var made: [String] = []
        for file in json["made"] as? [[String: Any]] ?? [] {
            let parts = (file["name"] as? String ?? "").split(separator: "/").filter { $0 != ".." && $0 != "." }
            let name = String(parts.joined(separator: "_").prefix(120))
            guard !name.isEmpty, let bytes = Data(base64Encoded: file["data"] as? String ?? "") else { continue }
            let target = out.appendingPathComponent(name)
            guard target.standardizedFileURL.path.hasPrefix(out.standardizedFileURL.path + "/") else { continue }
            if (try? bytes.write(to: target)) != nil { made.append(target.path) }
        }
        return CodeResult(output: json["output"] as? String ?? "", error: json["error"] as? String, made: made)
    }

    @MainActor private func open(_ ready: @escaping () -> Void) {
        if let web, pageReady { _ = web; ready(); return }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.setURLSchemeHandler(self, forURLScheme: "rainbox")
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        config.userContentController.add(WeakHandler(self), name: "rainbox")
        // Nothing but our own page loads: block any other address outright.
        let view = WKWebView(frame: CGRect(x: 0, y: 0, width: 10, height: 10), configuration: config)
        web = view
        pageReady = false
        onReady = ready
        view.navigationDelegate = navigation
        view.load(URLRequest(url: URL(string: Self.root)!))
    }

    @MainActor private var onReady: (() -> Void)?
    @MainActor private lazy var navigation = Navigation(box: self)

    @MainActor fileprivate func finishedLoading() {
        pageReady = true
        onReady?()
        onReady = nil
    }

    @MainActor private func close() {
        web?.stopLoading()
        web?.configuration.userContentController.removeScriptMessageHandler(forName: "rainbox")
        web = nil
        pageReady = false
        lock.lock()
        let waiting = answered
        lock.unlock()
        waiting.signal()
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        let body: Any = MainActor.assumeIsolated { message.body }
        guard let text = body as? String else { return }
        lock.lock()
        answer = text
        let done = answered
        lock.unlock()
        done.signal()
    }

    // MARK: Serving the box's own address

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        MainActor.assumeIsolated { serve(task) }
    }

    @MainActor private func serve(_ task: WKURLSchemeTask) {
        let request = task.request
        guard let url = request.url, url.host == "box", request.httpMethod ?? "GET" == "GET" else {
            refuse(task); return
        }
        let path = url.path
        if path == "/" || path.isEmpty {
            respond(task, url: url, mime: "text/html", data: Data(codeBoxPage().utf8),
                    headers: ["Content-Security-Policy": codeBoxRules()])
        } else if path.hasPrefix("/skill/") {
            lock.lock()
            let root = folder
            lock.unlock()
            let rel = String(path.dropFirst("/skill/".count))
            guard let root, !rel.split(separator: "/").contains(where: { $0 == ".." || $0.hasPrefix(".") }) else {
                refuse(task); return
            }
            let file = root.appendingPathComponent(rel).standardizedFileURL
            guard file.path.hasPrefix(root.standardizedFileURL.path + "/"), let data = try? Data(contentsOf: file) else {
                refuse(task); return
            }
            respond(task, url: url, mime: "application/octet-stream", data: data)
        } else if path.hasPrefix("/pyodide/"), url.query == nil {
            let name = String(path.dropFirst("/pyodide/".count))
            DispatchQueue.global(qos: .userInitiated).async {
                guard let data = Self.python(name) else {
                    DispatchQueue.main.async { MainActor.assumeIsolated { self.refuse(task) } }
                    return
                }
                let mime = name.hasSuffix(".wasm") ? "application/wasm"
                    : (name.hasSuffix(".js") || name.hasSuffix(".mjs")) ? "text/javascript"
                    : name.hasSuffix(".json") ? "application/json" : "application/octet-stream"
                DispatchQueue.main.async { MainActor.assumeIsolated { self.respond(task, url: url, mime: mime, data: data) } }
            }
        } else {
            refuse(task)
        }
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}

    @MainActor private func respond(_ task: WKURLSchemeTask, url: URL, mime: String, data: Data, headers: [String: String] = [:]) {
        var all = headers
        all["Content-Type"] = mime
        all["Content-Length"] = String(data.count)
        all["Cache-Control"] = "no-store"
        guard let response = HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: all) else { return }
        task.didReceive(response)
        task.didReceive(data)
        task.didFinish()
    }

    @MainActor private func refuse(_ task: WKURLSchemeTask) {
        task.didFailWithError(URLError(.noPermissionsToReadFile))
    }

    private static var pythonDir: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return base.appendingPathComponent("pyodide-0.27.7", isDirectory: true)
    }

    /// Python's own files, from the phone if kept, else downloaded once.
    private static func python(_ name: String) -> Data? {
        let dir = pythonDir
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let lock = try? String(contentsOf: dir.appendingPathComponent("pyodide-lock.json"), encoding: .utf8)
        guard codeBoxPythonFileAllowed(name: name, lock: lock) else { return nil }
        let file = dir.appendingPathComponent(name)
        if let data = try? Data(contentsOf: file) { return data }
        guard let source = URL(string: codeBoxPythonFrom() + name) else { return nil }
        let done = DispatchSemaphore(value: 0)
        var result: Data?
        let task = URLSession.shared.dataTask(with: source) { data, response, _ in
            if let data, (response as? HTTPURLResponse)?.statusCode == 200 { result = data }
            done.signal()
        }
        task.resume()
        _ = done.wait(timeout: .now() + 120)
        if let result { try? result.write(to: file, options: .atomic) }
        return result
    }

    /// Lets the page load once, then blocks every other address.
    private final class Navigation: NSObject, WKNavigationDelegate {
        weak var box: CodeBox?
        init(box: CodeBox) { self.box = box }

        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
            action.request.url?.absoluteString == CodeBox.root ? .allow : .cancel
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            MainActor.assumeIsolated { box?.finishedLoading() }
        }
    }

    /// The content controller holds its handler strongly; this breaks the loop.
    private final class WeakHandler: NSObject, WKScriptMessageHandler {
        weak var target: WKScriptMessageHandler?
        init(_ target: WKScriptMessageHandler) { self.target = target }
        func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
            target?.userContentController(c, didReceive: m)
        }
    }
}
