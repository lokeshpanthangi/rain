import SwiftUI
import UniformTypeIdentifiers

/// Skills: steps the assistant follows for jobs the person asks for again.
/// Write one, make one from the chat, or bring in a SKILL.md, .zip or .skill file.
struct SkillsView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    var chatId: String?
    @State private var skills: [Skill] = []
    @State private var editing: Skill?
    @State private var writing = false
    @State private var draft: SkillDraft?
    @State private var making = false
    @State private var importing = false
    @State private var error: String?

    var body: some View {
        PageScroll(top: top, bottom: bottom) {
            Note("A skill is a set of steps \(name) follows when you ask for that job. It can carry files and small scripts, which run on this iPhone only.")
            Button("Write a skill") { draft = nil; writing = true }
                .buttonStyle(PrimaryButtonStyle())
            if chatId != nil {
                Button(making ? "Making it…" : "Make one from this chat") { fromChat() }
                    .buttonStyle(QuietButtonStyle())
                    .disabled(making)
            }
            Button("Bring in a skill file") { importing = true }
                .buttonStyle(QuietButtonStyle())
            ErrorLine(text: error)
            if skills.isEmpty {
                Note("No skills yet.")
            }
            ForEach(skills, id: \.id) { skill in
                Card {
                    HStack(alignment: .top, spacing: 12) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(skill.name).font(.rain(17).weight(.bold)).foregroundStyle(Theme.ink)
                            Text(skill.description).font(.rain(15)).foregroundStyle(Theme.muted).lineLimit(3)
                            if !skill.files.isEmpty {
                                Text(skill.files.count == 1 ? "1 file" : "\(skill.files.count) files")
                                    .font(.rain(13)).foregroundStyle(Theme.muted)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        Toggle(skill.name, isOn: Binding(
                            get: { skill.enabled },
                            set: { on in act { _ = try Store.core.setSkillEnabled(id: skill.id, enabled: on) } }
                        ))
                        .labelsHidden()
                        .tint(Theme.accentDeep)
                    }
                    Button("Edit") { editing = skill }.buttonStyle(QuietButtonStyle())
                }
            }
        }
        .task { await load() }
        .sheet(isPresented: $writing) {
            SkillEditor(name: name, skill: nil, draft: draft) { Task { await load() } }
        }
        .sheet(item: Binding(get: { editing.map(SkillBox.init) }, set: { editing = $0?.skill })) { box in
            SkillEditor(name: name, skill: box.skill, draft: nil) { Task { await load() } }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item]) { result in
            guard case .success(let url) = result else { return }
            bringIn(url)
        }
    }

    private func load() async {
        if case .success(let all) = await work({ Store.core.listSkills() }) { skills = all }
    }

    private func act(_ block: @escaping @Sendable () throws -> Void) {
        Task {
            if case .failure(let e) = await work(block) { error = friendly(e) } else { error = nil }
            await load()
        }
    }

    private func fromChat() {
        guard let id = chatId else { return }
        making = true
        Task {
            let result = await work {
                try Store.core.skillFromChat(conversationId: id, choice: Models.choice(), localModel: OnDeviceModel.shared)
            }
            making = false
            switch result {
            case .success(let made?): draft = made; writing = true; error = nil
            case .success(nil): error = "There's nothing in this chat to make a skill from yet."
            case .failure(let e): error = friendly(e)
            }
        }
    }

    /// Copy the picked file in, then read it as a skill.
    private func bringIn(_ url: URL) {
        let reading = url.startAccessingSecurityScopedResource()
        defer { if reading { url.stopAccessingSecurityScopedResource() } }
        let copy = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + "-" + url.lastPathComponent)
        do {
            try FileManager.default.copyItem(at: url, to: copy)
        } catch {
            self.error = "That file couldn't be opened."
            return
        }
        let path = copy.path, fileName = url.lastPathComponent
        act {
            defer { try? FileManager.default.removeItem(atPath: path) }
            _ = try Store.core.importSkill(path: path, fileName: fileName)
        }
    }
}

private struct SkillBox: Identifiable {
    var skill: Skill
    var id: String { skill.id }
}

/// Name, when to use it, the steps, and its files.
struct SkillEditor: View {
    var name: String
    var skill: Skill?
    var draft: SkillDraft?
    var saved: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var when = ""
    @State private var steps = ""
    @State private var files: [String] = []
    @State private var id: String?
    @State private var adding = false
    @State private var doomed = false
    @State private var error: String?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Text(skill == nil ? "New skill" : "Skill").font(.rain(24).weight(.heavy)).foregroundStyle(Theme.ink)
                    Spacer()
                    CircleIcon(symbol: "xmark", label: "Close", size: 40, fill: Theme.s1, edge: nil) { dismiss() }
                }
                Field(label: "Name", text: $title)
                Field(label: "When to use it", text: $when, lines: 1...3)
                Field(label: "Steps \(name) follows", text: $steps, lines: 6...20)
                ErrorLine(text: error)
                Button("Save") { save() }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty || steps.trimmingCharacters(in: .whitespaces).isEmpty)
                if id != nil {
                    Text("Files").font(.rain(14)).foregroundStyle(Theme.muted).padding(.top, 6)
                    ForEach(files, id: \.self) { file in
                        HStack {
                            Text(file).font(.rain(15)).foregroundStyle(Theme.ink).lineLimit(1)
                            Spacer()
                            Button("Remove") { removeFile(file) }.font(.rain(14).weight(.semibold)).foregroundStyle(Theme.ink)
                        }
                    }
                    Button("Add a file") { adding = true }.buttonStyle(QuietButtonStyle())
                    Button("Delete skill", role: .destructive) { doomed = true }.buttonStyle(QuietButtonStyle())
                }
            }
            .padding(16)
        }
        .background(Theme.bg.ignoresSafeArea())
        .onAppear {
            id = skill?.id
            title = skill?.name ?? draft?.name ?? ""
            when = skill?.description ?? draft?.description ?? ""
            steps = skill?.steps ?? draft?.steps ?? ""
            files = skill?.files ?? []
        }
        .fileImporter(isPresented: $adding, allowedContentTypes: [.item]) { result in
            guard case .success(let url) = result else { return }
            addFile(url)
        }
        .alert("Delete this skill?", isPresented: $doomed) {
            Button("Cancel", role: .cancel) {}
            Button("Delete", role: .destructive) { delete() }
        } message: {
            Text("Its steps and files leave this iPhone.")
        }
    }

    private func save() {
        let (i, t, w, s) = (id, title, when, steps)
        Task {
            switch await work({ try Store.core.saveSkill(id: i, name: t, description: w, steps: s) }) {
            case .success(let made): id = made.id; files = made.files; error = nil; saved()
            case .failure(let e): error = friendly(e)
            }
        }
    }

    private func addFile(_ url: URL) {
        guard let skillId = id else { return }
        let reading = url.startAccessingSecurityScopedResource()
        defer { if reading { url.stopAccessingSecurityScopedResource() } }
        let copy = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        guard (try? FileManager.default.copyItem(at: url, to: copy)) != nil else { error = "That file couldn't be opened."; return }
        let path = copy.path, fileName = url.lastPathComponent
        Task {
            let result = await work { () throws -> Skill in
                defer { try? FileManager.default.removeItem(atPath: path) }
                return try Store.core.addSkillFile(id: skillId, path: path, name: fileName)
            }
            switch result {
            case .success(let made): files = made.files; error = nil; saved()
            case .failure(let e): error = friendly(e)
            }
        }
    }

    private func removeFile(_ file: String) {
        guard let skillId = id else { return }
        Task {
            switch await work({ try Store.core.removeSkillFile(id: skillId, name: file) }) {
            case .success(let made): files = made.files; error = nil; saved()
            case .failure(let e): error = friendly(e)
            }
        }
    }

    private func delete() {
        guard let skillId = id else { return }
        Task {
            if case .failure(let e) = await work({ try Store.core.deleteSkill(id: skillId) }) { error = friendly(e); return }
            saved()
            dismiss()
        }
    }
}
