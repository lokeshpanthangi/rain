import SwiftUI

/// The open chat: saved messages, plus the reply while it arrives.
@MainActor @Observable
final class ChatModel {
    let id: String
    var title = ""
    var saved: [Message] = []
    var pending: String?
    var streaming: String?
    var busy = false
    var error: String?

    init(id: String) { self.id = id }

    func reload() async {
        let id = self.id
        let result = await work { () -> (String, [Message]) in
            let title = try Store.core.listConversations().first { $0.id == id }?.title ?? ""
            return (title, try Store.core.messages(conversationId: id))
        }
        switch result {
        case .success(let (t, m)): title = t; saved = m
        case .failure(let e): error = friendly(e)
        }
    }

    func send(_ text: String) async {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !busy else { return }
        busy = true
        error = nil
        pending = text
        streaming = ""
        Asking.shared.doing = nil
        let id = self.id
        let listener = Stream { [weak self] sofar in
            Task { @MainActor in self?.streaming = sofar }
        }
        let result = await work {
            try Store.core.sendMessage(conversationId: id, text: text, choice: Models.choice(), listener: listener, localModel: OnDeviceModel.shared, tools: AppTools.shared)
        }
        if case .failure(let e) = result { error = friendly(e) }
        await reload()
        pending = nil
        streaming = nil
        busy = false
        Asking.shared.doing = nil
    }

    func stop() { Store.core.cancel() }

    /// Collects the reply as it arrives and hands the text so far on.
    private final class Stream: ReplyListener, @unchecked Sendable {
        private var sofar = ""
        private let update: @Sendable (String) -> Void
        init(_ update: @escaping @Sendable (String) -> Void) { self.update = update }
        func onText(text: String) -> Bool {
            sofar += text
            update(sofar)
            return true
        }
    }
}

private struct Line: Identifiable {
    let id: String
    let mine: Bool
    let text: String
}

struct ChatView: View {
    @State private var model: ChatModel
    @State private var draft = ""
    @State private var confirmDelete = false
    @State private var asking = Asking.shared
    @Environment(\.dismiss) private var dismiss

    init(conversationId: String) {
        _model = State(initialValue: ChatModel(id: conversationId))
    }

    private var lines: [Line] {
        var out = model.saved.map { Line(id: $0.id, mine: $0.role == .user, text: $0.text) }
        if let p = model.pending { out.append(Line(id: "pending", mine: true, text: p)) }
        if let s = model.streaming { out.append(Line(id: "streaming", mine: false, text: s.isEmpty ? "…" : s)) }
        return out
    }

    var body: some View {
        VStack(spacing: 0) {
            ScrollViewReader { reader in
                ScrollView {
                    LazyVStack(spacing: 12) {
                        if lines.isEmpty {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("Say what you need done").font(.rain(19, .medium))
                                Note("RAIN plans it, does the small steps and stops for your yes before anything is sent, paid or deleted.")
                                Note("Replies come from \(Models.label(Models.provider())). You can change it in Settings.")
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                        ForEach(lines) { line in Bubble(line: line).id(line.id) }
                    }
                    .padding(16)
                }
                .scrollDismissesKeyboard(.interactively)
                .onChange(of: lines.count) { _, _ in scrollDown(reader) }
                .onChange(of: model.streaming?.count) { _, _ in scrollDown(reader) }
            }
            if asking.request != nil {
                WaitsForYou().frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16).padding(.vertical, 4)
            } else if model.busy, let doing = asking.doing {
                Note(doing).frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 16)
            }
            ErrorLine(text: model.error).padding(.horizontal, 16)
            HStack(alignment: .bottom, spacing: 8) {
                Field(label: "Message RAIN", text: $draft, lines: 1...6)
                if model.busy {
                    Button("Stop") { model.stop() }.buttonStyle(QuietButtonStyle())
                } else {
                    Button("Send") {
                        let text = draft
                        draft = ""
                        Task { await model.send(text) }
                    }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .padding(12)
        }
        .background(Theme.mist)
        .navigationTitle(model.title.isEmpty ? "Chat" : model.title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Delete", role: .destructive) { confirmDelete = true }.foregroundStyle(Theme.danger)
            }
        }
        .confirmationDialog("Delete this chat?", isPresented: $confirmDelete, titleVisibility: .visible) {
            Button("Delete", role: .destructive) {
                let id = model.id
                Task {
                    if case .success = await work({ try Store.core.deleteConversation(id: id) }) { dismiss() }
                }
            }
        } message: {
            Text("Its messages are removed from this iPhone. This can't be undone.")
        }
        .task { await model.reload() }
        .onDisappear { if model.busy { model.stop() } }
    }

    private func scrollDown(_ reader: ScrollViewProxy) {
        guard let last = lines.last else { return }
        reader.scrollTo(last.id, anchor: .bottom)
    }
}

private struct Bubble: View {
    let line: Line
    var body: some View {
        HStack {
            if line.mine { Spacer(minLength: 40) }
            Text(line.text)
                .font(.rain(17))
                .textSelection(.enabled)
                .padding(.horizontal, 16).padding(.vertical, 12)
                .foregroundStyle(line.mine ? Theme.paper : Theme.ink)
                .background(line.mine ? Theme.ink : Theme.paper, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
                .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(line.mine ? Color.clear : Theme.line, lineWidth: 1))
            if !line.mine { Spacer(minLength: 40) }
        }
    }
}
