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
                    content.title = reminder.text
                    content.subtitle = name
                    content.sound = .default
                    content.interruptionLevel = .timeSensitive
                    let when = Date(timeIntervalSince1970: TimeInterval(reminder.dueAt))
                    let parts = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: when)
                    let trigger = UNCalendarNotificationTrigger(dateMatching: parts, repeats: false)
                    // Same identifier replaces the earlier one, so this is safe to repeat.
                    center.add(UNNotificationRequest(identifier: prefix + reminder.id, content: content, trigger: trigger))
                }
                DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: nil) }
            }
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
