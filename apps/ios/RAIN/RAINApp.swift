import SwiftUI
import UserNotifications

@main
struct RAINApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @Environment(\.scenePhase) private var phase

    @AppStorage(Prefs.look) private var look = Look.phone.rawValue

    init() {
        Routines.register()
        UNUserNotificationCenter.current().delegate = NoteTaps.shared
        PhoneClock.sync()
        Reminders.sync()
        PhoneModels.shared.resume()
    }

    var body: some Scene {
        WindowGroup {
            ContentView()
                .tint(Theme.ink)
                .font(.rain(17))
                .foregroundStyle(Theme.ink)
                .preferredColorScheme((Look(rawValue: look) ?? .phone).scheme)
                .modifier(SizedByChoice())
        }
        .onChange(of: phase) { _, now in
            switch now {
            case .background: Routines.schedule()
            case .active:
                PhoneClock.sync()
                Reminders.sync()
                Task.detached { await Routines.runDue() }
            default: break
            }
        }
    }
}
