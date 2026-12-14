import SwiftUI

@main
struct RAINApp: App {
    @Environment(\.scenePhase) private var phase

    init() {
        Routines.register()
        let tab = UITabBarAppearance()
        tab.configureWithOpaqueBackground()
        tab.backgroundColor = UIColor(Theme.paper)
        UITabBar.appearance().standardAppearance = tab
        UITabBar.appearance().scrollEdgeAppearance = tab
        let nav = UINavigationBarAppearance()
        nav.configureWithOpaqueBackground()
        nav.backgroundColor = UIColor(Theme.mist)
        nav.shadowColor = .clear
        nav.titleTextAttributes = [.font: UIFont(name: Theme.fontName, size: 17) ?? .systemFont(ofSize: 17, weight: .semibold)]
        UINavigationBar.appearance().standardAppearance = nav
        UINavigationBar.appearance().scrollEdgeAppearance = nav
    }

    var body: some Scene {
        WindowGroup {
            ContentView()
                .tint(Theme.ink)
                .font(.rain(17))
                .foregroundStyle(Theme.ink)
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
