import SwiftUI

struct ChatsView: View {
    @State private var chats: [Conversation]?
    @State private var path: [String] = []
    @State private var error: String?

    var body: some View {
        NavigationStack(path: $path) {
            List {
                if let error { ErrorLine(text: error).listRowBackground(Theme.mist) }
                if let chats, chats.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("No chats on this iPhone yet").font(.rain(19, .medium))
                        Note("Start one and RAIN keeps it on this iPhone. Nothing leaves it unless you pick a cloud model in Settings.")
                    }
                    .listRowBackground(Theme.mist)
                }
                ForEach(chats ?? [], id: \.id) { chat in
                    NavigationLink(value: chat.id) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(chat.title).font(.rain(17, .medium)).lineLimit(1)
                            if let preview = chat.preview {
                                Text(preview).font(.rain(15)).foregroundStyle(Theme.inkSoft).lineLimit(1)
                            }
                            Text(whenText(chat.updatedAt)).font(.rain(12)).foregroundStyle(Theme.inkSoft)
                        }
                        .padding(.vertical, 4)
                    }
                    .listRowBackground(Theme.paper)
                }
            }
            .listStyle(.plain)
            .mistGround()
            .toolbar {
                ToolbarItem(placement: .principal) { Wordmark() }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("New chat") { Task { await newChat() } }.font(.rain(16, .medium))
                }
            }
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: String.self) { id in ChatView(conversationId: id) }
            .task(id: path.count) { if path.isEmpty { await reload() } }
        }
    }

    private func reload() async {
        switch await work({ try Store.core.listConversations() }) {
        case .success(let list): chats = list; error = nil
        case .failure(let e): error = friendly(e)
        }
    }

    private func newChat() async {
        switch await work({ try Store.core.createConversation() }) {
        case .success(let chat): path.append(chat.id)
        case .failure(let e): error = friendly(e)
        }
    }
}
