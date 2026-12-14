import SwiftUI

struct ContentView: View {
    var body: some View {
        TabView {
            ChatsView().tabItem { Label("Chats", systemImage: "bubble.left") }
            MemoryView().tabItem { Label("Memory", systemImage: "note.text") }
            RoutinesView().tabItem { Label("Routines", systemImage: "clock") }
            SettingsView().tabItem { Label("Settings", systemImage: "slider.horizontal.3") }
        }
    }
}
