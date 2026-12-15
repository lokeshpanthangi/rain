import SwiftUI

/// When a new or edited task is due.
private enum TaskDue: Hashable {
    case none, today, tomorrow
    case day(String)

    var day: String? {
        switch self {
        case .none: return nil
        case .today: return Days.offset(0)
        case .tomorrow: return Days.offset(1)
        case .day(let d): return d
        }
    }

    static func of(_ task: TodoTask) -> TaskDue {
        guard let d = task.dueDay else { return .none }
        if d == Days.offset(0) { return .today }
        if d == Days.offset(1) { return .tomorrow }
        return .day(d)
    }
}

/// A round tick: empty, or ink with a check.
struct Tick: View {
    var done: Bool
    var late = false
    var body: some View {
        ZStack {
            Circle().stroke(late && !done ? Theme.danger : Theme.line2, lineWidth: 2)
            if done {
                Circle().fill(Theme.ink)
                Image(systemName: "checkmark").font(.system(size: 12, weight: .heavy)).foregroundStyle(Theme.bg)
            }
        }
        .frame(width: 26, height: 26)
    }
}

/// One line of a to-do list: tick, title, a line under it.
struct TickRow: View {
    var title: String
    var detail: String
    var done: Bool
    var late = false
    var onToggle: () -> Void
    var onOpen: (() -> Void)?
    var sources: [String] = []

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Button(action: onToggle) { Tick(done: done, late: late).padding(.top, 1) }
                .buttonStyle(Pressable())
                .accessibilityLabel(done ? "Mark \(title) not done" : "Mark \(title) done")
            Button { onOpen?() } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.rain(17, .medium))
                        .strikethrough(done, color: Theme.muted)
                        .foregroundStyle(done ? Theme.muted : Theme.ink)
                        .multilineTextAlignment(.leading)
                    if !detail.isEmpty || !sources.isEmpty {
                        HStack(spacing: 6) {
                            SourceMarks(sources: sources)
                            if !detail.isEmpty {
                                Text(detail).font(.rain(14)).foregroundStyle(late && !done ? Theme.danger : Theme.muted)
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(onOpen == nil)
        }
        .padding(.vertical, 4)
    }
}

private struct DueChips: View {
    @Binding var due: TaskDue
    @State private var picking = false
    @State private var picked = Date()

    var body: some View {
        WrapRow(spacing: 8) {
            chip("No date", due == .none) { due = .none }
            chip("Today", due == .today) { due = .today }
            chip("Tomorrow", due == .tomorrow) { due = .tomorrow }
            let other: String? = { if case .day(let d) = due { return Days.label(d) } else { return nil } }()
            chip(other ?? "Pick a day", other != nil) { picking = true }
        }
        .sheet(isPresented: $picking) {
            VStack(spacing: 12) {
                DatePicker("Day", selection: $picked, in: Date()..., displayedComponents: .date)
                    .datePickerStyle(.graphical)
                    .tint(Theme.ink)
                Button("Choose") { due = .day(Days.string(picked)); picking = false }
                    .buttonStyle(PillStyle(kind: .ink, wide: true))
            }
            .padding(20)
            .presentationDetents([.medium, .large])
            .presentationBackground(Theme.sheet2)
        }
    }

    private func chip(_ text: String, _ on: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(text).font(.rain(15, .bold))
                .padding(.horizontal, 14).frame(height: 36)
                .foregroundStyle(on ? Theme.bg : Theme.ink)
                .background(on ? Theme.ink : Theme.s3, in: Capsule())
        }
        .buttonStyle(Pressable())
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// Every task: add one, tick it off, change or delete it. Tasks found in mail
/// or texts land here too, marked with where they came from.
struct TasksView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var tasks: [TodoTask]?
    @State private var title = ""
    @State private var due: TaskDue = .none
    @State private var showDone = false
    @State private var editing: TodoTask?
    @State private var error: String?

    var body: some View {
        PageScroll(top: top, bottom: bottom) {
            Card {
                Field(label: "Add a task", text: $title)
                    .submitLabel(.done)
                    .onSubmit(add)
                DueChips(due: $due)
                Button(action: add) { Label("Add task", systemImage: "plus") }
                    .buttonStyle(PillStyle(kind: .ink, height: 48))
                    .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            ErrorLine(text: error)
            if let tasks {
                let open = tasks.filter { !$0.done }
                if open.isEmpty {
                    Card {
                        Text("Nothing on your list").font(.rain(18, .bold))
                        Note("Add one here, or tell \(name) in chat, like \"add a task to pay rent on Friday\".")
                    }
                }
                ForEach(groups(open), id: \.0) { label, list in
                    Text(label).font(.rain(15, .bold)).foregroundStyle(label == "Overdue" ? Theme.danger : Theme.ink2)
                        .padding(.leading, 6).padding(.top, 6)
                    Card {
                        ForEach(list, id: \.id) { task in row(task, showDay: label == "Later") }
                    }
                }
                let finished = tasks.filter { $0.done }
                if !finished.isEmpty {
                    HStack(spacing: 8) {
                        Button(showDone ? "Hide done" : "Done (\(finished.count))") { showDone.toggle() }
                            .buttonStyle(PillStyle(kind: .soft, height: 44))
                        if showDone {
                            Button("Clear done") { act { _ = try Store.core.clearDoneTasks() } }
                                .buttonStyle(QuietButtonStyle())
                        }
                    }
                    if showDone {
                        Card { ForEach(finished, id: \.id) { task in row(task, showDay: false) } }
                    }
                }
            }
        }
        .task { await reload() }
        .onReceive(NotificationCenter.default.publisher(for: Briefs.stale)) { _ in Task { await reload() } }
        .sheet(item: Binding(get: { editing.map(EditBox.init) }, set: { editing = $0?.task })) { box in
            EditTaskSheet(task: box.task) { title, notes, due in
                let id = box.task.id
                editing = nil
                act { _ = try Store.core.updateTask(id: id, title: title, notes: notes, dueDay: due.day, dueAt: nil) }
            } onDelete: {
                let id = box.task.id
                editing = nil
                act { try Store.core.deleteTask(id: id) }
            }
            .presentationDetents([.large])
            .presentationBackground(Theme.sheet2)
        }
    }

    private func row(_ task: TodoTask, showDay: Bool) -> some View {
        let today = Days.offset(0)
        let late = !task.done && (task.dueDay.map { $0 < today } ?? false)
        var parts: [String] = []
        if let at = task.dueAt { parts.append(timeText(at)) }
        if showDay || late, let d = task.dueDay { parts.append(Days.label(d)) }
        switch task.source {
        case .mail: parts.append("From mail")
        case .text: parts.append("From a text")
        case .rain: parts.append("Added by \(name)")
        case .you: break
        }
        if !task.notes.isEmpty { parts.append(task.notes) }
        return TickRow(title: task.title, detail: parts.joined(separator: " · "), done: task.done, late: late,
                       onToggle: { toggle(task) }, onOpen: { editing = task })
    }

    private func groups(_ open: [TodoTask]) -> [(String, [TodoTask])] {
        let today = Days.offset(0), tomorrow = Days.offset(1)
        var out: [(String, [TodoTask])] = []
        func add(_ label: String, _ list: [TodoTask]) { if !list.isEmpty { out.append((label, list)) } }
        add("Overdue", open.filter { ($0.dueDay ?? "9") < today })
        add("Today", open.filter { $0.dueDay == today })
        add("Tomorrow", open.filter { $0.dueDay == tomorrow })
        add("Later", open.filter { ($0.dueDay ?? "") > tomorrow })
        add("Someday", open.filter { $0.dueDay == nil })
        return out
    }

    private func add() {
        let t = title.trimmingCharacters(in: .whitespaces)
        guard !t.isEmpty else { return }
        let d = due.day
        title = ""
        due = .none
        act { _ = try Store.core.addTask(title: t, notes: "", dueDay: d, dueAt: nil) }
    }

    private func toggle(_ task: TodoTask) {
        let id = task.id, done = !task.done
        if let i = tasks?.firstIndex(where: { $0.id == id }) { tasks?[i].done = done }
        act { _ = try Store.core.setTaskDone(id: id, done: done) }
    }

    private func reload() async {
        switch await work({ try Store.core.tasks(includeDone: true) }) {
        case .success(let list): tasks = list
        case .failure(let e): error = friendly(e)
        }
    }

    private func act(_ block: @escaping @Sendable () throws -> Void) {
        Task {
            switch await work(block) {
            case .success: error = nil; Briefs.markStale(); await reload()
            case .failure(let e): error = friendly(e)
            }
        }
    }
}

private struct EditBox: Identifiable {
    let task: TodoTask
    var id: String { task.id }
}

private struct EditTaskSheet: View {
    var task: TodoTask
    var onSave: (String, String, TaskDue) -> Void
    var onDelete: () -> Void
    @Environment(\.openURL) private var openURL
    @State private var title = ""
    @State private var notes = ""
    @State private var due: TaskDue = .none

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("Task").font(.rain(28, .heavy))
                Field(label: "What", text: $title)
                Field(label: "Notes", text: $notes, lines: 2...6)
                DueChips(due: $due)
                if let link = task.link, let url = URL(string: link) {
                    Button("Open the mail") { openURL(url) }.buttonStyle(QuietButtonStyle())
                }
                HStack(spacing: 8) {
                    Button("Save") { onSave(title.trimmingCharacters(in: .whitespaces), notes, due) }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty)
                    Button("Delete", role: .destructive, action: onDelete).buttonStyle(QuietButtonStyle(danger: true))
                }
            }
            .padding(22)
        }
        .onAppear { title = task.title; notes = task.notes; due = TaskDue.of(task) }
    }
}
