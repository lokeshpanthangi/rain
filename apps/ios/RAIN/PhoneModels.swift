import Foundation
import Network
import UIKit

/// Open models downloaded to the iPhone. The list, the hashes and the engine
/// live in the core; this side downloads the file in a background session,
/// which iOS keeps going after RAIN is closed and picks up after the
/// network drops.
@MainActor @Observable
final class PhoneModels {
    static let shared = PhoneModels()
    static let sessionId = "in.saneai.rain.models"

    enum State: Equatable {
        case downloading(percent: Int, waitingForWifi: Bool)
        case checking
        case failed(String)
    }

    var states: [String: State] = [:]
    /// Bumped when a model is installed or removed, so lists read again.
    var changed = 0
    private(set) var onMobileData = false

    @ObservationIgnored private let monitor = NWPathMonitor()
    @ObservationIgnored let downloader = Downloader()
    @ObservationIgnored private(set) lazy var session: URLSession = {
        let config = URLSessionConfiguration.background(withIdentifier: Self.sessionId)
        config.sessionSendsLaunchEvents = true
        config.isDiscretionary = false
        return URLSession(configuration: config, delegate: downloader, delegateQueue: nil)
    }()

    /// Where models live: Application Support, left out of iCloud backups.
    nonisolated static let dir: URL = {
        var dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("models", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? dir.setResourceValues(values)
        return dir
    }()

    private init() {
        monitor.pathUpdateHandler = { path in
            let expensive = path.isExpensive
            Task { @MainActor in PhoneModels.shared.onMobileData = expensive }
        }
        monitor.start(queue: .global(qos: .utility))
    }

    /// Picks up downloads that were running when RAIN was last closed.
    func resume() {
        session.getAllTasks { tasks in
            let running = tasks.compactMap { task -> (String, Int)? in
                guard let id = task.taskDescription else { return nil }
                let total = task.countOfBytesExpectedToReceive
                let percent = total > 0 ? Int(task.countOfBytesReceived * 100 / total) : 0
                return (id, percent)
            }
            Task { @MainActor in
                for (id, percent) in running where PhoneModels.shared.states[id] == nil {
                    PhoneModels.shared.states[id] = .downloading(percent: percent, waitingForWifi: false)
                }
            }
        }
    }

    func list() -> [PhoneModel] {
        Store.core.phoneModels(ramBytes: ProcessInfo.processInfo.physicalMemory)
    }

    /// Starts a download. With `cellular` false it waits for Wi-Fi. When it
    /// finishes and checks out, RAIN switches to the model.
    func download(_ model: PhoneModel, cellular: Bool) -> String? {
        guard model.runsHere, let url = URL(string: model.url) else { return "\(model.name) can't run on this iPhone yet." }
        let free = (try? Self.dir.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]))?
            .volumeAvailableCapacityForImportantUsage ?? Int64.max
        if free / 1_000_000 < Int64(model.sizeMb) + 300 {
            return "There isn't room for \(model.name). It needs about \(Self.size(model.sizeMb)) free."
        }
        cancel(model.id)
        var request = URLRequest(url: url)
        request.allowsCellularAccess = cellular
        request.allowsExpensiveNetworkAccess = cellular
        let task = session.downloadTask(with: request)
        task.taskDescription = model.id
        task.countOfBytesClientExpectsToReceive = Int64(model.sizeMb) * 1_000_000
        task.resume()
        states[model.id] = .downloading(percent: 0, waitingForWifi: !cellular && onMobileData)
        return nil
    }

    func cancel(_ id: String) {
        session.getAllTasks { tasks in
            for task in tasks where task.taskDescription == id { task.cancel() }
        }
        states[id] = nil
    }

    func delete(_ id: String) -> String? {
        cancel(id)
        var problem: String?
        do { try Store.core.deletePhoneModel(id: id) } catch { problem = friendly(error) }
        if Models.kind() == .phone && Models.name() == id {
            try? Models.save(.phone, name: "", address: "")
        }
        changed += 1
        return problem
    }

    func progress(_ id: String, percent: Int) {
        if states[id] != .checking { states[id] = .downloading(percent: percent, waitingForWifi: false) }
    }

    func finished(_ id: String, file: URL) {
        states[id] = .checking
        Task.detached(priority: .utility) {
            let result = Result { try Store.core.installPhoneModel(id: id, downloadedPath: file.path) }
            await MainActor.run {
                switch result {
                case .success:
                    PhoneModels.shared.states[id] = nil
                    try? Models.save(.phone, name: id, address: "")
                    PhoneModels.shared.changed += 1
                case .failure(let e):
                    PhoneModels.shared.states[id] = .failed(friendly(e))
                }
            }
        }
    }

    func failed(_ id: String, reason: String) { states[id] = .failed(reason) }

    nonisolated static func size(_ mb: UInt64) -> String {
        mb >= 1000 ? String(format: "%.1f GB", Double(mb) / 1000) : "\(mb) MB"
    }
}

/// The background session's delegate. iOS calls it on its own queue, even
/// when it relaunched RAIN just to say a download finished.
final class Downloader: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    /// Given by iOS when it woke RAIN for the session; called once events are handled.
    var wakeDone: (() -> Void)?

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData _: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        guard let id = downloadTask.taskDescription, totalBytesExpectedToWrite > 0 else { return }
        let percent = Int(totalBytesWritten * 100 / totalBytesExpectedToWrite)
        Task { @MainActor in PhoneModels.shared.progress(id, percent: percent) }
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let id = downloadTask.taskDescription else { return }
        if let http = downloadTask.response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            Task { @MainActor in PhoneModels.shared.failed(id, reason: "The download didn't come through. Try again.") }
            return
        }
        // The file is gone once this returns: move it next to the models first.
        let part = PhoneModels.dir.appendingPathComponent("\(id).gguf.part")
        try? FileManager.default.removeItem(at: part)
        do {
            try FileManager.default.moveItem(at: location, to: part)
            Task { @MainActor in PhoneModels.shared.finished(id, file: part) }
        } catch {
            Task { @MainActor in PhoneModels.shared.failed(id, reason: "Couldn't keep the download. Try again.") }
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard let id = task.taskDescription, let error else { return }
        if (error as NSError).code == NSURLErrorCancelled { return }
        Task { @MainActor in PhoneModels.shared.failed(id, reason: "The download stopped. Try again.") }
    }

    func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        DispatchQueue.main.async { [self] in
            wakeDone?()
            wakeDone = nil
        }
    }
}

/// Lets iOS hand RAIN the finished downloads when it was closed.
final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, handleEventsForBackgroundURLSession identifier: String,
                     completionHandler: @escaping () -> Void) {
        guard identifier == PhoneModels.sessionId else { return completionHandler() }
        MainActor.assumeIsolated {
            PhoneModels.shared.downloader.wakeDone = completionHandler
            _ = PhoneModels.shared.session
        }
    }
}
