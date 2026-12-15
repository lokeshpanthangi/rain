import SwiftUI

/// Today: a greeting, then one list of everything to do today (tasks, events,
/// reminders, to-dos found in mail), each with a tick.
struct BriefView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    var onConnections: () -> Void
    var onTasks: () -> Void
    var onBills: () -> Void = {}
    var onTrips: () -> Void = {}
    @Environment(\.openURL) private var openURL
    @State private var brief: DayBrief?
    @State private var looking = false
    @State private var linked = true
    @State private var calendarOn = PhoneCalendar.on
    @State private var error: String?

    /// How old the look at mail and calendars may get before Today looks again.
    private let staleSeconds: Int64 = 60 * 60

    var body: some View {
        PageScroll(top: top, bottom: bottom) {
            VStack(alignment: .leading, spacing: 4) {
                Text(brief?.dateLine ?? " ").font(.rain(15, .bold)).foregroundStyle(Theme.muted)
                Text(brief?.greeting ?? " ").font(.rain(32, .heavy)).foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                Text(brief?.summary ?? "").font(.rain(17)).foregroundStyle(Theme.ink2)
            }
            .padding(.horizontal, 4)

            HStack(spacing: 12) {
                Button { look() } label: {
                    HStack(spacing: 8) {
                        CurlMark(size: 22, motion: looking ? .thinking : .still)
                        Text(looking ? "Looking at your day…" : "Look again").font(.rain(15, .bold))
                    }
                    .padding(.vertical, 4)
                }
                .buttonStyle(Pressable())
                .disabled(looking)
                if let at = brief?.madeAt, !looking {
                    Text("Read at \(timeText(at))").font(.rain(14)).foregroundStyle(Theme.muted)
                }
            }
            if let note = brief?.note, !note.isEmpty, !looking { Note(note) }
            ErrorLine(text: error)

            if let b = brief {
                let open = b.items.filter { !$0.done }
                let done = b.items.filter { $0.done }
                Card {
                    HStack {
                        Text("To do today").font(.rain(19, .bold))
                        Spacer()
                        if !b.items.isEmpty {
                            Text("\(done.count) of \(b.items.count) done").font(.rain(14)).foregroundStyle(Theme.muted)
                        }
                    }
                    if b.items.isEmpty {
                        Note("Nothing for today yet. Add a task, or ask \(name) to remind you of something.")
                    }
                    ForEach(open + done, id: \.key) { item in
                        TickRow(title: item.title, detail: detail(item), done: item.done, late: item.overdue,
                                onToggle: { toggle(item) }, onOpen: opener(item), sources: item.sources)
                    }
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            Button(action: onTasks) { Label("All tasks", systemImage: "checklist") }
                                .buttonStyle(PillStyle(kind: .soft, height: 44))
                            Button(action: onBills) { Label("Bills", systemImage: "doc.text") }
                                .buttonStyle(PillStyle(kind: .soft, height: 44))
                            Button(action: onTrips) { Label("Trips", systemImage: "tram") }
                                .buttonStyle(PillStyle(kind: .soft, height: 44))
                        }
                    }
                }
            }

            if !linked || !calendarOn {
                Card {
                    Text("Bring in more of your day").font(.rain(19, .bold))
                    Note("\(name) reads only what you turn on, from this iPhone. Nothing goes to a server of ours.")
                    if !calendarOn {
                        Button {
                            Task {
                                calendarOn = await PhoneCalendar.turnOn()
                                await reload()
                            }
                        } label: { Label("Use this iPhone's calendar", systemImage: "calendar") }
                            .buttonStyle(PillStyle(kind: .outline, height: 46))
                    }
                    if !linked {
                        Button(action: onConnections) { Label("Connect mail and calendar", systemImage: "envelope") }
                            .buttonStyle(PillStyle(kind: .outline, height: 46))
                    }
                }
            }
        }
        .task {
            await reload()
            lookIfOld()
        }
        .onReceive(NotificationCenter.default.publisher(for: Briefs.stale)) { _ in
            Task { await reload(); look() }
        }
        .onReceive(NotificationCenter.default.publisher(for: Reminders.changed)) { _ in Task { await reload() } }
    }

    private func detail(_ item: BriefItem) -> String {
        var parts: [String] = []
        // Events already say "10:30 to 11:00" in their detail.
        if item.kind != .event, !item.overdue, let at = item.at { parts.append(timeText(at)) }
        if !item.detail.isEmpty { parts.append(item.detail) }
        return parts.joined(separator: " · ")
    }

    private func opener(_ item: BriefItem) -> (() -> Void)? {
        if let link = item.link, let url = URL(string: link) { return { openURL(url) } }
        if item.kind == .task { return onTasks }
        return nil
    }

    private func toggle(_ item: BriefItem) {
        guard var b = brief else { return }
        let day = b.day, key = item.key, done = !item.done
        if let i = b.items.firstIndex(where: { $0.key == key }) { b.items[i].done = done }
        brief = b
        Task {
            if case .failure(let e) = await work({ try Store.core.setBriefItemDone(day: day, key: key, done: done) }) { error = friendly(e) }
            await reload()
        }
    }

    private func reload() async {
        let phone = PhoneCalendar.today()
        switch await work({ try Store.core.dayBrief(phone: phone) }) {
        case .success(let b): brief = b; error = nil
        case .failure(let e): error = friendly(e)
        }
        if case .success(let links) = await work({ try Store.core.appLinks() }) { linked = links.contains { $0.linked } }
        calendarOn = PhoneCalendar.on
    }

    private func lookIfOld() {
        guard linked, let b = brief else { return }
        let now = Int64(Date().timeIntervalSince1970)
        if (b.madeAt.map { now - $0 > staleSeconds } ?? true) { look() }
    }

    private func look() {
        guard !looking else { return }
        looking = true
        Task {
            if case .failure(let e) = await work({
                try Store.core.refreshBrief(choice: Models.choice(), localModel: OnDeviceModel.shared, tools: AppTools.shared)
            }) { error = friendly(e) }
            await reload()
            looking = false
        }
    }
}
