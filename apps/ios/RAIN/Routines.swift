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
            content.userInfo = ["open": "chat:" + ((try? result.get().conversationId) ?? "")]
            let request = UNNotificationRequest(identifier: routine.id, content: content, trigger: nil)
            try? await UNUserNotificationCenter.current().add(request)
        }
        if Task.isCancelled { return }
        await morningBrief()
        if Task.isCancelled { return }
        await checkIn()
    }

    /// Once a day, at the time set in Settings: read the day and send the to-do list.
    static func morningBrief() async {
        guard case .success(true) = await work({ try Store.core.briefDue() }) else { return }
        _ = await work { try Store.core.refreshBrief(choice: Models.choice(), localModel: OnDeviceModel.shared, tools: AppTools.quiet) }
        let phone = PhoneCalendar.today()
        guard case .success(let brief) = await work({ try Store.core.dayBrief(phone: phone) }) else { return }
        let open = brief.items.filter { !$0.done }.prefix(5).map { "• " + $0.title }
        let content = UNMutableNotificationContent()
        content.title = brief.greeting
        content.subtitle = (try? Store.core.assistantName()) ?? "RAIN"
        content.body = ([brief.summary] + open).joined(separator: "\n")
        content.userInfo = ["open": "brief"]
        try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "brief", content: content, trigger: nil))
    }

    /// Let the model decide whether to write first, from the person's own day.
    static func checkIn() async {
        let phone = PhoneCalendar.today()
        guard case .success(let found) = await work({
            try Store.core.nudgeCheck(choice: Models.choice(), localModel: OnDeviceModel.shared, tools: AppTools.quiet, phone: phone)
        }), let nudge = found else { return }
        let name = (try? Store.core.assistantName()) ?? "RAIN"
        let content = UNMutableNotificationContent()
        content.title = name
        content.body = nudge.text
        content.sound = .default
        content.userInfo = ["open": "chat:" + nudge.conversationId]
        try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: nudge.id, content: content, trigger: nil))
    }
}

/// A tapped notification opens the page it's about.
final class NoteTaps: NSObject, UNUserNotificationCenterDelegate, @unchecked Sendable {
    static let shared = NoteTaps()

    func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        guard let open = response.notification.request.content.userInfo["open"] as? String, open != "chat:" else { return }
        await MainActor.run { Opens.shared.target = open }
    }

    func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification) async -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }
}
