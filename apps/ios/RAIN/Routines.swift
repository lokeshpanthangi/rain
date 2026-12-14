import BackgroundTasks
import UserNotifications

/// Runs due routines in the background when iOS allows, and whenever the
/// app comes to the front. iOS decides the exact background times.
enum Routines {
    static let task = "in.saneai.rain.routines"

    static func register() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: task, using: nil) { bg in
            guard let refresh = bg as? BGAppRefreshTask else { return }
            schedule()
            let job = Task.detached { await runDue(); refresh.setTaskCompleted(success: true) }
            refresh.expirationHandler = {
                Store.core.cancel()
                job.cancel()
            }
        }
    }

    /// Background runs while Always on is on in Settings (it starts on).
    static var allowed: Bool { UserDefaults.standard.object(forKey: Prefs.alwaysOn) as? Bool ?? true }

    static func schedule() {
        guard allowed else { return }
        let request = BGAppRefreshTaskRequest(identifier: task)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }

    static func cancel() {
        BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: task)
    }

    static func askToNotify() {
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { _, _ in }
    }

    /// Runs every routine that is due, one at a time.
    static func runDue() async {
        PhoneClock.sync()
        let now = Int64(Date().timeIntervalSince1970)
        let due = (try? Store.core.dueRoutines(now: now)) ?? []
        for routine in due {
            if Task.isCancelled { return }
            let result = await work {
                try Store.core.runRoutine(id: routine.id, choice: Models.choice(), listener: QuietListener(), localModel: OnDeviceModel.shared, tools: AppTools.quiet)
            }
            let content = UNMutableNotificationContent()
            content.title = routine.title
            content.subtitle = (try? Store.core.assistantName()) ?? "RAIN"
            switch result {
            case .success(let reply): content.body = String(reply.text.prefix(200))
            case .failure(let error): content.body = friendly(error)
            }
            let request = UNNotificationRequest(identifier: routine.id, content: content, trigger: nil)
            try? await UNUserNotificationCenter.current().add(request)
        }
    }
}
