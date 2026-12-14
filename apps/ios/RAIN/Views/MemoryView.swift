import SwiftUI

struct MemoryView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var notes: [MemoryNote]?
    @State private var query = ""
    @State private var draft = ""
    @State private var editing: String?
    @State private var editText = ""
    @State private var error: String?

    var body: some View {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    PageTitle("Memory")
                    Note("Notes \(name) reads before every reply. They stay on this iPhone.")
                    Card {
                        Field(label: "Something \(name) should remember", text: $draft, lines: 2...6)
                        Button("Remember it") {
                            let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
                            draft = ""
                            act { _ = try Store.core.addMemory(text: text) }
                        }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    }
                    Field(label: "Search notes", text: $query)
                    ErrorLine(text: error)
                    if let notes, notes.isEmpty {
                        Note(query.isEmpty ? "No notes yet." : "No notes match that search.")
                    }
                    ForEach(notes ?? [], id: \.id) { note in
                        Card {
                            if editing == note.id {
                                Field(label: "Note", text: $editText, lines: 2...8)
                                HStack(spacing: 8) {
                                    Button("Save") {
                                        let text = editText
                                        editing = nil
                                        act { try Store.core.updateMemory(id: note.id, text: text) }
                                    }
                                    .buttonStyle(PrimaryButtonStyle())
                                    .disabled(editText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                                    Button("Cancel") { editing = nil }.buttonStyle(QuietButtonStyle())
                                }
                            } else {
                                Text(note.text).font(.rain(17))
                                Text("Updated " + whenText(note.updatedAt)).font(.rain(12)).foregroundStyle(Theme.inkSoft)
                                HStack(spacing: 8) {
                                    Button("Edit") { editing = note.id; editText = note.text }.buttonStyle(QuietButtonStyle())
                                    Button("Forget") { act { try Store.core.deleteMemory(id: note.id) } }
                                        .buttonStyle(QuietButtonStyle(danger: true))
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, top)
                .padding(.bottom, bottom)
            }
            .scrollDismissesKeyboard(.interactively)
            .task(id: query) { await reload() }
    }

    private func reload() async {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let result = await work { q.isEmpty ? try Store.core.memoryNotes() : try Store.core.searchMemory(query: q) }
        switch result {
        case .success(let list): notes = list; error = nil
        case .failure(let e): error = friendly(e)
        }
    }

    private func act(_ block: @escaping @Sendable () throws -> Void) {
        Task {
            switch await work(block) {
            case .success: await reload()
            case .failure(let e): error = friendly(e)
            }
        }
    }
}
