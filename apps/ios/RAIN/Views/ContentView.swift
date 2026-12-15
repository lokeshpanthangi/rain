import SwiftUI

/// Setup the first time, then the home screen. The ask-first card sits on top of both.
struct ContentView: View {
    @AppStorage(Prefs.setUp) private var setUp = false
    @State private var name = "RAIN"
    @State private var asking = Asking.shared
    @State private var browser = Browser.shared
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        ZStack {
            Theme.bg.ignoresSafeArea()
            if setUp {
                Home(name: $name).transition(.opacity)
            } else {
                Onboarding(name: $name) {
                    withAnimation(still ? nil : Theme.ease(0.36)) { setUp = true }
                }
                .transition(.opacity)
            }
            if let request = asking.request {
                AskFirstCard(request: request, name: name) { asking.reply($0) }
                    .transition(.opacity)
                    .zIndex(10)
            }
        }
        .animation(still ? nil : Theme.ease(0.28), value: asking.request != nil)
        .fullScreenCover(isPresented: $browser.showing) {
            BrowserSheet(name: name)
        }
        .task {
            if case .success(let n) = await work({ try Store.core.assistantName() }) { name = n }
        }
    }
}

/// "Let a connection do this?", with Don't allow and Allow.
struct AskFirstCard: View {
    var request: ToolApproval
    var name: String
    var answer: (Bool) -> Void

    var body: some View {
        ZStack(alignment: .bottom) {
            Theme.scrim.ignoresSafeArea().onTapGesture { answer(false) }
            VStack(alignment: .leading, spacing: 14) {
                WaitsForYou()
                Text("Let \(name) do this with \(request.connection)?").font(.rain(22, .heavy)).foregroundStyle(Theme.ink)
                Text(request.action).font(.rain(17, .bold)).foregroundStyle(Theme.ink)
                ScrollView { Text(request.details).font(.rain(15)).foregroundStyle(Theme.ink2).frame(maxWidth: .infinity, alignment: .leading) }
                    .frame(maxHeight: 220)
                // Stacked, full width: both labels fit at any text size.
                VStack(spacing: 10) {
                    Button("Allow") { answer(true) }.buttonStyle(PillStyle(kind: .go, wide: true))
                    Button("Don't allow") { answer(false) }.buttonStyle(PillStyle(kind: .outline, wide: true))
                }
            }
            .padding(22)
            .background(Theme.sheet, in: RoundedRectangle(cornerRadius: 34, style: .continuous))
            .padding(10)
        }
    }
}

/// The four places on the home screen, in the order they sit left to right,
/// so a change of place can slide the right way.
private enum Screen: Int { case chat, today, tasks, routines, memory, skills, connections, bills, trips }

/// The home screen: the chat or a page between a floating top bar and the dock.
/// Both bars sit on a solid band of the background with a short fade at the
/// inner edge, so nothing scrolls visibly under a button.
struct Home: View {
    @Binding var name: String
    @State private var chat = ChatModel()
    @State private var asking = Asking.shared
    @State private var opens = Opens.shared
    @State private var browser = Browser.shared
    @State private var screen: Screen = .chat
    @State private var forward = true
    @State private var drawer = false
    /// How far a finger has dragged the open drawer to the left.
    @State private var drawerDrag: CGFloat = 0
    @State private var settings = false
    @State private var top: CGFloat = 80
    @State private var bottom: CGFloat = 140
    @Environment(\.accessibilityReduceMotion) private var still

    private var motion: Animation? { still ? nil : Theme.ease(0.36) }

    private var slide: AnyTransition {
        if still { return .opacity }
        let step: CGFloat = forward ? 36 : -36
        return .asymmetric(
            insertion: .opacity.combined(with: .offset(x: step)),
            removal: .opacity.combined(with: .offset(x: -step))
        )
    }

    var body: some View {
        ZStack(alignment: .top) {
            ZStack {
                switch screen {
                case .chat:
                    ChatPane(model: chat, name: name, top: top, bottom: bottom)
                        .id(chat.opened)
                        .transition(.opacity)
                case .today:
                    BriefView(name: name, top: top, bottom: bottom,
                              onConnections: { go(.connections) }, onTasks: { go(.tasks) },
                              onBills: { go(.bills) }, onTrips: { go(.trips) })
                        .transition(slide)
                case .tasks:
                    TasksView(name: name, top: top, bottom: bottom).transition(slide)
                case .routines:
                    RoutinesView(name: name, top: top, bottom: bottom) { id in
                        chat.open(id); go(.chat)
                    }
                    .transition(slide)
                case .memory:
                    MemoryView(name: name, top: top, bottom: bottom).transition(slide)
                case .skills:
                    SkillsView(name: name, top: top, bottom: bottom, chatId: chat.conversationId).transition(slide)
                case .connections:
                    ConnectionsPage(name: name, top: top, bottom: bottom).transition(slide)
                case .bills:
                    BillsView(name: name, top: top, bottom: bottom).transition(slide)
                case .trips:
                    TripsView(name: name, top: top, bottom: bottom).transition(slide)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .ignoresSafeArea(.container, edges: .vertical)
            .animation(motion, value: chat.opened)
            .onChange(of: chat.color, initial: true) { _, color in browser.space = color }

            topBar
            VStack { Spacer(); dock }

            if !drawer && screen == .chat {
                // A swipe in from the left edge opens the drawer.
                HStack(spacing: 0) {
                    Color.clear.frame(width: 18).contentShape(Rectangle())
                        .gesture(DragGesture(minimumDistance: 14).onEnded { value in
                            if value.translation.width > 60 && abs(value.translation.height) < 80 {
                                withAnimation(still ? nil : Theme.ease(0.38)) { drawer = true }
                            }
                        })
                    Spacer(minLength: 0)
                }
                .padding(.top, 120)
                .accessibilityHidden(true)
            }
            if drawer {
                Theme.scrim.ignoresSafeArea()
                    .opacity(1 + drawerDrag / 318)
                    .onTapGesture { closeDrawer() }
                    .gesture(drawerSwipe)
                    .accessibilityLabel("Close the side menu")
                    .accessibilityAddTraits(.isButton)
                    .transition(.opacity)
                    .zIndex(1)
                HStack(spacing: 0) {
                    SpacesDrawer(chat: chat, name: name) { pick in
                        withAnimation(still ? nil : Theme.ease(0.38)) { drawer = false }
                        switch pick {
                        case .everything: chat.open(nil)
                        case .space(let id): chat.open(id)
                        case .new: chat.startNew()
                        case .settings: settings = true; return
                        case .memory: go(.memory); return
                        case .skills: go(.skills); return
                        }
                        go(.chat)
                    }
                    .offset(x: drawerDrag)
                    .simultaneousGesture(drawerSwipe)
                    Spacer(minLength: 0)
                }
                .transition(.move(edge: .leading))
                .zIndex(2)
            }
        }
        .sheet(isPresented: $settings) {
            SettingsSheet(name: $name) {
                settings = false
                go(.connections)
            }
            .presentationDetents([.fraction(0.93)])
            .presentationCornerRadius(34)
            .presentationBackground(Theme.sheet2)
        }
        .onAppear { chat.open(nil) }
        .onChange(of: browser.handBacks) { _, _ in
            // The person handed the browser back mid-task: carry on by itself.
            Task {
                while chat.busy { try? await Task.sleep(nanoseconds: 200_000_000) }
                await chat.send("I've handed the browser back. Carry on from where you stopped.")
            }
        }
        .onChange(of: opens.files, initial: true) { _, urls in
            guard !urls.isEmpty else { return }
            opens.files = []
            drawer = false
            settings = false
            if chat.busy { chat.stop() }
            chat.startNew()
            go(.chat)
            chat.attach(urls)
        }
        .onChange(of: opens.target, initial: true) { _, target in
            guard let target else { return }
            opens.target = nil
            drawer = false
            settings = false
            if target == "brief" { go(.today) }
            else if target == "tasks" { go(.tasks) }
            else if target == "bills" { go(.bills) }
            else if target == "trips" { go(.trips) }
            else if target.hasPrefix("chat:") { chat.open(String(target.dropFirst(5))); go(.chat) }
        }
    }

    private func go(_ to: Screen) {
        guard to != screen else { return }
        forward = to.rawValue > screen.rawValue
        withAnimation(motion) { screen = to }
    }

    private var title: String {
        switch screen {
        case .chat: return chat.label
        case .today: return "Today"
        case .tasks: return "Tasks"
        case .routines: return "Routines"
        case .memory: return "Memory"
        case .skills: return "Skills"
        case .connections: return "Connections"
        case .bills: return "Bills"
        case .trips: return "Trips"
        }
    }

    // The floating top bar: menu or back, the space with what needs you, Connections and Settings.
    /// The open drawer follows a finger to the left, and closes past a third
    /// of its width or on a quick flick; otherwise it springs back.
    private var drawerSwipe: some Gesture {
        DragGesture(minimumDistance: 12)
            .onChanged { value in
                guard abs(value.translation.width) > abs(value.translation.height) else { return }
                drawerDrag = min(0, value.translation.width)
            }
            .onEnded { value in
                if drawerDrag < -318 * 0.33 || (value.predictedEndTranslation.width < -220 && drawerDrag < 0) {
                    closeDrawer()
                } else {
                    withAnimation(still ? nil : .spring(response: 0.3, dampingFraction: 0.85)) { drawerDrag = 0 }
                }
            }
    }

    private func closeDrawer() {
        withAnimation(still ? nil : Theme.ease(0.24)) {
            drawer = false
            drawerDrag = 0
        }
    }

    private var topBar: some View {
        HStack(spacing: 8) {
            if screen == .connections || screen == .memory || screen == .bills || screen == .trips {
                CircleIcon(symbol: "chevron.left", label: "Back", size: 52) {
                    go(screen == .bills || screen == .trips ? .today : .chat)
                }
                    .transition(.opacity)
            } else {
                CircleIcon(symbol: "line.3.horizontal", label: "Spaces", size: 52) {
                    withAnimation(still ? nil : Theme.ease(0.38)) { drawer = true }
                }
                .transition(.opacity)
            }
            Button {
                withAnimation(still ? nil : Theme.ease(0.38)) { drawer = true }
            } label: {
                HStack(spacing: 10) {
                    CurlMark(size: 24, motion: chat.busy ? .thinking : .still)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(title)
                            .font(.rain(16, .bold)).foregroundStyle(Theme.ink).lineLimit(1).minimumScaleFactor(0.75)
                            .contentTransition(.opacity)
                        if asking.request != nil {
                            HStack(spacing: 6) { LeafDot(size: 6); Text("1 needs you").font(.rain(13, .bold)).foregroundStyle(Theme.goInk).lineLimit(1).minimumScaleFactor(0.75) }
                                .transition(.opacity)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, 14)
                .frame(height: 52)
                .background(Theme.s1, in: Capsule())
                .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
                .contentShape(Capsule())
            }
            .buttonStyle(Pressable())
            .accessibilityLabel("\(title). Open spaces")
            HStack(spacing: 0) {
                Button { go(screen == .connections ? .chat : .connections) } label: {
                    Image(systemName: "square.grid.2x2").font(.system(size: 17, weight: .semibold)).frame(width: 46, height: 52)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Connections")
                Button { settings = true } label: {
                    Image(systemName: "person").font(.system(size: 17, weight: .semibold)).frame(width: 46, height: 52)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Settings")
            }
            .buttonStyle(Pressable())
            .foregroundStyle(Theme.ink)
            .background(Theme.s1, in: Capsule())
            .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
        }
        .animation(motion, value: screen)
        .animation(motion, value: asking.request != nil)
        .padding(.horizontal, 12)
        .padding(.top, 6)
        .padding(.bottom, 16)
        .background(alignment: .top) {
            VStack(spacing: 0) {
                Theme.bg
                LinearGradient(colors: [Theme.bg, Theme.bg.opacity(0)], startPoint: .top, endPoint: .bottom).frame(height: 16)
            }
            .ignoresSafeArea(edges: .top)
        }
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxY } action: { top = $0 }
    }

    /// The assistant is using the browser: acting now, or mid-reply with a page open.
    private var browsing: Bool { browser.working || (chat.busy && browser.active && !browser.held) }

    // The message bar, then the tab pill and the browser circle.
    private var dock: some View {
        VStack(spacing: 10) {
            if screen == .chat {
                MessageBar(model: chat, name: name) { place in
                    switch place {
                    case .connections: go(.connections)
                    case .routines: go(.routines)
                    case .skills: go(.skills)
                    case .newChat: chat.startNew()
                    }
                }
                    .transition(still ? .opacity : .move(edge: .bottom).combined(with: .opacity))
            }
            HStack(spacing: 10) {
                HStack(spacing: 2) {
                    tabButton("Chat", symbol: "bubble.left", here: screen == .chat) { go(.chat) }
                    tabButton("Today", symbol: "sun.max", here: screen == .today) { go(.today) }
                    tabButton("Tasks", symbol: "checklist", here: screen == .tasks) { go(.tasks) }
                    tabButton("Routines", symbol: "clock", here: screen == .routines) { go(.routines) }
                }
                .padding(5)
                .background(Theme.s1, in: Capsule())
                .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
                Spacer(minLength: 0)
                // The browser, for the person to use; it glows while the assistant uses it.
                Button { browser.openForPerson() } label: {
                    Text("Browser").font(.rain(15, .bold)).lineLimit(1)
                        .foregroundStyle(Theme.ink)
                        .padding(.horizontal, 18).frame(height: 62)
                        .background(Theme.s1, in: Capsule())
                        .overlay { if !browsing { Capsule().stroke(Theme.line, lineWidth: 1) } }
                        .contentShape(Capsule())
                }
                .buttonStyle(Pressable())
                .accessibilityLabel(browsing ? "Browser, in use now" : "Browser")
                .agentGlow(browsing, color: Theme.glow(chat.color), corner: 31)
            }
        }
        .animation(motion, value: screen)
        .padding(.horizontal, 12)
        .padding(.top, 18)
        .padding(.bottom, 6)
        .background(alignment: .bottom) {
            VStack(spacing: 0) {
                LinearGradient(colors: [Theme.bg.opacity(0), Theme.bg], startPoint: .top, endPoint: .bottom).frame(height: 18)
                Theme.bg
            }
            .ignoresSafeArea(edges: .bottom)
        }
        .onGeometryChange(for: CGFloat.self) { proxy in
            proxy.size.height + proxy.safeAreaInsets.bottom
        } action: { bottom = $0 }
    }

    private func tabButton(_ title: String, symbol: String, here: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            // Words only, no icons (Nani, Dec 15). The label shrinks before it cuts.
            Text(title).font(.rain(15, here ? .bold : .semibold)).lineLimit(1).minimumScaleFactor(0.7)
            .padding(.horizontal, 4).frame(maxWidth: .infinity).frame(height: 52)
            .foregroundStyle(here ? Theme.bg : Theme.ink)
            .background(here ? Theme.ink : Color.clear, in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(Pressable())
        .accessibilityAddTraits(here ? .isSelected : [])
    }
}

enum DrawerPick { case everything, space(String), new, settings, memory, skills }

/// The spaces: everything, the person's own spaces, a new one, and Settings.
struct SpacesDrawer: View {
    var chat: ChatModel
    var name: String
    var pick: (DrawerPick) -> Void
    @State private var spaces: [Conversation] = []
    @State private var doomed: Conversation?
    @State private var renaming: Conversation?
    @State private var newName = ""
    @State private var main: Conversation?

    /// Plain, then each colour; the space's own has a tick.
    @ViewBuilder private func colours(_ id: String, _ now: String?) -> some View {
        Menu("Colour", systemImage: "paintpalette") {
            Button { paint(id, nil) } label: { Label("Plain", systemImage: now == nil ? "checkmark" : "circle") }
            ForEach(Theme.spaceNames, id: \.0) { key, label in
                Button { paint(id, key) } label: { Label(label, systemImage: now == key ? "checkmark" : "circle.fill") }
            }
        }
    }

    private func paint(_ id: String, _ color: String?) {
        if chat.conversationId == id { chat.paint(color) }
        else { Task { _ = await work { try Store.core.setConversationColor(id: id, color: color) } } }
        Task { try? await Task.sleep(for: .milliseconds(150)); await load() }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                CurlMark(size: 30, motion: .idle)
                Wordmark(size: 22)
            }
            .padding(.horizontal, 10).padding(.bottom, 14)
            row("Everything", symbol: "bubble.left.and.bubble.right", here: chat.space == nil) { pick(.everything) }
                .contextMenu {
                    if let main = main { colours(main.id, main.color) }
                }
            Text("Spaces").font(.rain(14)).foregroundStyle(Theme.muted).padding(.leading, 14).padding(.top, 14)
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(spaces, id: \.id) { space in
                        row(space.title.isEmpty ? "Untitled" : space.title, symbol: "number", here: chat.space == space.id) { pick(.space(space.id)) }
                            .contextMenu {
                                Button("Rename", systemImage: "pencil") { newName = space.title; renaming = space }
                                colours(space.id, space.color)
                                Button("Delete space", systemImage: "trash", role: .destructive) { doomed = space }
                            }
                    }
                    if spaces.isEmpty { Note("Spaces keep one subject together. \(name) remembers across all of them.").padding(.horizontal, 14) }
                }
            }
            row("New space", symbol: "plus", here: chat.space == "") { pick(.new) }
            Divider().overlay(Theme.line).padding(.vertical, 6)
            HStack(spacing: 8) {
                drawerPill("Memory", symbol: "note.text") { pick(.memory) }
                drawerPill("Skills", symbol: "bolt") { pick(.skills) }
            }
            .padding(.horizontal, 4).padding(.bottom, 4)
            row("Settings", symbol: "gearshape", here: false) { pick(.settings) }
        }
        .padding(.horizontal, 10).padding(.top, 18).padding(.bottom, 10)
        .frame(width: 318)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.drawer.ignoresSafeArea())
        .task { await load() }
        .alert("Rename space", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Name", text: $newName)
            Button("Cancel", role: .cancel) { renaming = nil }
            Button("Save") {
                let fresh = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                guard let id = renaming?.id, !fresh.isEmpty else { renaming = nil; return }
                renaming = nil
                Task {
                    _ = await work { try Store.core.renameConversation(id: id, title: fresh) }
                    await load()
                }
            }
        }
        .alert("Delete this space?", isPresented: Binding(get: { doomed != nil }, set: { if !$0 { doomed = nil } })) {
            Button("Cancel", role: .cancel) { doomed = nil }
            Button("Delete", role: .destructive) {
                guard let id = doomed?.id else { return }
                doomed = nil
                Task {
                    _ = await work { try Store.core.deleteConversation(id: id) }
                    if chat.space == id { chat.open(nil) }
                    await load()
                }
            }
        } message: {
            Text("Its messages are removed from this iPhone. Memory notes stay.")
        }
    }

    private func load() async {
        let mainId = UserDefaults.standard.string(forKey: Prefs.mainChat)
        if case .success(let all) = await work({ try Store.core.listConversations() }) {
            spaces = all.filter { $0.id != mainId }
            main = all.first { $0.id == mainId }
        }
    }

    private func drawerPill(_ title: String, symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Label(title, systemImage: symbol)
                .font(.rain(15).weight(.semibold))
                .foregroundStyle(Theme.ink)
                .frame(maxWidth: .infinity).frame(height: 44)
                .overlay(Capsule().stroke(Theme.line2, lineWidth: 1))
                .contentShape(Capsule())
        }
        .buttonStyle(Pressable())
    }

    private func row(_ title: String, symbol: String, here: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.system(size: 16, weight: .semibold)).frame(width: 22)
                Text(title).font(.rain(17, here ? .bold : .regular)).lineLimit(1)
                Spacer(minLength: 0)
            }
            .foregroundStyle(Theme.ink)
            .padding(.horizontal, 14).frame(height: 48)
            .background(here ? Theme.s2 : Color.clear, in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(Pressable())
    }
}

/// First run: welcome, then name, brain, voice, what the iPhone allows, and
/// apps to connect. Every step can be skipped. Permissions are asked for
/// here, once, so the assistant doesn't stop to ask later.
/// The welcome fits one screen with no scrolling; the later steps keep their
/// main button pinned at the bottom.
struct Onboarding: View {
    @Binding var name: String
    var done: () -> Void
    @State private var step = 0
    @State private var draft = ""
    @State private var error: String?
    @State private var setup = SetupAsks()
    @AppStorage(Prefs.readAloud) private var readAloud = false
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        VStack(spacing: 0) {
            if step == 0 {
                welcome.transition(.opacity)
            } else {
                HStack(spacing: 10) {
                    CircleIcon(symbol: "chevron.left", label: "Back", size: 46) { move(step - 1) }
                    HStack(spacing: 6) {
                        ForEach(1...Self.steps, id: \.self) { i in
                            Capsule().fill(i <= step ? Theme.ink : Theme.line2).frame(height: 4)
                        }
                    }
                    Button("Skip") { move(step + 1) }.buttonStyle(PillStyle(kind: .soft, height: 42))
                }
                .padding(.horizontal, 16).padding(.top, 8)
                if step == Self.steps {
                    // The Connections page scrolls on its own.
                    VStack(alignment: .leading, spacing: 10) {
                        Text("Connect your apps").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
                        Note("Mail and calendar make \(name)'s day brief useful. You can add more later in Connections.")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 22).padding(.top, 18)
                    ConnectionsPage(name: name, top: 0, bottom: 0)
                        .transition(.opacity)
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 16) {
                            switch step {
                            case 1: nameStep
                            case 2: brainStep
                            case 3: voiceStep
                            default: permissionsStep
                            }
                        }
                        .padding(22)
                        .id(step)
                        .transition(.asymmetric(insertion: .move(edge: .trailing).combined(with: .opacity), removal: .opacity))
                    }
                    .scrollDismissesKeyboard(.interactively)
                }
                if step != 2 {
                    bottomButton
                        .padding(.horizontal, 22).padding(.top, 8).padding(.bottom, 12)
                }
            }
        }
        .background(Theme.bg.ignoresSafeArea())
        .animation(still ? nil : Theme.ease(0.36), value: step)
        .onAppear { draft = name }
    }

    /// Name, brain, voice, permissions, apps.
    static let steps = 5

    private func move(_ to: Int) {
        if to > Self.steps { done(); return }
        step = max(0, to)
    }

    private var welcome: some View {
        GeometryReader { geo in
            let short = geo.size.height < 640
            let tiny = geo.size.height < 560
            VStack(spacing: short ? 12 : 16) {
                Spacer(minLength: 8)
                CurlMark(size: tiny ? 56 : (short ? 68 : 84), motion: .idle)
                Wordmark(size: short ? 40 : 48)
                Text("A personal assistant that lives on this iPhone.")
                    .font(.rain(short ? 16 : 18)).foregroundStyle(Theme.ink2)
                    .multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
                VStack(spacing: 8) {
                    promise("lock", "Stays on this iPhone", "Chats, memory and routines live here.", tiny: tiny)
                    promise("hand.raised", "Waits for your yes", "Before anything is sent, paid or deleted.", tiny: tiny)
                    promise("key", "Your pick of model", "The one on your phone, or your own key.", tiny: tiny)
                }
                .padding(.top, 4)
                Spacer(minLength: 8)
                Button("Set up RAIN") { move(1) }.buttonStyle(PillStyle(kind: .ink, wide: true))
                Text("1.0.0 Beta").font(.rain(13, .bold)).foregroundStyle(Theme.muted)
            }
            .padding(.horizontal, 22).padding(.bottom, 12)
            .frame(width: geo.size.width)
            .frame(minHeight: geo.size.height)
            // Fits on one screen; with very large text it scrolls rather than cutting off "Beta".
            .scrollWrap()
        }
    }

    private func promise(_ symbol: String, _ title: String, _ sub: String, tiny: Bool) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).font(.system(size: 16, weight: .semibold))
                .frame(width: 36, height: 36).background(Theme.s3, in: Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.rain(16, .bold)).foregroundStyle(Theme.ink)
                if !tiny { Text(sub).font(.rain(13)).foregroundStyle(Theme.muted) }
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 14).padding(.vertical, tiny ? 8 : 12)
        .background(Theme.s1, in: RoundedRectangle(cornerRadius: 20, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).stroke(Theme.line, lineWidth: 1))
        .foregroundStyle(Theme.ink)
    }

    @ViewBuilder private var bottomButton: some View {
        if step == 1 {
            Button("Continue", action: saveName).buttonStyle(PillStyle(kind: .ink, wide: true))
        } else if step == 4 && !setup.done {
            Button("Allow all") { Task { await setup.allowAll(name: name) } }.buttonStyle(PillStyle(kind: .ink, wide: true))
        } else if step < Self.steps {
            Button("Continue") { move(step + 1) }.buttonStyle(PillStyle(kind: .ink, wide: true))
        } else {
            Button("Start with \(name)") { done() }.buttonStyle(PillStyle(kind: .ink, wide: true))
        }
    }

    private func saveName() {
        let typed = draft.trimmingCharacters(in: .whitespaces).isEmpty ? "RAIN" : draft
        Task {
            switch await work({ try Store.core.setAssistantName(name: typed) }) {
            case .success(let saved): name = saved; draft = saved; error = nil; move(2)
            case .failure(let e): error = friendly(e)
            }
        }
    }

    private var nameStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("What would you like to call your assistant?").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
            Note("You can change it later in Settings.")
            Field(label: "RAIN", text: $draft)
            WrapRow(spacing: 8) {
                ForEach(["RAIN", "Juno", "Atlas", "Mira"], id: \.self) { option in
                    Button(option) { draft = option }
                        .buttonStyle(PillStyle(kind: draft == option ? .ink : .outline, height: 40))
                        .fixedSize()
                }
            }
            ErrorLine(text: error)
        }
    }

    private var brainStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Pick a brain for \(name)").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
            Note("Use the model on this iPhone, or your own key for Claude, OpenAI, or a server of your own. You can change it any time in Settings.")
            BrainSettings(name: name, actionLabel: "Continue") { move(3) }
        }
    }

    private var voiceStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Should \(name) speak?").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
            Note("You can talk with the mic in the message bar. Replies can be read aloud with your iPhone's own voice.")
            RowGroup { InkToggle(title: "Read replies aloud", sub: "You can change this in Settings.", on: $readAloud) }
        }
    }

    private var permissionsStep: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("What \(name) can use on this iPhone").font(.rain(28, .heavy)).foregroundStyle(Theme.ink)
            PermissionsList(setup: setup, name: name)
        }
    }
}

/// Lays its children out in rows, wrapping to a new row when one is full.
struct WrapRow: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, rowHeight: CGFloat = 0, widest: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.unspecified)
            if x > 0 && x + size.width > width {
                y += rowHeight + spacing
                x = 0
                rowHeight = 0
            }
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
            widest = max(widest, x - spacing)
        }
        return CGSize(width: min(widest, width), height: y + rowHeight)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, rowHeight: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.unspecified)
            if x > bounds.minX && x + size.width > bounds.maxX {
                y += rowHeight + spacing
                x = bounds.minX
                rowHeight = 0
            }
            view.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            rowHeight = max(rowHeight, size.height)
        }
    }
}


private extension View {
    /// Wraps a full-height page in a scroll view that only bounces when the page is taller than the screen.
    func scrollWrap() -> some View {
        ScrollView(.vertical, showsIndicators: false) { self }
            .scrollBounceBehavior(.basedOnSize)
    }
}
