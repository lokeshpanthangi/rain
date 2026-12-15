import AuthenticationServices
import SwiftUI

/// The filters over the list.
enum Shelf: String, CaseIterable, Identifiable {
    case all = "All"
    case connected = "Connected"
    case mail = "Mail and calendar"
    case work = "Work"
    case phone = "Phone"
    case web = "Web"
    var id: String { rawValue }
}

/// One thing RAIN can connect to: a company's app with its real logo, or a part of this iPhone.
struct Connector: Identifiable, Equatable {
    var id: String
    var name: String
    var about: String
    var shelf: Shelf
    var logos: [String] = []
    var glyph: String = "square.grid.2x2"
    var connected = false
    var connectedLine: String?
    var builtIn = false
}

private let catalogLogos = [
    "Notion": "logo-notion",
    "Linear": "logo-linear",
    "Todoist": "logo-todoist",
    "GitHub": "logo-github",
    "Zapier": "logo-zapier",
]

/// The Connections page: who's connected at the top, logos to pick from, a
/// filter row, the list with one button each, the connected ones with custom
/// connectors at the end, and search pinned at the bottom.
struct ConnectionsPage: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat

    @Environment(\.webAuthenticationSession) private var webAuth
    @Environment(\.openURL) private var openURL
    private let catalog = connectionCatalog()
    @State private var browser = Browser.shared
    @State private var links: [AppLink] = []
    @State private var added: Set<String> = []
    @State private var web = true
    @State private var calendarOn = PhoneCalendar.on
    @State private var shelf: Shelf = .all
    @State private var query = ""
    @State private var open: String?
    @State private var more = false
    @State private var custom = 0 // 0 shut, 1 manage, 2 add
    @State private var busy: String?
    @State private var note: String?
    @State private var error: String?
    @State private var token = ""
    @State private var address = ""
    @FocusState private var searching: Bool

    private static let firstRows = 6

    private var all: [Connector] {
        var out: [Connector] = links.map { link in
            Connector(
                id: "app-\(link.kind)",
                name: link.kind == .google ? "Gmail and Google Calendar" : "Outlook",
                about: link.available ? "Mail and calendar for your day brief and when you ask." : "Not set up in this build yet.",
                shelf: .mail,
                logos: link.kind == .google ? ["logo-gmail", "logo-google-calendar"] : ["logo-outlook"],
                connected: link.linked,
                connectedLine: link.linked && !link.account.isEmpty ? "Connected as \(link.account)" : nil
            )
        }
        out += catalog.map { entry in
            Connector(
                id: "mcp-\(entry.name)", name: entry.name, about: entry.detail, shelf: .work,
                logos: catalogLogos[entry.name].map { [$0] } ?? [],
                connected: !entry.url.isEmpty && added.contains(entry.url)
            )
        }
        out.append(Connector(id: "calendar", name: "Phone calendar", about: "Today's events from every calendar on this iPhone, for your day brief.", shelf: .phone, glyph: "calendar", connected: calendarOn))
        out.append(Connector(id: "web", name: "Web search", about: "Search the web and read pages. No key needed.", shelf: .web, glyph: "magnifyingglass", connected: web, builtIn: true))
        let sites = browser.sites.count
        out.append(Connector(id: "browser", name: "Browser", about: "\(name)'s own browser. Sign in once and it stays signed in.", shelf: .web, glyph: "globe",
                             connected: true, connectedLine: sites == 0 ? nil : "Signed in on \(sites) site" + (sites == 1 ? "" : "s"), builtIn: true))
        return out
    }

    var body: some View {
        let all = self.all
        let connected = all.filter { $0.connected && !$0.builtIn }
        let words = query.trimmingCharacters(in: .whitespaces).lowercased()
        let shown = all.filter { c in
            (shelf == .all || (shelf == .connected && c.connected) || c.shelf == shelf) &&
                (words.isEmpty || c.name.lowercased().contains(words) || c.about.lowercased().contains(words))
        }
        let rows = (more || !words.isEmpty || shelf != .all) ? shown : Array(shown.prefix(Self.firstRows))

        ZStack(alignment: .bottom) {
            ScrollViewReader { scroll in
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        HStack { Spacer(); ConnectedPill(connected: connected) }.padding(.horizontal, 16)
                        LogoChips(items: all.filter { !$0.builtIn }) { c in
                            shelf = .all; query = ""; more = true; open = c.id
                            withAnimation(Theme.ease(0.3)) { scroll.scrollTo(c.id, anchor: .top) }
                        }
                        shelves
                        Text(shelf == .all && words.isEmpty ? "Start here" : shelf.rawValue)
                            .font(.rain(18, .heavy)).foregroundStyle(Theme.ink)
                            .padding(.leading, 18).padding(.top, 6)
                        if rows.isEmpty {
                            Note(words.isEmpty ? "Nothing connected here yet." : "Nothing called “\(query.trimmingCharacters(in: .whitespaces))”. Add it as a custom connector below.")
                                .padding(.horizontal, 18)
                        }
                        ForEach(rows) { c in
                            VStack(alignment: .leading, spacing: 8) {
                                row(c)
                                if open == c.id { details(c).padding(.leading, 64).padding(.bottom, 6) }
                            }
                            .padding(.horizontal, 16)
                            .id(c.id)
                        }
                        if !more && shelf == .all && words.isEmpty && shown.count > Self.firstRows {
                            HStack {
                                Spacer()
                                Button("Show more") { more = true }.buttonStyle(PillStyle(kind: .soft, height: 40))
                                Spacer()
                            }
                        }
                        VStack(alignment: .leading, spacing: 6) {
                            if let note { Note(note) }
                            ErrorLine(text: error)
                            Note("Everything you connect works from this iPhone. Anything that sends, changes or deletes waits for your yes.")
                        }
                        .padding(.horizontal, 18)
                        RowGroup {
                            ForEach(connected) { c in
                                endRow(c.name, sub: c.connectedLine ?? "Connected") { Tile(c: c, size: 40) } action: { shelf = .connected; open = c.id }
                                Divider().overlay(Theme.line).padding(.leading, 18)
                            }
                            endRow("Manage connections", sub: nil) { GlyphTile(glyph: "square.grid.2x2", size: 40) } action: { custom = custom == 1 ? 0 : 1 }
                            Divider().overlay(Theme.line).padding(.leading, 18)
                            endRow("Add custom connector", sub: nil) { GlyphTile(glyph: "plus", size: 40) } action: { custom = custom == 2 ? 0 : 2 }
                        }
                        .padding(.horizontal, 16)
                        if custom != 0 {
                            ConnectionsCard(startAdding: custom == 2).id(custom).padding(.horizontal, 16)
                        }
                    }
                    .padding(.top, top + 18)
                    .padding(.bottom, bottom + 84)
                }
                .scrollDismissesKeyboard(.interactively)
            }
            searchBar.padding(.horizontal, 16).padding(.bottom, bottom + 8)
        }
        .task { await reload() }
    }

    private var shelves: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(Shelf.allCases) { s in
                    let on = s == shelf
                    Button { shelf = s; open = nil } label: {
                        Text(s.rawValue).font(.rain(16, on ? .heavy : .regular))
                            .foregroundStyle(on ? Theme.bg : Theme.ink2)
                            .padding(.horizontal, 16).frame(minHeight: 40)
                            .background(on ? Theme.ink : Color.clear, in: Capsule())
                    }
                    .buttonStyle(Pressable())
                }
            }
            .padding(.horizontal, 16)
        }
    }

    private var searchBar: some View {
        HStack(spacing: 12) {
            Image(systemName: "magnifyingglass").font(.system(size: 18, weight: .semibold)).foregroundStyle(Theme.muted)
            TextField("Search connections", text: $query)
                .font(.rain(17)).focused($searching)
                .textInputAutocapitalization(.never).autocorrectionDisabled()
                .submitLabel(.search)
                .onChange(of: query) { _, value in if !value.isEmpty { open = nil } }
            if !query.isEmpty {
                Button { query = "" } label: { Image(systemName: "xmark").foregroundStyle(Theme.muted) }
                    .accessibilityLabel("Clear search")
            }
        }
        .padding(.horizontal, 18).frame(minHeight: 54)
        .background(Theme.s2, in: Capsule())
        .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
    }

    private func row(_ c: Connector) -> some View {
        HStack(spacing: 14) {
            Tile(c: c, size: 50)
            VStack(alignment: .leading, spacing: 2) {
                Text(c.name).font(.rain(17, .heavy)).foregroundStyle(Theme.ink).lineLimit(1)
                Text(c.connectedLine ?? c.about).font(.rain(14)).foregroundStyle(Theme.muted).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
            .onTapGesture { open = open == c.id ? nil : c.id }
            if busy == c.id {
                ProgressView()
            } else if c.connected || c.builtIn {
                Button(c.builtIn ? "Open" : "Connected") { open = open == c.id ? nil : c.id }
                    .buttonStyle(PillStyle(kind: .soft, height: 38))
                    .accessibilityLabel("Manage \(c.name)")
            } else {
                Button("Connect") { connect(c) }
                    .buttonStyle(PillStyle(kind: .outline, height: 38))
                    .accessibilityLabel("Connect \(c.name)")
            }
        }
        .frame(minHeight: 72)
    }

    @ViewBuilder
    private func details(_ c: Connector) -> some View {
        if c.id.hasPrefix("app-"), let link = links.first(where: { "app-\($0.kind)" == c.id }) {
            Note("\(name) reads mail and calendar only, for your day brief and when you ask. Sign-in keys stay in this iPhone's Keychain.")
            if link.linked {
                Button("Disconnect") { unlink(link.kind) }.buttonStyle(PillStyle(kind: .danger, height: 40))
            }
        } else if c.id.hasPrefix("mcp-"), let entry = catalog.first(where: { "mcp-\($0.name)" == c.id }) {
            if c.connected {
                Note("Connected. Turn it off, sign in again or remove it under Manage connections.")
            } else {
                form(entry)
            }
        } else if c.id == "calendar" {
            Note("\(name) only reads the calendar, on this iPhone. iPhone apps can't read your texts.")
            if c.connected {
                Button("Turn off") { PhoneCalendar.turnOff(); calendarOn = false }.buttonStyle(PillStyle(kind: .outline, height: 40))
            }
        } else if c.id == "web" {
            InternetCard()
        } else if c.id == "browser" {
            BrowserCard(name: name)
        }
    }

    @ViewBuilder
    private func form(_ entry: CatalogEntry) -> some View {
        switch entry.auth {
        case .signIn:
            Note("You'll sign in on \(entry.name)'s own page.")
        case .token(let hint, let help), .address(let hint, let help):
            let isAddress: Bool = { if case .address = entry.auth { return true } else { return false } }()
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
                .buttonStyle(PillStyle(kind: .ink, height: 40))
                .disabled(isAddress ? address.trimmingCharacters(in: .whitespaces).isEmpty : token.trimmingCharacters(in: .whitespaces).isEmpty)
                if let url = URL(string: help), !help.isEmpty {
                    Button("Where to get it") { openURL(url) }.buttonStyle(PillStyle(kind: .outline, height: 40))
                }
            }
        }
    }

    private func endRow<Picture: View>(_ title: String, sub: String?, @ViewBuilder picture: () -> Picture, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                picture()
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.rain(17, .heavy)).foregroundStyle(Theme.ink)
                    if let sub { Text(sub).font(.rain(14)).foregroundStyle(Theme.muted).lineLimit(1) }
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right").font(.system(size: 14, weight: .semibold)).foregroundStyle(Theme.muted)
            }
            .padding(.horizontal, 16).padding(.vertical, 10).frame(minHeight: 64)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    // MARK: Work

    private func reload() async {
        if case .success(let list) = await work({ try Store.core.appLinks() }) { links = list }
        if case .success(let servers) = await work({ try Store.core.mcpServers() }) { added = Set(servers.map(\.url)) }
        if case .success(let value) = await work({ try Store.core.setting(key: webAccessSetting) }) { web = value != "off" }
        calendarOn = PhoneCalendar.on
        browser.loadSites()
    }

    private func connect(_ c: Connector) {
        if c.id.hasPrefix("app-"), let link = links.first(where: { "app-\($0.kind)" == c.id }) {
            if link.available { signIn(link.kind, id: c.id) }
        } else if c.id.hasPrefix("mcp-"), let entry = catalog.first(where: { "mcp-\($0.name)" == c.id }) {
            if case .signIn = entry.auth { add(entry, url: entry.url, key: nil) } else { open = c.id }
        } else if c.id == "calendar" {
            Task { calendarOn = await PhoneCalendar.turnOn(); Briefs.markStale() }
        } else {
            open = c.id
        }
    }

    private func signIn(_ kind: AppKind, id: String) {
        busy = id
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
        busy = "app-\(kind)"
        Task {
            if case .failure(let e) = await work({ try Store.core.unlinkApp(kind: kind, host: AppTools.shared) }) { error = friendly(e) }
            Briefs.markStale()
            await reload()
            busy = nil
        }
    }

    private func add(_ entry: CatalogEntry, url: String, key: String?) {
        let id = "mcp-\(entry.name)"
        busy = id
        error = nil
        let name = entry.name
        let signIn: Bool = { if case .signIn = entry.auth { return true } else { return false } }()
        Task {
            defer { busy = nil }
            switch await work({ try Store.core.addMcpServer(name: name, url: url, token: key, host: AppTools.shared) }) {
            case .success(let server):
                open = nil; token = ""; address = ""
                if signIn && server.status == .needsSignIn {
                    let sid = server.id
                    if case .success(let page) = await work({ try Store.core.startMcpSignIn(id: sid) }), let start = URL(string: page) {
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

/// "3 connected", with the first few logos stacked.
private struct ConnectedPill: View {
    var connected: [Connector]
    var body: some View {
        let stack = Array(connected.flatMap(\.logos).prefix(3))
        HStack(spacing: 8) {
            HStack(spacing: -6) {
                ForEach(Array(stack.enumerated()), id: \.offset) { _, logo in
                    Image(logo).resizable().scaledToFit().frame(width: 18, height: 18)
                        .frame(width: 28, height: 28)
                        .background(Color.white, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(Theme.line, lineWidth: 1))
                }
            }
            Text("\(connected.count) connected").font(.rain(16, .heavy)).foregroundStyle(Theme.ink)
        }
        .padding(.leading, 10).padding(.trailing, 16).padding(.vertical, 8)
        .background(Theme.s2, in: Capsule())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(connected.count) connected")
    }
}

/// Two rows of logo chips that scroll sideways; tapping one opens it in the list.
private struct LogoChips: View {
    var items: [Connector]
    var onPick: (Connector) -> Void
    var body: some View {
        let half = (items.count + 1) / 2
        VStack(alignment: .leading, spacing: 8) {
            ForEach([Array(items.prefix(half)), Array(items.dropFirst(half))], id: \.first?.id) { line in
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(line) { c in
                            Button { onPick(c) } label: {
                                HStack(spacing: 10) {
                                    Tile(c: c, size: 32)
                                    Text(c.name.components(separatedBy: " and ").first ?? c.name)
                                        .font(.rain(16)).foregroundStyle(Theme.ink).lineLimit(1)
                                }
                                .padding(.leading, 6).padding(.trailing, 16).padding(.vertical, 6)
                                .background(Theme.s1, in: Capsule())
                                .overlay(Capsule().stroke(Theme.line, lineWidth: 1))
                            }
                            .buttonStyle(Pressable())
                            .accessibilityLabel("Logo \(c.name)")
                        }
                    }
                    .padding(.horizontal, 16)
                }
            }
        }
    }
}

/// A logo on a white tile, the way app icons sit; or the phone's own glyph.
struct Tile: View {
    var c: Connector
    var size: CGFloat
    var body: some View {
        if c.logos.isEmpty {
            GlyphTile(glyph: c.glyph, size: size)
        } else {
            let shape = RoundedRectangle(cornerRadius: size * 0.28, style: .continuous)
            ZStack {
                if c.logos.count == 1 {
                    Image(c.logos[0]).resizable().scaledToFit().frame(width: size * 0.56, height: size * 0.56)
                } else {
                    Image(c.logos[0]).resizable().scaledToFit().frame(width: size * 0.46, height: size * 0.46)
                        .offset(x: -size * 0.12, y: -size * 0.1)
                    Image(c.logos[1]).resizable().scaledToFit().frame(width: size * 0.4, height: size * 0.4)
                        .offset(x: size * 0.16, y: size * 0.14)
                }
            }
            .frame(width: size, height: size)
            .background(Color.white, in: shape)
            .overlay(shape.stroke(Theme.line, lineWidth: 1))
            .accessibilityHidden(true)
        }
    }
}

struct GlyphTile: View {
    var glyph: String
    var size: CGFloat
    var body: some View {
        Image(systemName: glyph).font(.system(size: size * 0.4, weight: .semibold)).foregroundStyle(Theme.ink)
            .frame(width: size, height: size)
            .background(Theme.s2, in: RoundedRectangle(cornerRadius: size * 0.28, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// The places one brief line came from, as small marks: real logos for
/// Google Calendar and Outlook, plain glyphs for the rest.
struct SourceMarks: View {
    var sources: [String]
    var body: some View {
        if !sources.isEmpty {
            HStack(spacing: 3) {
                ForEach(Array(NSOrderedSet(array: sources).array.compactMap { $0 as? String }.prefix(4)), id: \.self) { source in
                    mark(source)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("From " + sources.joined(separator: ", "))
        }
    }

    @ViewBuilder
    private func mark(_ source: String) -> some View {
        let shape = RoundedRectangle(cornerRadius: 5, style: .continuous)
        let logo: String? = ["Google Calendar": "logo-google-calendar", "Gmail": "logo-gmail", "Outlook": "logo-outlook"][source]
        if let logo {
            Image(logo).resizable().scaledToFit().frame(width: 12, height: 12)
                .frame(width: 18, height: 18)
                .background(Color.white, in: shape)
                .overlay(shape.stroke(Theme.line, lineWidth: 1))
        } else {
            let glyph = ["Mail": "envelope", "Texts": "message", "Phone calendar": "calendar"][source] ?? "checklist"
            Image(systemName: glyph).font(.system(size: 10, weight: .semibold)).foregroundStyle(Theme.ink2)
                .frame(width: 18, height: 18)
                .background(Theme.s2, in: shape)
        }
    }
}
