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
            Note("Claude searches with Anthropic's own search. Other models read pages from this iPhone, and search when you add a Brave Search key.")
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

    var body: some View {
        Card {
            Text("Connections").font(.rain(17, .medium))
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

/// The Connections page: services RAIN can reach, and the internet.
struct ConnectionsPage: View {
    var top: CGFloat
    var bottom: CGFloat
    var body: some View {
        PageScroll(top: top, bottom: bottom) {
                Note("Services you add here work from this iPhone. Anything that sends, changes or deletes waits for your yes.")
                ConnectionsCard()
                InternetCard()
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
                .padding(.top, top + 12)
                .padding(.bottom, bottom + 24)
        }
        .scrollDismissesKeyboard(.interactively)
    }
}
