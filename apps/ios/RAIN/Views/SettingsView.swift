import SwiftUI

/// Light, Dark or Phone, as three segments with the current one raised.
struct LookPicker: View {
    @Binding var look: Look
    var body: some View {
        HStack(spacing: 4) {
            ForEach(Look.allCases) { option in
                let here = option == look
                Button { look = option } label: {
                    HStack(spacing: 8) {
                        Image(systemName: option.symbol).font(.system(size: 15, weight: .semibold))
                        Text(option.label).font(.rain(15, .bold))
                    }
                    .foregroundStyle(here ? Theme.ink : Theme.muted)
                    .frame(maxWidth: .infinity, minHeight: 46)
                    .background(here ? Theme.s1 : Theme.s2, in: Capsule())
                    .overlay { if here { Capsule().stroke(Theme.line2, lineWidth: 1) } }
                }
                .buttonStyle(Pressable())
            }
        }
        .padding(4)
        .background(Theme.s2, in: Capsule())
    }
}

/// Small, Default or Large text, as three segments like the look picker.
struct SizePicker: View {
    @AppStorage(Prefs.size) private var raw = UiSize.normal.rawValue
    var body: some View {
        let size = UiSize(rawValue: raw) ?? .normal
        HStack(spacing: 4) {
            ForEach(UiSize.allCases) { option in
                let here = option == size
                Button { raw = option.rawValue } label: {
                    Text(option.label)
                        .font(.custom(Theme.fontName, size: option == .small ? 13 : option == .normal ? 15 : 17).weight(.bold))
                        .foregroundStyle(here ? Theme.ink : Theme.muted)
                        .frame(maxWidth: .infinity, minHeight: 46)
                        .background(here ? Theme.s1 : Theme.s2, in: Capsule())
                        .overlay { if here { Capsule().stroke(Theme.line2, lineWidth: 1) } }
                }
                .buttonStyle(Pressable())
                .accessibilityAddTraits(here ? .isSelected : [])
            }
        }
        .padding(4)
        .background(Theme.s2, in: Capsule())
    }
}

/// The assistant's name, saved in the core.
struct NameEditor: View {
    @Binding var name: String
    @State private var draft = ""
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Field(label: "Your assistant's name", text: $draft)
                .onChange(of: draft) { _, v in if v.count > 32 { draft = String(v.prefix(32)) }; error = nil }
            if draft.trimmingCharacters(in: .whitespaces) != name {
                Button("Save name") {
                    let typed = draft.isEmpty ? "RAIN" : draft
                    Task {
                        switch await work({ try Store.core.setAssistantName(name: typed) }) {
                        case .success(let saved): draft = saved; name = saved
                        case .failure(let e): error = friendly(e)
                        }
                    }
                }
                .buttonStyle(PillStyle(kind: .outline, height: 44))
            }
            ErrorLine(text: error)
        }
        .onAppear { draft = name }
    }
}

/// Which model answers and with which key: pick a kind, pick a model from a
/// short list (or type one), and one button that tests the choice with a tiny
/// request before saving it. Used in Settings and in setup.
struct BrainSettings: View {
    var name: String
    var actionLabel: String = "Save"
    var onSaved: () -> Void = {}
    @State private var kind: Models.Kind = .tryIt
    @State private var savedKind: Models.Kind = .tryIt
    @State private var savedModel = ""
    @State private var model = ""
    @State private var other = false
    @State private var address = ""
    @State private var key = ""
    @State private var hasKey = false
    @State private var busy = false
    @State private var note: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            RowGroup {
                ForEach(Array(Models.Kind.allCases.enumerated()), id: \.offset) { i, option in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    choiceRow(option.label, sub: option.sub, chosen: kind == option) { pick(option) }
                }
            }
            switch kind {
            case .tryIt:
                Note("\(name) repeats what you say, so you can try the app without a model.")
            case .phone:
                Note(OnDeviceModel.shared.describe())
                GroupLabel("Coming soon to RAIN")
                RowGroup {
                    ForEach(Array(Models.local.enumerated()), id: \.offset) { i, option in
                        if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                        HStack(spacing: 12) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(option.name).font(.rain(17, .bold)).foregroundStyle(Theme.muted)
                                Text("\(option.size). \(option.note).").font(.rain(14)).foregroundStyle(Theme.muted)
                            }
                            Spacer(minLength: 8)
                            Text("Soon").font(.rain(13, .bold)).foregroundStyle(Theme.muted)
                        }
                        .padding(.horizontal, 18).padding(.vertical, 10).frame(minHeight: 56)
                    }
                }
            default:
                let options = Models.options(kind)
                if !options.isEmpty {
                    RowGroup {
                        ForEach(Array(options.enumerated()), id: \.offset) { i, option in
                            if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                            choiceRow(option.name, sub: option.note, chosen: !other && model == option.id) {
                                model = option.id
                                other = false
                            }
                        }
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        choiceRow("Other model", sub: "Type its name", chosen: other) {
                            if !other { model = "" }
                            other = true
                        }
                    }
                }
                if kind == .compatible {
                    Field(label: "Address, like https://…/v1/", text: $address)
                        .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                }
                if options.isEmpty || other {
                    Field(label: "Model name, like \(Models.placeholder(kind))", text: $model)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                }
                SecureField(hasKey ? "Key saved. Type a new one to replace it"
                            : (kind == .compatible ? "Key, if your server needs one" : "Paste your key"), text: $key)
                    .font(.rain(17))
                    .padding(.horizontal, 18).padding(.vertical, 14)
                    .background(Theme.field, in: Capsule())
                    .overlay(Capsule().stroke(Theme.line2, lineWidth: 1))
                Note("Your key is locked in this iPhone's Keychain. It is never saved with your chats, and messages go straight from this iPhone to the model.")
            }
            HStack(spacing: 10) {
                Button(busy ? "Checking…" : actionLabel, action: save)
                    .buttonStyle(PillStyle(kind: .ink, height: 48))
                    .disabled(busy)
                if Models.takesKey(kind) && hasKey && !busy {
                    Button("Remove key") {
                        Keys.put(Models.keyName(kind), nil)
                        hasKey = false
                    }
                    .buttonStyle(PillStyle(kind: .danger, height: 48))
                }
            }
            if let note { Text(note).font(.rain(15, .bold)).foregroundStyle(Theme.muted) }
            ErrorLine(text: error)
        }
        .task {
            savedKind = Models.kind()
            savedModel = Models.name()
            address = Models.address()
            pick(savedKind)
        }
    }

    private func choiceRow(_ title: String, sub: String, chosen: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.rain(17, .bold)).foregroundStyle(Theme.ink)
                    Text(sub).font(.rain(14)).foregroundStyle(Theme.muted)
                }
                Spacer(minLength: 8)
                if chosen {
                    Image(systemName: "checkmark").font(.system(size: 16, weight: .bold)).foregroundStyle(Theme.ink)
                }
            }
            .padding(.horizontal, 18).padding(.vertical, 10).frame(minHeight: 56)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func pick(_ next: Models.Kind) {
        kind = next
        let options = Models.options(next)
        if next == savedKind {
            model = savedModel
        } else if !options.isEmpty {
            model = options[min(1, options.count - 1)].id
        } else {
            model = ""
        }
        other = !options.isEmpty && !options.contains { $0.id == model }
        key = ""
        hasKey = Keys.has(Models.keyName(next))
        note = nil
        error = nil
    }

    private func save() {
        let chosen = kind
        let typedKey = key.trimmingCharacters(in: .whitespacesAndNewlines)
        let chosenModel = model.trimmingCharacters(in: .whitespaces)
        let chosenAddress = address.trimmingCharacters(in: .whitespaces)
        note = nil
        error = nil
        if Models.needsKey(chosen) && typedKey.isEmpty && !hasKey { error = "Paste your key first."; return }
        if Models.takesKey(chosen) && chosenModel.isEmpty { error = "Pick a model or type its name."; return }
        if chosen == .compatible && chosenAddress.isEmpty { error = "Type your server's address."; return }
        if chosen == .phone && !OnDeviceModel.shared.isAvailable() {
            error = "Apple Intelligence isn't ready on this iPhone. Pick Try it or a model with your own key."
            return
        }
        busy = true
        let useKey = typedKey.isEmpty ? (Keys.get(Models.keyName(chosen)) ?? "") : typedKey
        Task {
            let result = await work {
                try Store.core.testModel(choice: Models.choice(chosen, model: chosenModel, address: chosenAddress, key: useKey))
            }
            busy = false
            switch result {
            case .success:
                do {
                    if !typedKey.isEmpty { Keys.put(Models.keyName(chosen), typedKey) }
                    try Models.save(chosen, name: chosenModel, address: chosenAddress)
                    key = ""
                    savedKind = chosen
                    savedModel = chosenModel
                    hasKey = Keys.has(Models.keyName(chosen))
                    note = Models.takesKey(chosen) ? "It works. Saved." : "Saved."
                    onSaved()
                } catch {
                    self.error = friendly(error)
                }
            case .failure(let e):
                error = friendly(e)
            }
        }
    }
}

/// Everything in Settings, inside the sheet.
struct SettingsSheet: View {
    @Binding var name: String
    var onConnections: () -> Void
    @Environment(\.dismiss) private var dismiss
    @AppStorage(Prefs.look) private var lookRaw = Look.phone.rawValue
    @AppStorage(Prefs.readAloud) private var readAloud = false
    @AppStorage(Prefs.alwaysOn) private var alwaysOn = true
    @State private var usage: UsageTotals?
    @State private var told = ""
    @State private var showTold = false

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Settings").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
                Spacer()
                Button("Done") { dismiss() }.buttonStyle(PillStyle(kind: .soft, height: 42))
            }
            .padding(.horizontal, 22).padding(.top, 18).padding(.bottom, 6)
            ScrollView {
                VStack(alignment: .leading, spacing: 6) {
                    GroupLabel("Look")
                    LookPicker(look: Binding(get: { Look(rawValue: lookRaw) ?? .phone }, set: { lookRaw = $0.rawValue }))
                    Note("Phone follows your iPhone's light or dark setting.").padding(.leading, 18).padding(.top, 4)
                    GroupLabel("Size")
                    SizePicker()
                    Note("Your iPhone's own text size still applies on top.").padding(.leading, 18).padding(.top, 4)
                    GroupLabel("Name")
                    Card { NameEditor(name: $name) }
                    GroupLabel("Brain")
                    BrainSettings(name: name)
                    GroupLabel("When \(name) speaks")
                    RowGroup {
                        InkToggle(title: "Read replies aloud",
                                  sub: "With your iPhone's own voice. You can also hold any reply and tap Read aloud.",
                                  on: $readAloud)
                    }
                    GroupLabel("Always on")
                    RowGroup {
                        InkToggle(title: "Keep \(name) working in the background",
                                  sub: "Routines run while the app is closed and you get a notification when a reply is ready. iPhone decides the exact times, so they can run late. Off, they run when you open the app. Reminders always ring on time.",
                                  on: Binding(get: { alwaysOn }, set: { on in
                                      alwaysOn = on
                                      if on {
                                          Routines.askToNotify()
                                          Routines.schedule()
                                      } else {
                                          Routines.cancel()
                                      }
                                  }))
                    }
                    GroupLabel("\(name) starts the talk")
                    OnItsOwn(name: name)
                    GroupLabel("Apps and the internet")
                    RowGroup {
                        Button(action: onConnections) {
                            HStack(spacing: 14) {
                                Image(systemName: "square.grid.2x2").font(.system(size: 18, weight: .semibold))
                                VStack(alignment: .leading, spacing: 2) {
                                    Text("Connections").font(.rain(17, .bold))
                                    Text("Services and the internet \(name) can use").font(.rain(14)).foregroundStyle(Theme.muted)
                                }
                                Spacer()
                                Image(systemName: "chevron.right").foregroundStyle(Theme.muted)
                            }
                            .foregroundStyle(Theme.ink)
                            .padding(.horizontal, 18).frame(minHeight: 62)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    GroupLabel("This month")
                    Card {
                        if let u = usage, u.calls > 0 {
                            Text("\(u.calls) replies, \(u.inputTokens + u.outputTokens) tokens")
                            Text(String(format: "About $%.4f", Double(u.costMicroUsd) / 1_000_000))
                            if u.unpricedCalls > 0 { Note("\(u.unpricedCalls) replies came from models \(name) has no price for.") }
                        } else {
                            Note("No model calls yet.")
                        }
                    }
                    GroupLabel("Privacy")
                    RowGroup {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Everything stays on this iPhone").font(.rain(17, .bold))
                            Text("Chats, memory and routines live here. There is no RAIN server.").font(.rain(14)).foregroundStyle(Theme.muted)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 18).padding(.vertical, 12)
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        Button { showTold.toggle() } label: {
                            VStack(alignment: .leading, spacing: 6) {
                                Text("What \(name) is told").font(.rain(17, .bold))
                                Text(showTold ? told : "The words read before every reply, then your memory notes")
                                    .font(.rain(14)).foregroundStyle(showTold ? Theme.ink2 : Theme.muted)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, 18).padding(.vertical, 12)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                    VStack(spacing: 8) {
                        CurlMark(size: 28, color: Theme.muted)
                        HStack(spacing: 8) {
                            Wordmark(size: 16)
                            Text("by sane.ai").font(.rain(14)).foregroundStyle(Theme.muted)
                            Text("Beta").font(.rain(13, .bold)).foregroundStyle(Theme.ink2)
                                .padding(.horizontal, 10).padding(.vertical, 3)
                                .background(Theme.s3, in: Capsule())
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.top, 24).padding(.bottom, 40)
                }
                .foregroundStyle(Theme.ink)
                .padding(.horizontal, 16)
            }
            .scrollDismissesKeyboard(.interactively)
        }
        .background(Theme.sheet2)
        .task(id: name) {
            let monthStart = Calendar.current.dateInterval(of: .month, for: Date())?.start ?? Date()
            let since = Int64(monthStart.timeIntervalSince1970)
            if case .success(let u) = await work({ try Store.core.usageSince(since: since) }) { usage = u }
            if case .success(let t) = await work({ try Store.core.currentInstructions() }) { told = t }
        }
    }
}

/// Messages RAIN starts on its own and the morning brief. The model decides
/// what to say from the day; these only set when it may speak and how often.
struct OnItsOwn: View {
    var name: String
    @State private var s: NudgeSettings?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let now = s {
                RowGroup {
                    InkToggle(title: "Morning brief",
                              sub: "Your to-do list for the day, from mail, calendar and tasks.",
                              on: Binding(get: { now.briefEnabled }, set: { v in var n = now; n.briefEnabled = v; save(n) }))
                    if now.briefEnabled {
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        timeRow("Brief at", now.briefAt) { v in var n = now; n.briefAt = v; save(n) }
                    }
                    Divider().overlay(Theme.line).padding(.leading, 18)
                    InkToggle(title: "Message me on my own",
                              sub: "\(name) looks at your day and writes when something is worth it: new mail to check, a task, or how your day went.",
                              on: Binding(get: { now.enabled }, set: { v in var n = now; n.enabled = v; save(n) }))
                    if now.enabled {
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        timeRow("Quiet from", now.quietFrom) { v in var n = now; n.quietFrom = v; save(n) }
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        timeRow("Quiet until", now.quietTo) { v in var n = now; n.quietTo = v; save(n) }
                        Divider().overlay(Theme.line).padding(.leading, 18)
                        HStack {
                            Text("At most").font(.rain(17, .bold))
                            Spacer()
                            Picker("At most", selection: Binding(get: { now.maxPerDay }, set: { v in var n = now; n.maxPerDay = v; save(n) })) {
                                ForEach([UInt32(2), 4, 6], id: \.self) { Text("\($0) a day").tag($0) }
                            }
                            .pickerStyle(.segmented).frame(maxWidth: 220)
                        }
                        .padding(.horizontal, 18).padding(.vertical, 10)
                    }
                }
                Note("iPhone decides when \(name) may wake up, so these can come a little late.").padding(.leading, 18).padding(.top, 4)
            }
        }
        .task { if case .success(let v) = await work({ try Store.core.nudgeSettings() }) { s = v } }
    }

    private func timeRow(_ title: String, _ hm: String, _ set: @escaping (String) -> Void) -> some View {
        let parts = hm.split(separator: ":").compactMap { Int($0) }
        let date = Calendar.current.date(bySettingHour: parts.first ?? 8, minute: parts.count > 1 ? parts[1] : 0, second: 0, of: Date()) ?? Date()
        return DatePicker(title, selection: Binding(get: { date }, set: { d in
            let c = Calendar.current.dateComponents([.hour, .minute], from: d)
            set(String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0))
        }), displayedComponents: .hourAndMinute)
        .font(.rain(17, .bold))
        .tint(Theme.ink)
        .padding(.horizontal, 18).padding(.vertical, 8)
    }

    private func save(_ next: NudgeSettings) {
        s = next
        if next.enabled || next.briefEnabled { Routines.askToNotify() }
        Task { if case .success(let v) = await work({ try Store.core.setNudgeSettings(settings: next) }) { s = v } }
    }
}
