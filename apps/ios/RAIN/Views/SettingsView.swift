import SwiftUI

struct SettingsView: View {
    @State private var provider: Provider = .echo
    @State private var name = ""
    @State private var address = ""
    @State private var key = ""
    @State private var hasKey = false
    @State private var usage: UsageTotals?
    @State private var told = ""
    @State private var showTold = false
    @State private var note: String?
    @State private var error: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    Card {
                        Text("Who answers").font(.rain(17, .medium))
                        ForEach(Models.all, id: \.self) { option in
                            Button {
                                provider = option
                                hasKey = Keys.has(Models.keyName(option))
                                note = nil
                            } label: {
                                HStack(spacing: 12) {
                                    Image(systemName: provider == option ? "largecircle.fill.circle" : "circle")
                                    Text(Models.label(option))
                                    Spacer()
                                }
                                .contentShape(Rectangle())
                                .padding(.vertical, 8)
                            }
                            .buttonStyle(.plain)
                        }
                        switch provider {
                        case .echo: Note("RAIN repeats what you say, to try the app without a model.")
                        case .onDevice: Note(OnDeviceModel.shared.describe())
                        default: Note("Replies come from this provider with your own key. Messages go straight from this iPhone to them.")
                        }
                    }
                    if Models.needsKey(provider) {
                        Card {
                            Field(label: Models.placeholder(provider), text: $name)
                                .textInputAutocapitalization(.never).autocorrectionDisabled()
                            SecureField(hasKey ? "Key saved. Type a new one to replace it" : "Your key", text: $key)
                                .font(.rain(17))
                                .padding(12)
                                .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
                                .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(Theme.line, lineWidth: 1))
                            if provider == .openAi || provider == .gemini {
                                Field(label: "Address (optional)", text: $address)
                                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                            }
                            Note("Your key is locked in this iPhone's Keychain. It is never saved with your chats.")
                            if hasKey {
                                Button("Remove key") {
                                    Keys.put(Models.keyName(provider), nil)
                                    hasKey = false
                                }
                                .buttonStyle(QuietButtonStyle(danger: true))
                            }
                        }
                    }
                    HStack(spacing: 12) {
                        Button("Save", action: save).buttonStyle(PrimaryButtonStyle())
                        if let note { Text(note).foregroundStyle(Theme.ok) }
                    }
                    ErrorLine(text: error)
                    InternetCard()
                    ConnectionsCard()
                    Card {
                        Text("This month").font(.rain(17, .medium))
                        if let u = usage, u.calls > 0 {
                            Text("\(u.calls) replies, \(u.inputTokens + u.outputTokens) tokens")
                            Text(String(format: "About $%.4f", Double(u.costMicroUsd) / 1_000_000))
                            if u.unpricedCalls > 0 { Note("\(u.unpricedCalls) replies came from models RAIN has no price for.") }
                        } else {
                            Note("No model calls yet.")
                        }
                    }
                    Card {
                        Text("What RAIN is told").font(.rain(17, .medium))
                        Note("RAIN reads these words, then your memory notes, before every reply.")
                        if showTold { Text(told).font(.rain(15)) }
                        Button(showTold ? "Hide" : "Show") { showTold.toggle() }.buttonStyle(QuietButtonStyle())
                    }
                    VStack(alignment: .leading, spacing: 4) {
                        Wordmark(size: 18)
                        Note("Version \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""), core \(coreVersion()). Everything stays on this iPhone.")
                    }
                }
                .padding(16)
            }
            .background(Theme.mist)
            .navigationTitle("Settings")
            .task { await load() }
        }
    }

    private func load() async {
        provider = Models.provider()
        name = Models.name()
        address = Models.address()
        hasKey = Keys.has(Models.keyName(provider))
        let monthStart = Calendar.current.dateInterval(of: .month, for: Date())?.start ?? Date()
        let since = Int64(monthStart.timeIntervalSince1970)
        if case .success(let u) = await work({ try Store.core.usageSince(since: since) }) { usage = u }
        if case .success(let t) = await work({ try Store.core.currentInstructions() }) { told = t }
    }

    private func save() {
        let chosen = provider, n = name, a = address, k = key
        do {
            try Models.save(chosen, name: n, address: a)
            if !k.isEmpty { Keys.put(Models.keyName(chosen), k) }
            key = ""
            hasKey = Keys.has(Models.keyName(chosen))
            error = nil
            note = "Saved."
        } catch {
            self.error = friendly(error)
            note = nil
        }
    }
}
