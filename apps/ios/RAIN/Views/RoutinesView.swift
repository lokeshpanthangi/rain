import SwiftUI

private let intervals: [(UInt32, String)] = [(15, "15 min"), (60, "Hourly"), (1440, "Daily")]

private func intervalText(_ minutes: UInt32) -> String {
    switch minutes {
    case 60: return "Every hour"
    case 1440: return "Every day"
    default: return "Every \(minutes) min"
    }
}

struct RoutinesView: View {
    @State private var routines: [Routine]?
    @State private var title = ""
    @State private var prompt = ""
    @State private var every: UInt32 = 60
    @State private var running: String?
    @State private var path: [String] = []
    @State private var error: String?

    var body: some View {
        NavigationStack(path: $path) {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Note("RAIN runs these on its own and lets you know when a reply is ready. iOS picks the exact times, so they can run a little late.")
                    Card {
                        Field(label: "Name", text: $title)
                        Field(label: "What RAIN should do", text: $prompt, lines: 2...6)
                        Picker("How often", selection: $every) {
                            ForEach(intervals, id: \.0) { Text($0.1).tag($0.0) }
                        }
                        .pickerStyle(.segmented)
                        Button("Add routine") {
                            let t = title, p = prompt, e = every
                            title = ""
                            prompt = ""
                            Routines.askToNotify()
                            act { _ = try Store.core.addRoutine(title: t, prompt: p, everyMinutes: e) }
                        }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty || prompt.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                    ErrorLine(text: error)
                    if let routines, routines.isEmpty { Note("No routines yet.") }
                    ForEach(routines ?? [], id: \.id) { routine in row(routine) }
                }
                .padding(16)
            }
            .background(Theme.mist)
            .navigationTitle("Routines")
            .navigationDestination(for: String.self) { id in ChatView(conversationId: id) }
            .task(id: path.count) { if path.isEmpty { await reload() } }
        }
    }

    @ViewBuilder
    private func row(_ routine: Routine) -> some View {
        Card {
            Toggle(isOn: Binding(
                get: { routine.enabled },
                set: { on in act { try Store.core.updateRoutine(id: routine.id, title: routine.title, prompt: routine.prompt, everyMinutes: routine.everyMinutes, enabled: on) } }
            )) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(routine.title).font(.rain(17, .semibold))
                    Text(intervalText(routine.everyMinutes) + (routine.enabled ? ". Next: " + dateTimeText(routine.nextRunAt) : ". Paused"))
                        .font(.rain(12)).foregroundStyle(Theme.inkSoft)
                }
            }
            .tint(Theme.ink)
            Text(routine.prompt).font(.rain(15))
            HStack(spacing: 8) {
                if running == routine.id {
                    Note("Running…")
                } else {
                    Button("Run now") { runNow(routine) }.buttonStyle(QuietButtonStyle())
                }
                if let chat = routine.conversationId {
                    Button("Open chat") { path.append(chat) }.buttonStyle(QuietButtonStyle())
                }
                Button("Delete") { act { try Store.core.deleteRoutine(id: routine.id) } }.buttonStyle(QuietButtonStyle(danger: true))
            }
        }
    }

    private func runNow(_ routine: Routine) {
        running = routine.id
        let id = routine.id
        Task {
            let result = await work {
                try Store.core.runRoutine(id: id, choice: Models.choice(), listener: QuietListener(), localModel: OnDeviceModel.shared, tools: AppTools.shared)
            }
            running = nil
            switch result {
            case .success(let reply): path.append(reply.conversationId)
            case .failure(let e): error = friendly(e); await reload()
            }
        }
    }

    private func reload() async {
        switch await work({ try Store.core.routines() }) {
        case .success(let list): routines = list
        case .failure(let e): error = friendly(e)
        }
    }

    private func act(_ block: @escaping @Sendable () throws -> Void) {
        Task {
            switch await work(block) {
            case .success: error = nil; await reload()
            case .failure(let e): error = friendly(e)
            }
        }
    }
}
