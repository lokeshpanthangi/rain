import Foundation
import UserNotifications

/// Turns the core's reminders into the iPhone's own scheduled notifications.
/// The core holds the list; every change re-syncs the whole set, so a reminder
/// removed in chat or on the Routines page also stops ringing.
enum Reminders {
    static let prefix = "reminder-"
    /// Bumped after each sync, so the Routines page can reload its list.
    static let changed = Notification.Name("RainRemindersChanged")

    private static let queue = DispatchQueue(label: "in.saneai.rain.reminders")

    static func sync() {
        queue.async {
            let list = (try? Store.core.reminders()) ?? []
            let center = UNUserNotificationCenter.current()
            center.requestAuthorization(options: [.alert, .sound]) { _, _ in }
            let wanted = Set(list.map { prefix + $0.id })
            center.getPendingNotificationRequests { pending in
                let stale = pending.map(\.identifier).filter { $0.hasPrefix(prefix) && !wanted.contains($0) }
                center.removePendingNotificationRequests(withIdentifiers: stale)
                let name = (try? Store.core.assistantName()) ?? "RAIN"
                for reminder in list {
                    let content = UNMutableNotificationContent()
                    // The model's short line when it wrote one ahead of time; the reminder itself otherwise.
                    if let line = UserDefaults.standard.string(forKey: lineKey(reminder.id)) {
                        content.title = line
                        content.body = reminder.text
                    } else {
                        content.title = reminder.text
                    }
                    content.subtitle = name
                    content.sound = .default
                    let when = Date(timeIntervalSince1970: TimeInterval(reminder.dueAt))
                    let parts = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: when)
                    let trigger = UNCalendarNotificationTrigger(dateMatching: parts, repeats: false)
                    // Same identifier replaces the earlier one, so this is safe to repeat.
                    center.add(UNNotificationRequest(identifier: prefix + reminder.id, content: content, trigger: trigger))
                }
                DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: nil) }
                writeLines(list)
            }
        }
    }

    static func lineKey(_ id: String) -> String { "reminder.line.\(id)" }

    /// Ask the model for each new reminder's short line, well before it rings,
    /// then schedule again so the notification carries it. A reminder never waits on this.
    private static func writeLines(_ list: [Reminder]) {
        queue.async {
            var wrote = false
            for reminder in list where UserDefaults.standard.string(forKey: lineKey(reminder.id)) == nil {
                guard let line = Store.core.reminderLine(
                    text: reminder.text, dueAt: reminder.dueAt,
                    choice: Models.choice(), localModel: OnDeviceModel.shared
                ) else { continue }
                UserDefaults.standard.set(line, forKey: lineKey(reminder.id))
                wrote = true
            }
            if wrote { sync() }
        }
    }
}

/// Tells the core where the phone is, so "tomorrow at 9" means the person's 9.
enum PhoneClock {
    static func sync() {
        let zone = TimeZone.current
        Store.core.setClock(zone: zone.identifier, offsetMinutes: Int32(zone.secondsFromGMT() / 60))
    }
}
