import SwiftUI

struct ContentView: View {
    @State private var asking = Asking.shared

    var body: some View {
        TabView {
            ChatsView().tabItem { Label("Chats", systemImage: "bubble.left") }
            MemoryView().tabItem { Label("Memory", systemImage: "note.text") }
            RoutinesView().tabItem { Label("Routines", systemImage: "clock") }
            SettingsView().tabItem { Label("Settings", systemImage: "slider.horizontal.3") }
        }
        .alert(
            asking.request.map { "Let \($0.connection) do this?" } ?? "",
            isPresented: Binding(get: { asking.request != nil }, set: { shown in if !shown { asking.reply(false) } })
        ) {
            Button("Allow") { asking.reply(true) }
            Button("Don't allow", role: .cancel) { asking.reply(false) }
        } message: {
            if let r = asking.request { Text(r.action + "\n\n" + r.details) }
        }
    }
}
