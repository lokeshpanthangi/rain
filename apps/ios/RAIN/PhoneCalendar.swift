import EventKit
import Foundation

/// Today's events from every calendar on this iPhone, for the day brief.
/// Read only, and only after the person turns it on in Connections.
enum PhoneCalendar {
    static let pref = "ui.phoneCalendar"
    private static let store = EKEventStore()

    static var allowed: Bool { EKEventStore.authorizationStatus(for: .event) == .fullAccess }
    static var on: Bool { UserDefaults.standard.bool(forKey: pref) && allowed }

    /// Asks iOS for calendar access. The answer is remembered as the setting.
    static func turnOn() async -> Bool {
        let ok = allowed ? true : ((try? await store.requestFullAccessToEvents()) ?? false)
        UserDefaults.standard.set(ok, forKey: pref)
        return ok
    }

    static func turnOff() { UserDefaults.standard.set(false, forKey: pref) }

    /// Events from the start of today to the start of tomorrow, declined ones left out.
    static func today() -> [PhoneItem] {
        guard on else { return [] }
        let cal = Calendar.current
        let start = cal.startOfDay(for: Date())
        guard let end = cal.date(byAdding: .day, value: 1, to: start) else { return [] }
        let match = store.predicateForEvents(withStart: start, end: end, calendars: nil)
        return store.events(matching: match).compactMap { event in
            let declined = event.attendees?.contains { $0.isCurrentUser && $0.participantStatus == .declined } ?? false
            if declined { return nil }
            let begin = Int64(event.startDate.timeIntervalSince1970)
            return PhoneItem(
                key: "cal:\(event.calendarItemIdentifier):\(begin)",
                title: event.title ?? "Event",
                startsAt: begin,
                endsAt: Int64(event.endDate.timeIntervalSince1970),
                allDay: event.isAllDay,
                kind: .event,
                source: event.calendar?.title ?? "Calendar",
                done: false
            )
        }
    }
}

/// Where a tapped notification should take the person.
@MainActor @Observable
final class Opens {
    static let shared = Opens()
    var target: String?
    /// Photos and files opened in RAIN from another app, for a new chat.
    var files: [URL] = []
}

/// Set when something the brief reads changes, so Today looks again.
enum Briefs {
    static let stale = Notification.Name("RainBriefStale")
    static func markStale() {
        DispatchQueue.main.async { NotificationCenter.default.post(name: stale, object: nil) }
    }
}

/// The core keeps days as "2026-12-15", in the person's own calendar.
enum Days {
    private static let format: DateFormatter = {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = .current
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()

    static func string(_ date: Date) -> String { format.string(from: date) }
    static func date(_ day: String) -> Date? { format.date(from: day) }
    static func offset(_ days: Int) -> String {
        string(Calendar.current.date(byAdding: .day, value: days, to: Date()) ?? Date())
    }

    static func label(_ day: String) -> String {
        guard let d = date(day) else { return day }
        let cal = Calendar.current
        if cal.isDateInToday(d) { return "Today" }
        if cal.isDateInTomorrow(d) { return "Tomorrow" }
        if cal.isDateInYesterday(d) { return "Yesterday" }
        return d.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated))
    }
}

func timeText(_ unix: Int64) -> String {
    Date(timeIntervalSince1970: TimeInterval(unix)).formatted(date: .omitted, time: .shortened)
}

/// Rupees with Indian grouping, from paise.
func rupees(_ paise: Int64) -> String {
    let f = NumberFormatter()
    f.numberStyle = .currency
    f.locale = Locale(identifier: "en_IN")
    f.maximumFractionDigits = paise % 100 == 0 ? 0 : 2
    return f.string(from: NSNumber(value: Double(paise) / 100)) ?? "₹\(paise / 100)"
}
