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

/// Which model answers and with which key. Used in Settings and in setup.
struct BrainSettings: View {
    var name: String
    var onSaved: () -> Void = {}
    @State private var provider: Provider = .echo
    @State private var model = ""
    @State private var address = ""
    @State private var key = ""
    @State private var hasKey = false
    @State private var note: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            RowGroup {
                ForEach(Array(Models.all.enumerated()), id: \.offset) { i, option in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    Button {
                        provider = option
                        hasKey = Keys.has(Models.keyName(option))
                        note = nil
                    } label: {
                        HStack {
                            Text(Models.label(option)).font(.rain(17, .bold)).foregroundStyle(Theme.ink)
                            Spacer()
                            if provider == option { Image(systemName: "checkmark").font(.system(size: 16, weight: .bold)).foregroundStyle(Theme.ink) }
                        }
                        .padding(.horizontal, 18).frame(minHeight: 56)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            switch provider {
            case .echo: Note("\(name) repeats what you say, so you can try the app without a model.")
            case .onDevice: Note(OnDeviceModel.shared.describe())
            default: Note("Replies come from this provider with your own key. Messages go straight from this iPhone to them.")
            }
            if Models.needsKey(provider) {
                Field(label: "Model, like \(Models.placeholder(provider))", text: $model)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                SecureField(hasKey ? "Key saved. Type a new one to replace it" : "Paste your key", text: $key)
                    .font(.rain(17))
                    .padding(.horizontal, 18).padding(.vertical, 14)
                    .background(Theme.field, in: Capsule())
                    .overlay(Capsule().stroke(Theme.line2, lineWidth: 1))
                if provider == .openAi || provider == .gemini {
                    Field(label: "Address (optional)", text: $address)
                        .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                }
                Note("Your key is locked in this iPhone's Keychain. It is never saved with your chats.")
            }
            HStack(spacing: 10) {
                Button("Save", action: save).buttonStyle(PillStyle(kind: .ink, height: 46))
                if Models.needsKey(provider) && hasKey {
                    Button("Remove key") {
                        Keys.put(Models.keyName(provider), nil)
                        hasKey = false
                    }
                    .buttonStyle(PillStyle(kind: .danger, height: 46))
                }
                if let note { Text(note).font(.rain(15, .bold)).foregroundStyle(Theme.muted) }
            }
            ErrorLine(text: error)
        }
        .task {
            provider = Models.provider()
            model = Models.name()
            address = Models.address()
            hasKey = Keys.has(Models.keyName(provider))
        }
    }

    private func save() {
        let chosen = provider, n = model, a = address, k = key
        do {
            try Models.save(chosen, name: n, address: a)
            if !k.isEmpty { Keys.put(Models.keyName(chosen), k) }
            key = ""
            hasKey = Keys.has(Models.keyName(chosen))
            error = nil
            note = "Saved."
            onSaved()
        } catch {
            self.error = friendly(error)
            note = nil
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
