import SwiftUI

@main
struct RAINApp: App {
    @Environment(\.scenePhase) private var phase

    @AppStorage(Prefs.look) private var look = Look.phone.rawValue

    init() {
        Routines.register()
    }

    var body: some Scene {
        WindowGroup {
            ContentView()
                .tint(Theme.ink)
                .font(.rain(17))
                .foregroundStyle(Theme.ink)
                .preferredColorScheme((Look(rawValue: look) ?? .phone).scheme)
        }
        .onChange(of: phase) { _, now in
            switch now {
            case .background: Routines.schedule()
            case .active: Task.detached { await Routines.runDue() }
            default: break
            }
        }
    }
}
