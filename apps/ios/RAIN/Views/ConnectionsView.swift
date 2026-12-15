import AuthenticationServices
import SwiftUI

/// Web search and page reading, and the Brave key for models without a search.
struct InternetCard: View {
    @State private var on = true
    @State private var hasKey = false
    @State private var key = ""

    var body: some View {
        Card {
            Text("Internet").font(.rain(17, .medium))
            Toggle("Search the web and read pages", isOn: Binding(
                get: { on },
                set: { value in
                    on = value
                    Task { _ = await work { try Store.core.setSetting(key: webAccessSetting, value: value ? "on" : "off") } }
                }
            ))
            .tint(Theme.ink)
            Note("Search works with no key: other models search through this iPhone's browser, and Claude uses Anthropic's own search. A Brave Search key is optional and makes search faster.")
            if on {
                SecureField(hasKey ? "Brave key saved. Type a new one to replace it" : "Brave Search key (optional)", text: $key)
                    .font(.rain(17))
                    .padding(12)
                    .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
                    .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(Theme.line, lineWidth: 1))
                HStack(spacing: 8) {
                    if !key.isEmpty {
                        Button("Save key") {
                            Keys.put(AppTools.searchKey, key)
                            key = ""
                            hasKey = true
                        }
                        .buttonStyle(QuietButtonStyle())
                    }
                    if hasKey {
                        Button("Remove key") {
                            Keys.put(AppTools.searchKey, nil)
                            hasKey = false
                        }
                        .buttonStyle(QuietButtonStyle(danger: true))
                    }
                }
            }
        }
        .task {
            if case .success(let value) = await work({ try Store.core.setting(key: webAccessSetting) }) { on = value != "off" }
            hasKey = Keys.has(AppTools.searchKey)
        }
    }
}

/// Remote MCP servers: add, sign in, turn on or off, remove.
struct ConnectionsCard: View {
    @Environment(\.webAuthenticationSession) private var webAuth
    @State private var servers: [McpServer] = []
    @State private var adding = false
    @State private var name = ""
    @State private var url = ""
    @State private var token = ""
    @State private var busy: String?
    @State private var note: String?
    @State private var error: String?

    init(startAdding: Bool = false) {
        _adding = State(initialValue: startAdding)
    }

    var body: some View {
        Card {
            Text("Your connections").font(.rain(17, .medium))
            Note("Connect services that offer an MCP server, like your notes or task list. RAIN talks to them straight from this iPhone.")
            if let note { Text(note).foregroundStyle(Theme.ok) }

            ForEach(servers, id: \.id) { server in
                Divider().overlay(Theme.line)
                VStack(alignment: .leading, spacing: 8) {
                    Text(server.name).font(.rain(17, .medium))
                    Note(statusText(server))
                    Toggle("On", isOn: Binding(
                        get: { server.enabled },
                        set: { on in act(server.id) { try Store.core.setMcpServer(id: server.id, enabled: on, askFirst: server.askFirst) } }
                    ))
                    .tint(Theme.ink)
                    Toggle("Ask before actions", isOn: Binding(
                        get: { server.askFirst },
                        set: { ask in act(server.id) { try Store.core.setMcpServer(id: server.id, enabled: server.enabled, askFirst: ask) } }
                    ))
                    .tint(Theme.ink)
                    HStack(spacing: 8) {
                        if busy == server.id {
                            Note("Working…")
                        } else {
                            if server.status == .needsSignIn {
                                Button("Sign in") { signIn(server) }.buttonStyle(PrimaryButtonStyle())
                            }
                            Button("Check") {
                                let id = server.id
                                act(id) { _ = try Store.core.checkMcpServer(id: id, host: AppTools.shared) }
                            }
                            .buttonStyle(QuietButtonStyle())
                            Button("Remove") {
                                let id = server.id
                                act(id) { try Store.core.removeMcpServer(id: id, host: AppTools.shared) }
                            }
                            .buttonStyle(QuietButtonStyle(danger: true))
                        }
                    }
                }
            }

            Divider().overlay(Theme.line)
            if adding {
                Field(label: "Name, like Notes", text: $name)
                Field(label: "Server address, https://…/mcp", text: $url)
                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                SecureField("Token (only if the service gave you one)", text: $token)
                    .font(.rain(17))
                    .padding(12)
                    .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
                    .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(Theme.line, lineWidth: 1))
                Note("Tokens go in this iPhone's Keychain, never with your chats.")
                HStack(spacing: 8) {
                    if busy == "add" {
                        Note("Connecting…")
                    } else {
                        Button("Connect", action: add)
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || url.trimmingCharacters(in: .whitespaces).isEmpty)
                        Button("Cancel") { adding = false }.buttonStyle(QuietButtonStyle())
                    }
                }
            } else {
                Button("Add a connection") { adding = true }.buttonStyle(QuietButtonStyle())
            }
            ErrorLine(text: error)
        }
        .task { await reload() }
    }

    private func reload() async {
        switch await work({ try Store.core.mcpServers() }) {
        case .success(let list): servers = list
        case .failure(let e): error = friendly(e)
        }
    }

    private func act(_ label: String, _ block: @escaping @Sendable () throws -> Void) {
        busy = label
        error = nil
        Task {
            if case .failure(let e) = await work(block) { error = friendly(e) }
            await reload()
            busy = nil
        }
    }

    private func add() {
        let n = name, u = url, t = token.isEmpty ? nil : token
        busy = "add"
        error = nil
        Task {
            switch await work({ try Store.core.addMcpServer(name: n, url: u, token: t, host: AppTools.shared) }) {
            case .success: name = ""; url = ""; token = ""; adding = false
            case .failure(let e): error = friendly(e)
            }
            await reload()
            busy = nil
        }
    }

    private func signIn(_ server: McpServer) {
        let id = server.id
        busy = id
        error = nil
        note = nil
        Task {
            defer { busy = nil }
            guard case .success(let page) = await work({ try Store.core.startMcpSignIn(id: id) }) else {
                error = "Couldn't start the sign-in. Try Check first."
                return
            }
            guard let start = URL(string: page) else { return }
            do {
                let back = try await webAuth.authenticate(using: start, callbackURLScheme: "in.saneai.rain")
                let callback = back.absoluteString
                switch await work({ try Store.core.finishMcpSignIn(callbackUrl: callback, host: AppTools.shared) }) {
                case .success(let done): note = "Signed in to \(done.name)."
                case .failure(let e): error = friendly(e)
                }
            } catch {
                // Closing the sign-in page is a choice, not an error.
                if (error as? ASWebAuthenticationSessionError)?.code != .canceledLogin {
                    self.error = "The sign-in didn't finish. Try again."
                }
            }
            await reload()
        }
    }

    private func statusText(_ server: McpServer) -> String {
        switch server.status {
        case .ready:
            if server.tools.isEmpty { return "Connected. It offers no tools." }
            let shown = server.tools.prefix(6).joined(separator: ", ")
            return "Connected. \(server.tools.count) tools: " + shown + (server.tools.count > 6 ? ", …" : "")
        case .needsSignIn: return "Needs you to sign in."
        case .failed(let reason): return "Couldn't connect: " + reason
        case .notChecked: return "Not checked yet."
        }
    }
}

/// The assistant's own browser: the sites it stays signed in to, and a way to sign out of each.
struct BrowserCard: View {
    var name: String
    @State private var browser = Browser.shared
    @State private var cleared = false

    var body: some View {
        Card {
            Text("\(name)'s browser").font(.rain(17, .medium))
            Note(cleared
                ? "Cleared. Sites have forgotten you here."
                : "A real browser on this iPhone, apart from Safari. Sign in once and it stays signed in. \(name) asks before anything that books, pays, sends, posts or signs up, and never types passwords or cards.")
            ForEach(browser.sites, id: \.self) { site in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(site).font(.rain(15, .medium)).foregroundStyle(Theme.ink)
                        Text("Remembers you here.").font(.rain(13)).foregroundStyle(Theme.muted)
                    }
                    Spacer()
                    Button("Sign out") { browser.forget(site) }
                        .buttonStyle(QuietButtonStyle())
                }
            }
            Button("Clear all") {
                browser.clear()
                cleared = true
            }
            .buttonStyle(QuietButtonStyle())
        }
        .onAppear { browser.loadSites() }
    }
}

/// Google and Microsoft: one sign-in each brings in mail and calendar.
struct MailAndCalendar: View {
    var name: String
    @Environment(\.webAuthenticationSession) private var webAuth
    @State private var links: [AppLink] = []
    @State private var busy: AppKind?
    @State private var note: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            RowGroup {
                ForEach(Array(links.enumerated()), id: \.offset) { i, link in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    HStack(spacing: 14) {
                        Image(systemName: link.kind == .google ? "envelope" : "calendar").font(.system(size: 18, weight: .semibold))
                        VStack(alignment: .leading, spacing: 2) {
                            Text(link.name).font(.rain(17, .bold))
                            Text(sub(link)).font(.rain(14)).foregroundStyle(Theme.muted)
                        }
                        Spacer(minLength: 8)
                        if busy == link.kind {
                            ProgressView()
                        } else if link.linked {
                            Button("Disconnect") { unlink(link.kind) }.buttonStyle(PillStyle(kind: .outline, height: 38))
                        } else if link.available {
                            Button("Connect") { connect(link.kind) }.buttonStyle(PillStyle(kind: .ink, height: 38))
                        }
                    }
                    .padding(.horizontal, 18).padding(.vertical, 12).frame(minHeight: 62)
                }
            }
            if let note { Note(note).padding(.leading, 18) }
            ErrorLine(text: error)
            Note("\(name) reads mail and calendar only, for your day brief and when you ask. Sign-in keys stay in this iPhone's Keychain.")
                .padding(.leading, 18)
        }
        .task { await reload() }
    }

    private func sub(_ link: AppLink) -> String {
        if link.linked { return link.account.isEmpty ? "Connected" : "Connected as \(link.account)" }
        if !link.available { return "Not set up in this build yet" }
        return link.detail
    }

    private func reload() async {
        if case .success(let list) = await work({ try Store.core.appLinks() }) { links = list }
    }

    private func connect(_ kind: AppKind) {
        busy = kind
        error = nil
        note = nil
        Task {
            defer { busy = nil }
            guard case .success(let page) = await work({ try Store.core.startAppSignIn(kind: kind) }),
                  let start = URL(string: page) else {
                error = "Couldn't start the sign-in."
                return
            }
            let scheme = kind == .google ? googleRedirectScheme() : "in.saneai.rain"
            do {
                let back = try await webAuth.authenticate(using: start, callbackURLScheme: scheme)
                let callback = back.absoluteString
                switch await work({ try Store.core.finishAppSignIn(callbackUrl: callback, host: AppTools.shared) }) {
                case .success(let link):
                    note = link.account.isEmpty ? "Connected \(link.name)." : "Connected \(link.name) as \(link.account)."
                    Briefs.markStale()
                case .failure(let e): error = friendly(e)
                }
            } catch {
                // Closing the sign-in page is a no, not an error.
            }
            await reload()
        }
    }

    private func unlink(_ kind: AppKind) {
        busy = kind
        Task {
            if case .failure(let e) = await work({ try Store.core.unlinkApp(kind: kind, host: AppTools.shared) }) { error = friendly(e) }
            Briefs.markStale()
            await reload()
            busy = nil
        }
    }
}

/// This iPhone's own calendar, read for the day brief once turned on.
struct PhoneCalendarRow: View {
    var name: String
    @State private var on = PhoneCalendar.on

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            RowGroup {
                InkToggle(title: "Phone calendar",
                          sub: "Today's events from every calendar on this iPhone go into your day brief.",
                          on: Binding(get: { on }, set: { want in
                              if want {
                                  Task { on = await PhoneCalendar.turnOn(); Briefs.markStale() }
                              } else {
                                  PhoneCalendar.turnOff()
                                  on = false
                              }
                          }))
            }
            Note("\(name) only reads it, and only on this iPhone. iPhone apps can't read your texts.").padding(.leading, 18)
        }
    }
}

/// Ready-made apps: one tap to add, then sign in or paste a key.
struct AppCatalog: View {
    @Environment(\.webAuthenticationSession) private var webAuth
    @Environment(\.openURL) private var openURL
    private let catalog = connectionCatalog()
    @State private var added: Set<String> = []
    @State private var open: String?
    @State private var token = ""
    @State private var address = ""
    @State private var busy: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            RowGroup {
                ForEach(Array(catalog.enumerated()), id: \.offset) { i, entry in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    row(entry)
                }
            }
            ErrorLine(text: error)
        }
        .task { await reload() }
    }

    @ViewBuilder
    private func row(_ entry: CatalogEntry) -> some View {
        let isAdded = !entry.url.isEmpty && added.contains(entry.url)
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 14) {
                Image(systemName: "square.grid.2x2").font(.system(size: 18, weight: .semibold))
                VStack(alignment: .leading, spacing: 2) {
                    Text(entry.name).font(.rain(17, .bold))
                    Text(isAdded ? "Added. Manage it under Connections below." : entry.detail).font(.rain(14)).foregroundStyle(Theme.muted)
                }
                Spacer(minLength: 8)
                if isAdded {
                    Image(systemName: "checkmark").font(.system(size: 17, weight: .bold))
                } else if busy == entry.name {
                    ProgressView()
                } else {
                    Button("Add") {
                        if case .signIn = entry.auth { add(entry, url: entry.url, key: nil) }
                        else { open = open == entry.name ? nil : entry.name }
                    }
                    .buttonStyle(PillStyle(kind: .outline, height: 38))
                }
            }
            if open == entry.name { form(entry) }
        }
        .padding(.horizontal, 18).padding(.vertical, 12).frame(minHeight: 62)
    }

    @ViewBuilder
    private func form(_ entry: CatalogEntry) -> some View {
        let (hint, help, isAddress): (String, String, Bool) = {
            switch entry.auth {
            case .token(let hint, let help): return (hint, help, false)
            case .address(let hint, let help): return (hint, help, true)
            case .signIn: return ("", "", false)
            }
        }()
        Note(hint)
        if isAddress {
            Field(label: "Server address", text: $address)
                .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
        } else {
            SecureField("Key", text: $token)
                .font(.rain(17))
                .padding(.horizontal, 18).padding(.vertical, 14)
                .background(Theme.field, in: RoundedRectangle(cornerRadius: 28, style: .continuous))
        }
        HStack(spacing: 8) {
            Button("Connect") {
                if isAddress { add(entry, url: address.trimmingCharacters(in: .whitespaces), key: nil) }
                else { add(entry, url: entry.url, key: token.trimmingCharacters(in: .whitespaces)) }
            }
            .buttonStyle(PrimaryButtonStyle())
            .disabled(isAddress ? address.trimmingCharacters(in: .whitespaces).isEmpty : token.trimmingCharacters(in: .whitespaces).isEmpty)
            if let url = URL(string: help), !help.isEmpty {
                Button("Where to get it") { openURL(url) }.buttonStyle(QuietButtonStyle())
            }
        }
    }

    private func reload() async {
        if case .success(let servers) = await work({ try Store.core.mcpServers() }) { added = Set(servers.map(\.url)) }
    }

    private func add(_ entry: CatalogEntry, url: String, key: String?) {
        busy = entry.name
        error = nil
        let name = entry.name
        let signIn: Bool = { if case .signIn = entry.auth { return true } else { return false } }()
        Task {
            defer { busy = nil }
            switch await work({ try Store.core.addMcpServer(name: name, url: url, token: key, host: AppTools.shared) }) {
            case .success(let server):
                open = nil; token = ""; address = ""
                if signIn && server.status == .needsSignIn {
                    let id = server.id
                    if case .success(let page) = await work({ try Store.core.startMcpSignIn(id: id) }), let start = URL(string: page) {
                        if let back = try? await webAuth.authenticate(using: start, callbackURLScheme: "in.saneai.rain") {
                            let callback = back.absoluteString
                            if case .failure(let e) = await work({ try Store.core.finishMcpSignIn(callbackUrl: callback, host: AppTools.shared) }) {
                                error = friendly(e)
                            }
                        }
                    }
                }
            case .failure(let e): error = friendly(e)
            }
            await reload()
        }
    }
}

/// A page under the floating bars. The top bar already names the page, so
/// pages start with their content, with a little air below the bar.
struct PageScroll<Content: View>: View {
    var top: CGFloat
    var bottom: CGFloat
    @ViewBuilder var content: Content
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) { content }
                .padding(.horizontal, 16)
                // Clear of the top bar and its fade, so the first line never sits under it.
                .padding(.top, top + 22)
                .padding(.bottom, bottom + 24)
        }
        .scrollDismissesKeyboard(.interactively)
    }
}
