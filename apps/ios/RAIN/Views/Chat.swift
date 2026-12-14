import AVFoundation
import Speech
import SwiftUI

/// The chat on screen: which space, its messages, the reply arriving, the draft.
@MainActor @Observable
final class ChatModel {
    /// nil is "Everything"; "" is a new space not made yet.
    private(set) var space: String?
    private(set) var conversationId: String?
    private(set) var title = ""
    private(set) var saved: [Message] = []
    private(set) var pending: String?
    private(set) var streaming: String?
    private(set) var busy = false
    private(set) var loaded = false
    var draft = ""
    var error: String?

    var label: String {
        if space == nil { return "Everything" }
        if conversationId == nil || title.isEmpty { return "New space" }
        return title
    }

    func open(_ spaceId: String?) {
        if busy { Store.core.cancel() }
        space = spaceId
        conversationId = spaceId ?? UserDefaults.standard.string(forKey: Prefs.mainChat)
        title = ""
        saved = []
        loaded = false
        error = nil
        Task { await reload() }
    }

    func startNew() {
        if busy { Store.core.cancel() }
        space = ""
        conversationId = nil
        title = ""
        saved = []
        loaded = true
        error = nil
    }

    func reload() async {
        guard let id = conversationId else { loaded = true; return }
        let result = await work { () -> (String?, [Message]) in
            let chat = try Store.core.listConversations().first { $0.id == id }
            return (chat?.title, chat == nil ? [] : try Store.core.messages(conversationId: id))
        }
        switch result {
        case .success(let (t, m)):
            if t == nil && space == nil {
                UserDefaults.standard.removeObject(forKey: Prefs.mainChat)
                conversationId = nil
            }
            title = t ?? ""
            saved = m
        case .failure(let e): error = friendly(e)
        }
        loaded = true
    }

    func send(_ typed: String? = nil) async {
        let text = (typed ?? draft).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !busy else { return }
        if typed == nil { draft = "" }
        busy = true
        error = nil
        pending = text
        streaming = ""
        Voice.shared.stopSpeaking()
        Asking.shared.doing = nil
        var id = conversationId
        if id == nil {
            switch await work({ try Store.core.createConversation() }) {
            case .success(let chat):
                id = chat.id
                conversationId = chat.id
                if space == nil { UserDefaults.standard.set(chat.id, forKey: Prefs.mainChat) } else { space = chat.id }
            case .failure(let e):
                error = friendly(e); pending = nil; streaming = nil; busy = false
                return
            }
        }
        let chatId = id!
        let listener = Stream { [weak self] sofar in
            Task { @MainActor in self?.streaming = sofar }
        }
        let result = await work {
            try Store.core.sendMessage(conversationId: chatId, text: text, choice: Models.choice(), listener: listener, localModel: OnDeviceModel.shared, tools: AppTools.shared)
        }
        if case .failure(let e) = result { error = friendly(e) }
        await reload()
        pending = nil
        streaming = nil
        busy = false
        Asking.shared.doing = nil
        if case .success = result, UserDefaults.standard.bool(forKey: Prefs.readAloud),
           let last = saved.last(where: { $0.role == .assistant }) {
            Voice.shared.speak(key: last.id, text: last.text)
        }
    }

    func stop() { Store.core.cancel() }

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

private struct Line: Identifiable, Equatable {
    let id: String
    let mine: Bool
    let text: String
}

private let suggestions = ["Plan my day", "Draft a polite reply", "Remember that I'm vegetarian", "What's in the news today?"]

/// The messages, between the floating bars.
struct ChatPane: View {
    @Bindable var model: ChatModel
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var asking = Asking.shared
    @State private var voice = Voice.shared
    @Environment(\.accessibilityReduceMotion) private var still

    private var lines: [Line] {
        var out = model.saved.map { Line(id: $0.id, mine: $0.role == .user, text: $0.text) }
        if let p = model.pending { out.append(Line(id: "pending", mine: true, text: p)) }
        // One live row for the answer: it reads "is thinking" until the first
        // words arrive, then the same row becomes the reply. Never two rows.
        if model.busy || !(model.streaming ?? "").isEmpty {
            out.append(Line(id: "streaming", mine: false, text: model.streaming ?? ""))
        }
        return out
    }

    var body: some View {
        ScrollViewReader { reader in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if model.loaded && lines.isEmpty && !model.busy { empty }
                    ForEach(Array(lines.enumerated()), id: \.element.id) { i, line in
                        let first = !line.mine && (i == 0 || lines[i - 1].mine)
                        Group {
                            if line.id == "streaming" && line.text.isEmpty {
                                ThinkingRow(label: asking.request != nil ? "Waiting for your yes" : asking.doing ?? "\(name) is thinking")
                            } else {
                                Bubble(line: line, name: name, showName: first, streaming: line.id == "streaming", voice: voice)
                            }
                        }
                        .id(line.id)
                        // Rows arrive with a rise but leave at once, so a
                        // finished reply never sits on top of the live one.
                        .transition(.asymmetric(
                            insertion: still ? .opacity : .opacity.combined(with: .offset(y: 14)),
                            removal: .identity
                        ))
                    }
                    ErrorLine(text: model.error)
                }
                .padding(.horizontal, 16)
                .padding(.top, top + 8)
                .padding(.bottom, bottom + 16)
                .animation(still ? nil : Theme.ease(0.42), value: lines)
            }
            .scrollDismissesKeyboard(.interactively)
            .onChange(of: lines.count) { _, _ in scrollDown(reader) }
            .onChange(of: model.streaming?.count) { _, _ in scrollDown(reader) }
        }
    }

    private var empty: some View {
        VStack(alignment: .leading, spacing: 0) {
            CurlMark(size: 56, motion: .idle)
            Text("What should \(name) do?").font(.rain(28, .heavy)).padding(.top, 20)
            Note("\(name) plans it, does the small steps, and stops for your yes before anything is sent, paid or deleted.").padding(.top, 8)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(suggestions, id: \.self) { s in
                        Button(s) { model.draft = s }
                            .buttonStyle(PillStyle(kind: .outline, height: 42))
                    }
                }
            }
            .padding(.top, 20)
        }
        .padding(.top, 80)
        .padding(.horizontal, 12)
    }

    private func scrollDown(_ reader: ScrollViewProxy) {
        guard let target = lines.last?.id else { return }
        withAnimation(still ? nil : Theme.ease(0.3)) { reader.scrollTo(target, anchor: .bottom) }
    }
}

/// "Juno is thinking", in the same place and size as the name above a reply,
/// so the label turns into the name without anything jumping.
private struct ThinkingRow: View {
    let label: String
    var body: some View {
        HStack(spacing: 8) {
            CurlMark(size: 22, motion: .thinking)
            Text(label).font(.rain(15, .bold)).foregroundStyle(Theme.muted).lineLimit(1)
        }
        .padding(.leading, 6)
    }
}

private struct Bubble: View {
    let line: Line
    let name: String
    let showName: Bool
    let streaming: Bool
    let voice: Voice

    var body: some View {
        VStack(alignment: line.mine ? .trailing : .leading, spacing: 6) {
            if showName {
                HStack(spacing: 8) {
                    CurlMark(size: 22, motion: streaming ? .thinking : .still)
                    Text(name).font(.rain(15, .bold)).foregroundStyle(Theme.muted).lineLimit(1)
                }
                .padding(.leading, 6)
            }
            Text(line.text + (streaming ? " ▍" : ""))
                .font(.rain(17))
                .lineSpacing(4)
                .foregroundStyle(Theme.ink)
                .padding(.horizontal, 18).padding(.vertical, line.mine ? 12 : 16)
                .background(
                    line.mine ? Theme.s3 : Theme.s1,
                    in: UnevenRoundedRectangle(
                        topLeadingRadius: line.mine ? 24 : 26,
                        bottomLeadingRadius: line.mine ? 24 : 26,
                        bottomTrailingRadius: line.mine ? 8 : 26,
                        topTrailingRadius: line.mine ? 24 : 26,
                        style: .continuous
                    )
                )
                .frame(maxWidth: line.mine ? 290 : 340, alignment: line.mine ? .trailing : .leading)
                .contextMenu {
                    Button { UIPasteboard.general.string = line.text } label: { Label("Copy", systemImage: "doc.on.doc") }
                    if !line.mine && !streaming {
                        if voice.speaking == line.id {
                            Button { voice.stopSpeaking() } label: { Label("Stop reading", systemImage: "stop") }
                        } else {
                            Button { voice.speak(key: line.id, text: line.text) } label: { Label("Read aloud", systemImage: "speaker.wave.2") }
                        }
                    }
                }
        }
        .frame(maxWidth: .infinity, alignment: line.mine ? .trailing : .leading)
    }
}

/// The floating message bar: text, the mic, and one ink button that sends,
/// or with nothing typed, listens and sends what you say.
struct MessageBar: View {
    @Bindable var model: ChatModel
    var name: String
    @State private var voice = Voice.shared
    @State private var explainMic = false
    @State private var sendWhenDone = false
    @State private var before = ""
    @FocusState private var focused: Bool

    private var hasInput: Bool { !model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        HStack(alignment: .bottom, spacing: 4) {
            ZStack(alignment: .leading) {
                if voice.listening && model.draft.isEmpty {
                    HStack(spacing: 10) {
                        Levels(level: voice.level)
                        Text("Listening").font(.rain(18)).foregroundStyle(Theme.muted)
                    }
                } else {
                    TextField("Message", text: $model.draft, axis: .vertical)
                        .lineLimit(1...6)
                        .font(.rain(18))
                        .focused($focused)
                }
            }
            .padding(.vertical, 13)
            .padding(.leading, 13)
            .frame(maxWidth: .infinity, alignment: .leading)

            if !model.busy {
                CircleIcon(symbol: voice.listening ? "stop.fill" : "mic", label: voice.listening ? "Stop listening" : "Speak",
                           size: 46, fill: voice.listening ? Theme.s3 : Theme.s1, edge: nil) {
                    voice.listening ? voice.stopListening() : start(send: false)
                }
            }
            CircleIcon(
                symbol: model.busy ? "stop.fill" : hasInput ? "arrow.up" : "waveform",
                label: model.busy ? "Stop" : hasInput ? "Send" : "Talk",
                size: 48, fill: Theme.ink, edge: nil, tint: Theme.bg
            ) {
                if model.busy { model.stop() }
                else if hasInput {
                    if voice.listening { voice.stopListening() }
                    UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    Task { await model.send() }
                } else if voice.listening { voice.stopListening() }
                else { start(send: true) }
            }
        }
        .padding(7)
        .background(Theme.s1, in: RoundedRectangle(cornerRadius: 31, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 31, style: .continuous).stroke(Theme.line, lineWidth: 1))
        .alert("Let \(name) hear you?", isPresented: $explainMic) {
            Button("Allow the mic") { Task { await askAndListen() } }
            Button("Not now", role: .cancel) {}
        } message: {
            Text("The mic is only on while you speak. Your iPhone turns your words into text, on the iPhone where it can, and they go into the message box for you to send.")
        }
    }

    private func start(send: Bool) {
        sendWhenDone = send
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        if AVAuthorization.granted { listen() } else { explainMic = true }
    }

    private func askAndListen() async {
        if await voice.allow() { listen() } else {
            model.error = "\(name) can't hear you without the mic and speech recognition. You can allow them in Settings."
        }
    }

    private func listen() {
        before = model.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        model.error = nil
        voice.listen(
            onWords: { words in model.draft = [before, words].filter { !$0.isEmpty }.joined(separator: " ") },
            onDone: { words in
                guard let words else { return }
                model.draft = [before, words].filter { !$0.isEmpty }.joined(separator: " ")
                if sendWhenDone { Task { await model.send() } }
            },
            onError: { model.error = $0 }
        )
    }
}

/// Whether the mic and speech recognition are both already allowed.
enum AVAuthorization {
    static var granted: Bool {
        SFSpeechRecognizer.authorizationStatus() == .authorized && AVAudioApplication.shared.recordPermission == .granted
    }
}

/// Five bars that follow how loud the person is speaking.
private struct Levels: View {
    var level: Float
    var body: some View {
        HStack(spacing: 3) {
            ForEach(Array([0.5, 0.85, 1, 0.7, 0.45].enumerated()), id: \.offset) { _, shape in
                Capsule().fill(Theme.ink)
                    .frame(width: 4, height: 22 * max(0.2, min(1, 0.25 + 0.75 * CGFloat(level) * shape)))
            }
        }
        .frame(height: 22)
        .animation(.easeOut(duration: 0.12), value: level)
    }
}
