import SwiftUI

/// Open models to download and run on the iPhone. A download keeps going in
/// the background; when it's checked, the assistant switches to it.
struct PhoneModelList: View {
    var name: String
    @Binding var chosen: String
    @State private var models: [PhoneModel] = []
    @State private var asking: PhoneModel?
    @State private var removing: PhoneModel?
    @State private var note: String?
    @State private var error: String?
    private var downloads: PhoneModels { PhoneModels.shared }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            GroupLabel("Download a model")
            RowGroup {
                ForEach(Array(models.enumerated()), id: \.element.id) { i, model in
                    if i > 0 { Divider().overlay(Theme.line).padding(.leading, 18) }
                    row(model)
                }
            }
            Note("These run on the iPhone: nothing you say leaves it. Bigger models answer better but take more room and memory.")
            if let note { Note(note) }
            ErrorLine(text: error)
        }
        .task(id: downloads.changed) {
            models = downloads.list()
            let saved = Models.name()
            if downloads.changed > 0 && models.contains(where: { $0.id == saved && $0.downloaded }) { chosen = saved }
        }
        .confirmationDialog(
            asking.map { "\($0.name) is \(PhoneModels.size($0.sizeMb))" } ?? "",
            isPresented: Binding(get: { asking != nil }, set: { if !$0 { asking = nil } }),
            titleVisibility: .visible
        ) {
            if let model = asking {
                Button("Wait for Wi-Fi") { start(model, cellular: false) }
                Button("Use mobile data") { start(model, cellular: true) }
                Button("Not now", role: .cancel) {}
            }
        } message: {
            Text("You're on mobile data. Wait for Wi-Fi, or download it now on mobile data?")
        }
        .confirmationDialog(
            removing.map { "Remove \($0.name)?" } ?? "",
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            titleVisibility: .visible
        ) {
            if let model = removing {
                Button("Remove", role: .destructive) {
                    error = downloads.delete(model.id)
                    if chosen == model.id { chosen = "" }
                }
                Button("Keep", role: .cancel) {}
            }
        } message: {
            if let model = removing { Text("It frees \(PhoneModels.size(model.sizeMb)). You can download it again later.") }
        }
    }

    private func start(_ model: PhoneModel, cellular: Bool) {
        error = downloads.download(model, cellular: cellular)
        if error == nil {
            note = "Downloading in the background, so you can leave RAIN. \(name) switches to \(model.name) when it's ready."
        }
    }

    private func facts(_ model: PhoneModel) -> String {
        var text = model.recommended ? "Best for this iPhone. " : ""
        text += "\(PhoneModels.size(model.sizeMb)), needs \(model.ramGb) GB of memory. \(model.about). \(model.maker), \(model.licence)."
        if !model.fits && model.runsHere { text += " This iPhone may be short of memory for it." }
        if !model.runsHere { text += " RAIN can't run it yet." }
        return text
    }

    @ViewBuilder
    private func row(_ model: PhoneModel) -> some View {
        let state = downloads.states[model.id]
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.name).font(.rain(17, .bold)).foregroundStyle(model.runsHere ? Theme.ink : Theme.muted)
                    Text(facts(model)).font(.rain(14)).foregroundStyle(Theme.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                if model.downloaded {
                    if chosen == model.id {
                        Image(systemName: "checkmark").font(.system(size: 16, weight: .bold)).foregroundStyle(Theme.ink)
                            .accessibilityLabel("Chosen")
                    }
                    Button("Remove") { removing = model }.buttonStyle(PillStyle(kind: .danger, height: 36))
                } else if case .downloading = state {
                    Button("Stop") { downloads.cancel(model.id) }.buttonStyle(PillStyle(kind: .outline, height: 36))
                } else if state == .checking {
                    Text("Checking").font(.rain(14, .bold)).foregroundStyle(Theme.muted)
                } else if !model.runsHere {
                    Text("Not yet").font(.rain(14, .bold)).foregroundStyle(Theme.muted)
                } else {
                    Button("Download") {
                        error = nil
                        if model.sizeMb >= 500 && downloads.onMobileData { asking = model } else { start(model, cellular: false) }
                    }
                    .buttonStyle(PillStyle(kind: .ink, height: 36))
                }
            }
            switch state {
            case .downloading(let percent, let wifi):
                ProgressView(value: Double(percent), total: 100).tint(Theme.ink)
                Text(wifi ? "Waiting for Wi-Fi" : "Downloading, \(percent)%").font(.rain(14)).foregroundStyle(Theme.muted)
            case .checking:
                Text("Checking the file matches the maker's").font(.rain(14)).foregroundStyle(Theme.muted)
            case .failed(let reason):
                Text(reason).font(.rain(14)).foregroundStyle(Theme.danger)
            case nil:
                EmptyView()
            }
            if let licence = model.licenceNote {
                Text(licence).font(.rain(13)).foregroundStyle(Theme.muted).fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, 18).padding(.vertical, 10).frame(minHeight: 56)
        .contentShape(Rectangle())
        .onTapGesture { if model.downloaded { chosen = model.id } }
    }
}
