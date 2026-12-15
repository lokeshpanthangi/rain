import AVFAudio
import EventKit
import Speech
import SwiftUI
import UserNotifications

/// Setup's permission step: every permission RAIN uses, each with a plain
/// reason and its own Allow button, so the assistant doesn't stop to ask
/// later (Nani, Dec 15). Later screens only ask when something was skipped.
@MainActor @Observable
final class SetupAsks {
    struct Ask: Identifiable {
        let id: String
        let title: String
        let why: String
        let symbol: String
        var allowed: Bool
    }

    var asks: [Ask] = []
    var done: Bool { asks.allSatisfy(\.allowed) }

    func refresh(name: String) async {
        let notes = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
        let voice = SFSpeechRecognizer.authorizationStatus() == .authorized
            && AVAudioApplication.shared.recordPermission == .granted
        asks = [
            Ask(id: "notes", title: "Notifications", why: "So reminders, routines and \(name)'s messages reach you.",
                symbol: "bell", allowed: notes == .authorized || notes == .provisional),
            Ask(id: "mic", title: "Microphone and speech", why: "So you can talk to \(name) instead of typing.",
                symbol: "mic", allowed: voice),
            Ask(id: "calendar", title: "Calendar", why: "So your day brief lists today's events. Read only.",
                symbol: "calendar", allowed: PhoneCalendar.allowed),
        ]
    }

    func allow(_ id: String, name: String) async {
        switch id {
        case "notes": _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])
        case "mic": _ = await Voice.shared.allow()
        case "calendar": _ = await PhoneCalendar.turnOn()
        default: break
        }
        await refresh(name: name)
    }

    /// Asks for each one still open, one after another.
    func allowAll(name: String) async {
        for ask in asks where !ask.allowed { await allow(ask.id, name: name) }
    }
}

struct PermissionsList: View {
    var setup: SetupAsks
    var name: String
    @Environment(\.scenePhase) private var phase

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Note("Allow these now and \(name) won't have to stop and ask later. You can change each one in Settings on your iPhone.")
            RowGroup {
                ForEach(Array(setup.asks.enumerated()), id: \.element.id) { i, ask in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    HStack(spacing: 14) {
                        Image(systemName: ask.symbol).font(.system(size: 18, weight: .semibold)).frame(width: 24)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(ask.title).font(.rain(17, .bold)).foregroundStyle(Theme.ink)
                            Text(ask.why).font(.rain(14)).foregroundStyle(Theme.muted)
                        }
                        Spacer(minLength: 8)
                        if ask.allowed {
                            Label("Allowed", systemImage: "checkmark").font(.rain(15, .bold)).foregroundStyle(Theme.ink)
                                .labelStyle(.titleAndIcon)
                        } else {
                            Button("Allow") { Task { await setup.allow(ask.id, name: name) } }
                                .buttonStyle(PillStyle(kind: .soft, height: 40)).fixedSize()
                        }
                    }
                    .foregroundStyle(Theme.ink)
                    .padding(.horizontal, 18).padding(.vertical, 12)
                }
            }
            Note("The camera and your photos are asked for the first time you add one, when iOS shows them.")
        }
        .task { await setup.refresh(name: name) }
        .onChange(of: phase) { _, now in
            if now == .active { Task { await setup.refresh(name: name) } }
        }
    }
}
