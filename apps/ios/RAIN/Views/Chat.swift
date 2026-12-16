import AVFoundation
import PhotosUI
import QuickLook
import Speech
import SwiftUI

/// One row of the chat. `id` never changes while the row is on screen: a
/// message sent here keeps its "sent-…" key after it is saved, so the list
/// never swaps one row for another mid-animation.
struct ChatLine: Identifiable, Equatable {
    let id: String
    let mine: Bool
    var text: String
    var messageId: String?
    var live = false
    var attachments: [Attachment] = []
}

/// The chat on screen: which space, its rows, the reply arriving, the draft.
@MainActor @Observable
final class ChatModel {
    /// nil is "Everything"; "" is a new space not made yet.
    private(set) var space: String?
    private(set) var conversationId: String?
    private(set) var title = ""
    /// The space's colour name for its messages; nil is the plain look.
    private(set) var color: String?
    private(set) var lines: [ChatLine] = []
    /// Goes up each time another chat opens, so the screen can cross-fade.
    private(set) var opened = 0
    private(set) var busy = false
    private(set) var loaded = false
    private(set) var draft = ""
    var error: String?
    /// Short replies the person can tap after the last answer.
    private(set) var suggestions: [String] = []
    /// Photos and files that go with the next message.
    private(set) var pending: [Attachment] = []
    /// Files being copied and read right now.
    private(set) var adding = 0

    /// Copy and read files the person picked or shared, for the next message.
    func attach(_ urls: [URL]) {
        guard !urls.isEmpty else { return }
        let room = Attachments.most - pending.count
        guard room > 0 else { error = "Up to 8 files go with one message."; return }
        adding += 1
        let take = Array(urls.prefix(room))
        Task {
            let got = await Task.detached { take.compactMap { Attachments.take($0) } }.value
            adding -= 1
            if got.count < take.count { error = "Some of those files couldn't be opened." }
            if urls.count > room { error = "Up to 8 files go with one message, so the rest were left out." }
            pending += got
        }
    }

    /// Photos from the library or the camera.
    func attach(images: [UIImage]) {
        guard !images.isEmpty else { return }
        let room = Attachments.most - pending.count
        guard room > 0 else { error = "Up to 8 files go with one message."; return }
        adding += 1
        let take = Array(images.prefix(room))
        Task {
            let got = await Task.detached { take.compactMap { Attachments.photo($0) } }.value
            adding -= 1
            if got.count < take.count { error = "A photo couldn't be read." }
            pending += got
        }
    }

    func unattach(_ item: Attachment) {
        pending.removeAll { $0 == item }
        Attachments.discard([item])
    }

    @ObservationIgnored private var typing: Task<Void, Never>?
    @ObservationIgnored private var sent = 0

    var label: String {
        if space == nil { return "Everything" }
        if conversationId == nil || title.isEmpty { return "New space" }
        return title
    }

    func open(_ spaceId: String?) {
        if busy { Store.core.cancel() }
        space = spaceId
        conversationId = spaceId ?? UserDefaults.standard.string(forKey: Prefs.mainChat)
        reset(loaded: false)
        Task { await reload() }
    }

    func startNew() {
        if busy { Store.core.cancel() }
        space = ""
        conversationId = nil
        reset(loaded: true)
    }

    /// Colour this space. A new space takes it when its first message makes it.
    func paint(_ name: String?) {
        color = name
        guard let id = conversationId else { return }
        Task { if case .failure(let e) = await work({ try Store.core.setConversationColor(id: id, color: name) }) { error = friendly(e) } }
    }

    private func reset(loaded: Bool) {
        suggestions = []
        title = ""
        color = nil
        lines = []
        error = nil
        self.loaded = loaded
        opened += 1
    }

    /// The person typed: their text wins over anything still typing itself in.
    func edit(_ text: String) {
        typing?.cancel()
        typing = nil
        typingTarget = nil
        draft = text
    }

    /// Types `target` into the box a few letters at a time, from what is
    /// there now, so a suggestion or spoken words flow in instead of jumping.
    /// What the box is typing toward, so Send never sends half a word.
    @ObservationIgnored private var typingTarget: String?

    /// Sends what's in the box, including words still being typed in.
    func sendNow() async {
        if let full = typingTarget { typing?.cancel(); typing = nil; draft = full }
        typingTarget = nil
        await send()
    }

    func typeTo(_ target: String, still: Bool, then: (@MainActor () -> Void)? = nil) {
        typing?.cancel()
        typingTarget = target
        if still || draft == target {
            draft = target
            typing = nil
            then?()
            return
        }
        typing = Task { [weak self] in
            while let self, self.draft != target {
                let common = String(self.draft.commonPrefix(with: target))
                if common.count < self.draft.count {
                    self.draft = common
                } else {
                    let step = max(1, (target.count - self.draft.count) / 6)
                    self.draft = String(target.prefix(self.draft.count + step))
                }
                try? await Task.sleep(for: .milliseconds(18))
                if Task.isCancelled { return }
            }
            self?.typing = nil
            self?.typingTarget = nil
            then?()
        }
    }

    func reload() async {
        guard let id = conversationId else { loaded = true; return }
        let opening = opened
        let result = await work { () -> (String?, String?, [Message]) in
            let chat = try Store.core.listConversations().first { $0.id == id }
            return (chat?.title, chat?.color, chat == nil ? [] : try Store.core.messages(conversationId: id))
        }
        // Another chat opened while this one loaded.
        guard opening == opened else { return }
        switch result {
        case .success(let (t, c, m)):
            color = c
            if t == nil && space == nil {
                UserDefaults.standard.removeObject(forKey: Prefs.mainChat)
                conversationId = nil
            }
            title = t ?? ""
            lines = m.map { ChatLine(id: $0.id, mine: $0.role == .user, text: $0.text, messageId: $0.id, attachments: $0.attachments) }
        case .failure(let e): error = friendly(e)
        }
        loaded = true
    }

    func send(_ typed: String? = nil) async {
        let words = (typed ?? draft).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty || !pending.isEmpty, !busy, adding == 0 else { return }
        let files = pending
        pending = []
        typing?.cancel()
        typing = nil
        if typed == nil || typed == draft { draft = "" }
        busy = true
        error = nil
        suggestions = []
        sent += 1
        let mineKey = "sent-u-\(sent)"
        let replyKey = "sent-a-\(sent)"
        let opening = opened
        lines.append(ChatLine(id: mineKey, mine: true, text: words, attachments: files))
        lines.append(ChatLine(id: replyKey, mine: false, text: "", live: true))
        Voice.shared.stopSpeaking()
        Asking.shared.doing = nil

        var id = conversationId
        if id == nil {
            switch await work({ try Store.core.createConversation() }) {
            case .success(let chat):
                id = chat.id
                conversationId = chat.id
                if let c = color { _ = await work { try Store.core.setConversationColor(id: chat.id, color: c) } }
                if space == nil { UserDefaults.standard.set(chat.id, forKey: Prefs.mainChat) } else { space = chat.id }
            case .failure(let e):
                error = friendly(e)
                lines.removeAll { $0.id == replyKey || $0.id == mineKey }
                pending = files + pending
                busy = false
                return
            }
        }
        let chatId = id!
        let stream = Stream { [weak self] sofar in
            guard let self, self.opened == opening else { return }
            self.update(replyKey) { $0.text = sofar }
        }
        let result = await work {
            PhoneClock.sync()
            return try Store.core.sendMessage(conversationId: chatId, text: words, choice: Models.choice(), listener: stream, localModel: OnDeviceModel.shared, tools: AppTools.shared, attachments: files)
        }
        busy = false
        Asking.shared.doing = nil
        guard opening == opened else { return }
        await settle(chatId, mineKey: mineKey, replyKey: replyKey, result: result)
    }

    /// Fills in the saved ids and the final text, in place, under the same keys.
    private func settle(_ id: String, mineKey: String, replyKey: String, result: Result<Message, Error>) async {
        let saved = await work { try Store.core.messages(conversationId: id) }
        if case .success(let all) = saved, let mine = all.last(where: { $0.role == .user }) {
            update(mineKey) { $0.messageId = mine.id }
        }
        switch result {
        case .success(let reply):
            update(replyKey) { $0.text = reply.text; $0.messageId = reply.id; $0.live = false; $0.attachments = reply.attachments }
            if UserDefaults.standard.bool(forKey: Prefs.readAloud) { Voice.shared.speak(key: reply.id, text: reply.text) }
            if !UserDefaults.standard.bool(forKey: Prefs.suggestOff) {
                let opening = opened
                Task {
                    let got = await work { Store.core.replySuggestions(conversationId: id, choice: Models.choice(), localModel: OnDeviceModel.shared) }
                    if case .success(let list) = got, opening == opened, !busy, draft.isEmpty { suggestions = list }
                }
            }
        case .failure(let e):
            error = friendly(e)
            if lines.first(where: { $0.id == replyKey })?.text.isEmpty ?? true {
                lines.removeAll { $0.id == replyKey }
            } else {
                update(replyKey) { $0.live = false }
            }
        }
        if title.isEmpty, case .success(let chats) = await work({ try Store.core.listConversations() }) {
            title = chats.first { $0.id == id }?.title ?? ""
        }
    }

    private func update(_ key: String, _ change: (inout ChatLine) -> Void) {
        guard let i = lines.firstIndex(where: { $0.id == key }) else { return }
        change(&lines[i])
    }

    func stop() { Store.core.cancel() }

    /// Collects streamed text on the core's thread and hands the screen at
    /// most one update per main-thread turn, however fast the words come.
    private final class Stream: ReplyListener, @unchecked Sendable {
        private let lock = NSLock()
        private var sofar = ""
        private var queued = false
        private let update: @MainActor (String) -> Void
        init(_ update: @escaping @MainActor (String) -> Void) { self.update = update }

        func onText(text: String) -> Bool {
            lock.lock()
            sofar += text
            // RAIN dropped the words so far (a checked try, or a long reply
            // made short): the bubble starts again.
            if let restart = sofar.range(of: "[[restart]]", options: .backwards) {
                sofar = String(sofar[restart.upperBound...])
            }
            let post = !queued
            queued = true
            lock.unlock()
            if post {
                DispatchQueue.main.async {
                    MainActor.assumeIsolated {
                        self.lock.lock()
                        let now = self.sofar
                        self.queued = false
                        self.lock.unlock()
                        self.update(now)
                    }
                }
            }
            return true
        }
    }
}

private let suggestions = ["Plan my day", "Draft a polite reply", "Remember that I'm vegetarian", "What's in the news today?"]

/// The messages, between the floating bars. The list stays pinned to the
/// bottom as a reply grows, without a scroll per word.
struct ChatPane: View {
    @Bindable var model: ChatModel
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var asking = Asking.shared
    @State private var voice = Voice.shared
    @Environment(\.accessibilityReduceMotion) private var still

    private var status: String {
        asking.request != nil ? "Waiting for your yes" : asking.doing ?? "\(name) is thinking"
    }

    var body: some View {
        ScrollViewReader { reader in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    let shown = model.lines
                    if model.loaded && shown.isEmpty { empty }
                    ForEach(Array(shown.enumerated()), id: \.element.id) { i, line in
                        Group {
                            if line.mine {
                                MineBubble(line: line, shade: Theme.space(model.color))
                            } else {
                                ReplyView(
                                    line: line, name: name,
                                    showName: i == 0 || shown[i - 1].mine,
                                    status: status, voice: voice
                                )
                            }
                        }
                        .id(line.id)
                        // Rows rise in when added; nothing is ever replaced.
                        .transition(.asymmetric(
                            insertion: still ? .opacity : .opacity.combined(with: .offset(y: 14)),
                            removal: .opacity
                        ))
                    }
                    if let last = shown.last, !last.mine,
                       !model.suggestions.isEmpty, !model.busy, model.draft.isEmpty, !voice.listening {
                        // Replies to tap, right under the last answer; they go as soon as they're tapped.
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 8) {
                                ForEach(model.suggestions, id: \.self) { words in
                                    Button(words) { Task { await model.send(words) } }
                                        .font(.rain(15).weight(.semibold))
                                        .foregroundStyle(Theme.ink)
                                        .padding(.horizontal, 16).frame(height: 40)
                                        .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
                                        .buttonStyle(Pressable())
                                }
                            }
                        }
                        .accessibilityLabel("Suggested replies")
                        .transition(.opacity)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, top + 20)
                .padding(.bottom, bottom + 16)
                .animation(still ? nil : Theme.ease(0.42), value: model.lines.count)
            }
            .defaultScrollAnchor(.bottom)
            .scrollDismissesKeyboard(.interactively)
            .onChange(of: model.lines.count) { _, _ in
                guard let last = model.lines.last?.id else { return }
                withAnimation(still ? nil : Theme.ease(0.3)) { reader.scrollTo(last, anchor: .bottom) }
            }
        }
    }

    private var empty: some View {
        VStack(alignment: .leading, spacing: 0) {
            CurlMark(size: 56, motion: .idle)
            Text("What should \(name) do?").font(.rain(28, .heavy)).padding(.top, 20)
            Note("\(name) plans it, does the small steps, and stops for your yes before anything is sent, paid or deleted.").padding(.top, 8)
            WrapRow(spacing: 8) {
                ForEach(suggestions, id: \.self) { s in
                    Button(s) { model.typeTo(s, still: still) }
                        .buttonStyle(PillStyle(kind: .outline, height: 42))
                        .fixedSize()
                }
            }
            .padding(.top, 20)
        }
        .padding(.top, 60)
        .padding(.horizontal, 12)
        .transition(.opacity)
    }
}

private struct MineBubble: View {
    let line: ChatLine
    var shade: (bubble: Color, ink: Color, dot: Color)?
    var body: some View {
        VStack(alignment: .trailing, spacing: 6) {
            if !line.attachments.isEmpty {
                AttachedRow(list: line.attachments, onRemove: nil)
            }
            if !line.text.isEmpty { words }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    private var words: some View {
        Text(line.text)
            .font(.rain(17))
            .lineSpacing(4)
            .foregroundStyle(shade?.ink ?? Theme.ink)
            .padding(.horizontal, 18).padding(.vertical, 12)
            .background(
                shade?.bubble ?? Theme.s3,
                in: UnevenRoundedRectangle(topLeadingRadius: 24, bottomLeadingRadius: 24, bottomTrailingRadius: 8, topTrailingRadius: 24, style: .continuous)
            )
            .contextMenu { Button { UIPasteboard.general.string = line.text } label: { Label("Copy", systemImage: "doc.on.doc") } }
            .frame(maxWidth: 290, alignment: .trailing)
            .frame(maxWidth: .infinity, alignment: .trailing)
    }
}

/// The name row, then the answer. While nothing has arrived the name row
/// says what is happening, and turns into the name in the same place; the
/// bubble opens under it when the first words come. One row, start to end.
private struct ReplyView: View {
    let line: ChatLine
    let name: String
    let showName: Bool
    let status: String
    let voice: Voice
    @Environment(\.accessibilityReduceMotion) private var still

    private var waiting: Bool { line.live && line.text.isEmpty }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if showName || waiting {
                HStack(spacing: 8) {
                    CurlMark(size: 22, motion: line.live ? .thinking : .still)
                    ZStack(alignment: .leading) {
                        if waiting {
                            Text(status).transition(.opacity)
                        } else {
                            Text(name).transition(.opacity)
                        }
                    }
                    .font(.rain(15, .bold)).foregroundStyle(Theme.muted).lineLimit(1)
                }
                .padding(.leading, 6)
            }
            if !waiting {
                MarkdownText(text: line.text, tail: line.live ? " ▍" : "")
                    .padding(.horizontal, 18).padding(.vertical, 16)
                    .background(Theme.s1, in: RoundedRectangle(cornerRadius: 26, style: .continuous))
                    .frame(maxWidth: 340, alignment: .leading)
                    .contextMenu {
                        Button { UIPasteboard.general.string = line.text } label: { Label("Copy", systemImage: "doc.on.doc") }
                        if !line.live, let id = line.messageId {
                            if voice.speaking == id {
                                Button { voice.stopSpeaking() } label: { Label("Stop reading", systemImage: "stop") }
                            } else {
                                Button { voice.speak(key: id, text: line.text) } label: { Label("Read aloud", systemImage: "speaker.wave.2") }
                            }
                        }
                    }
                    .transition(still ? .opacity : .opacity.combined(with: .move(edge: .top)))
            }
            // Files Mira made in this reply: tap to open.
            if !line.live && !line.attachments.isEmpty {
                AttachedRow(list: line.attachments, onRemove: nil).padding(.leading, 4).padding(.top, 2)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .animation(still ? nil : Theme.ease(0.28), value: waiting)
    }
}

/// The floating message bar: an error line above it when something failed,
/// the text box, the mic, and one ink button that sends, or with nothing
/// typed, listens and sends what you say.
/// Where a row of the Add to chat sheet leads.
enum AddPlace { case connections, routines, skills, newChat }

struct MessageBar: View {
    @Bindable var model: ChatModel
    var name: String
    var onGo: (AddPlace) -> Void = { _ in }
    @State private var voice = Voice.shared
    @State private var explainMic = false
    @State private var before = ""
    @FocusState private var focused: Bool
    @Environment(\.accessibilityReduceMotion) private var still

    private var hasInput: Bool { !model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !model.pending.isEmpty }
    @State private var pickingPhotos = false
    @State private var photoItems: [PhotosPickerItem] = []
    @State private var pickingFiles = false
    @State private var camera = false
    @State private var adding = false

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            BrowserPill(name: name)
            if let error = model.error {
                HStack(alignment: .top, spacing: 8) {
                    Text(error).font(.rain(15)).foregroundStyle(Theme.danger).frame(maxWidth: .infinity, alignment: .leading)
                    Button { model.error = nil } label: {
                        Image(systemName: "xmark").font(.system(size: 13, weight: .bold)).frame(width: 28, height: 28)
                    }
                    .buttonStyle(Pressable())
                    .foregroundStyle(Theme.muted)
                    .accessibilityLabel("Dismiss")
                }
                .padding(.leading, 16).padding(.trailing, 8).padding(.vertical, 8)
                .background(Theme.s1, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).stroke(Theme.line, lineWidth: 1))
                .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
            if !model.pending.isEmpty || model.adding > 0 {
                // What goes with the next message, with a cross on each to take it off.
                HStack(spacing: 10) {
                    AttachedRow(list: model.pending) { model.unattach($0) }
                    if model.adding > 0 { Text("Reading…").font(.rain(14)).foregroundStyle(Theme.muted) }
                }
                .transition(.opacity)
            }
            bar
        }
        .animation(still ? nil : Theme.ease(0.28), value: model.error)
        .animation(still ? nil : Theme.ease(0.24), value: model.pending.count)
        .photosPicker(isPresented: $pickingPhotos, selection: $photoItems, maxSelectionCount: Attachments.most, matching: .images)
        .onChange(of: photoItems) { _, items in
            guard !items.isEmpty else { return }
            photoItems = []
            Task {
                var images: [UIImage] = []
                for item in items {
                    if let data = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: data) { images.append(image) }
                }
                if images.count < items.count { model.error = "Some of those photos couldn't be opened." }
                model.attach(images: images)
            }
        }
        .fileImporter(isPresented: $pickingFiles, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            if case .success(let urls) = result { model.attach(urls) }
        }
        .sheet(isPresented: $adding) {
            AddSheet(name: name, hasCamera: UIImagePickerController.isSourceTypeAvailable(.camera)) { pick in
                adding = false
                // Let the sheet go first, or the picker won't show.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                    switch pick {
                    case .camera: camera = true
                    case .photos: pickingPhotos = true
                    case .files: pickingFiles = true
                    case .go(let place): onGo(place)
                    }
                }
            }
            .presentationDetents([.height(440)])
            .presentationDragIndicator(.visible)
            .presentationCornerRadius(32)
            .presentationBackground(Theme.sheet2)
        }
        .fullScreenCover(isPresented: $camera) {
            CameraPicker { image in if let image { model.attach(images: [image]) } }
                .ignoresSafeArea()
        }
        .alert("Let \(name) hear you?", isPresented: $explainMic) {
            Button("Allow the mic") { Task { await askAndListen() } }
            Button("Not now", role: .cancel) {}
        } message: {
            Text("The mic is only on while you speak. Your iPhone turns your words into text, on the iPhone where it can, and they go into the message box for you to send.")
        }
    }

    private var bar: some View {
        HStack(alignment: .bottom, spacing: 4) {
            Button { adding = true } label: {
                Image(systemName: "plus")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(Theme.ink)
                    .frame(width: 46, height: 46)
                    .background(Theme.s1, in: Circle())
            }
            .buttonStyle(Pressable())
            .accessibilityLabel("Add to chat")
            ZStack(alignment: .leading) {
                if voice.listening && model.draft.isEmpty {
                    HStack(spacing: 10) {
                        Levels(level: voice.level)
                        Text("Listening").font(.rain(18)).foregroundStyle(Theme.muted)
                    }
                } else {
                    TextField("Message", text: Binding(get: { model.draft }, set: { model.edit($0) }), axis: .vertical)
                        .lineLimit(1...6)
                        .font(.rain(18))
                        .focused($focused)
                }
            }
            .padding(.vertical, 13)
            .padding(.leading, 4)
            .frame(maxWidth: .infinity, alignment: .leading)

            if !model.busy {
                CircleIcon(symbol: voice.listening ? "stop.fill" : "mic", label: voice.listening ? "Stop listening" : "Speak",
                           size: 46, fill: voice.listening ? Theme.s3 : Theme.s1, edge: nil) {
                    voice.listening ? voice.stopListening() : start()
                }
            }
            CircleIcon(
                symbol: model.busy ? "stop.fill" : "arrow.up",
                label: model.busy ? "Stop" : "Send",
                size: 48, fill: model.busy || hasInput ? Theme.ink : Theme.s3, edge: nil,
                tint: model.busy || hasInput ? Theme.bg : Theme.faint
            ) {
                if model.busy { model.stop() }
                else if hasInput {
                    // Send goes now, even mid-sentence; the mic stops with it.
                    if voice.listening { voice.stopListening() }
                    UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    Task { await model.sendNow() }
                }
            }
        }
        .padding(7)
        .background(Theme.s1, in: RoundedRectangle(cornerRadius: 31, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 31, style: .continuous).stroke(Theme.line, lineWidth: 1))
    }

    private func start() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        if AVAuthorization.granted { listen() } else { explainMic = true }
    }

    private func askAndListen() async {
        if await voice.allow() { listen() } else {
            model.error = "\(name) can't hear you without the mic and speech recognition. You can allow them in Settings."
        }
    }

    private func joined(_ words: String) -> String {
        [before, words].filter { !$0.isEmpty }.joined(separator: " ")
    }

    private func listen() {
        before = model.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        model.error = nil
        voice.listen(
            onWords: { words in model.typeTo(joined(words), still: still) },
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

/// Photos and files on a message: a small picture for a photo, a tile with
/// the name for a file. With `onRemove`, each has a cross to take it off.
struct AttachedRow: View {
    let list: [Attachment]
    var onRemove: ((Attachment) -> Void)?

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(list, id: \.path) { item in AttachedTile(item: item, onRemove: onRemove) }
            }
        }
        .accessibilityLabel("Attached files")
    }
}

private struct AttachedTile: View {
    let item: Attachment
    var onRemove: ((Attachment) -> Void)?
    @State private var thumb: UIImage?
    @State private var preview: URL?

    var body: some View {
        tile
            // In a sent message or a reply, a tap opens the file, with Share in the viewer.
            .onTapGesture {
                guard onRemove == nil else { return }
                let url = URL(fileURLWithPath: item.path)
                if FileManager.default.fileExists(atPath: url.path) { preview = url }
            }
            .quickLookPreview($preview)
            .accessibilityAddTraits(onRemove == nil ? .isButton : [])
            .accessibilityHint(onRemove == nil ? "Opens the file" : "")
    }

    private var tile: some View {
        ZStack(alignment: .topTrailing) {
            if item.mime.hasPrefix("image/") {
                Group {
                    if let thumb { Image(uiImage: thumb).resizable().scaledToFill() } else { Theme.s3 }
                }
                .frame(width: 72, height: 72)
                .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                .task { thumb = await Task.detached { Attachments.thumbnail(item) }.value }
                .accessibilityLabel("Photo \(item.name)")
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    Image(systemName: "doc.text").font(.system(size: 17, weight: .semibold)).foregroundStyle(Theme.ink)
                    Text(item.name).font(.rain(14, .bold)).foregroundStyle(Theme.ink).lineLimit(1)
                    Text(kind).font(.rain(13)).foregroundStyle(Theme.muted).lineLimit(1)
                }
                .padding(12)
                .frame(width: 150, height: 72, alignment: .leading)
                .background(Theme.s1, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).stroke(Theme.line, lineWidth: 1))
            }
            if let onRemove {
                Button { onRemove(item) } label: {
                    Image(systemName: "xmark").font(.system(size: 10, weight: .bold))
                        .foregroundStyle(Theme.bg)
                        .frame(width: 22, height: 22)
                        .background(Theme.ink, in: Circle())
                }
                .buttonStyle(Pressable())
                .padding(4)
                .accessibilityLabel("Remove \(item.name)")
            }
        }
    }

    private var kind: String {
        let ext = (item.name as NSString).pathExtension.uppercased()
        let read = (item.text ?? "").isEmpty ? "" : " · read"
        return (ext.isEmpty || ext.count > 5 ? "File" : ext) + read
    }
}

/// The camera, for one photo to put on the next message.
struct CameraPicker: UIViewControllerRepresentable {
    var done: (UIImage?) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let parent: CameraPicker
        init(_ parent: CameraPicker) { self.parent = parent }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            parent.done(info[.originalImage] as? UIImage)
            parent.dismiss()
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            parent.done(nil)
            parent.dismiss()
        }
    }
}

/// "Add to chat": Camera, Photos and Files as big tiles, then rows for the rest.
struct AddSheet: View {
    enum Pick { case camera, photos, files, go(AddPlace) }
    var name: String
    var hasCamera: Bool
    var onPick: (Pick) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Add to chat").font(.rain(24).weight(.heavy)).foregroundStyle(Theme.ink)
                Spacer()
                CircleIcon(symbol: "xmark", label: "Close", size: 40, fill: Theme.s1, edge: nil) { dismiss() }
            }
            .padding(.top, 18).padding(.leading, 6)
            HStack(spacing: 10) {
                if hasCamera { tile("camera", "Camera") { onPick(.camera) } }
                tile("photo.on.rectangle", "Photos") { onPick(.photos) }
                tile("paperclip", "Files") { onPick(.files) }
            }
            VStack(spacing: 0) {
                row("square.grid.2x2", "Connections", "Mail, calendar and the apps \(name) can use") { onPick(.go(.connections)) }
                Divider().overlay(Theme.line).padding(.leading, 60)
                row("clock", "Routines", "Work \(name) does on a schedule") { onPick(.go(.routines)) }
                Divider().overlay(Theme.line).padding(.leading, 60)
                row("bolt", "Skills", "Steps \(name) follows for jobs you ask for again") { onPick(.go(.skills)) }
                Divider().overlay(Theme.line).padding(.leading, 60)
                row("square.and.pencil", "New chat", "Start fresh in this space") { onPick(.go(.newChat)) }
            }
            .background(Theme.s1, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
    }

    private func tile(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 10) {
                Image(systemName: symbol).font(.system(size: 24, weight: .medium))
                Text(label).font(.rain(16).weight(.semibold))
            }
            .foregroundStyle(Theme.ink)
            .frame(maxWidth: .infinity).frame(height: 104)
            .background(Theme.s1, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        }
        .buttonStyle(Pressable())
    }

    private func row(_ symbol: String, _ title: String, _ note: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 18) {
                Image(systemName: symbol).font(.system(size: 20)).frame(width: 24)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.rain(17).weight(.semibold)).foregroundStyle(Theme.ink)
                    Text(note).font(.rain(14)).foregroundStyle(Theme.muted)
                }
                Spacer()
                Image(systemName: "chevron.right").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.faint)
            }
            .foregroundStyle(Theme.ink)
            .padding(.horizontal, 18).padding(.vertical, 14)
            .contentShape(Rectangle())
        }
        .buttonStyle(Pressable())
    }
}
