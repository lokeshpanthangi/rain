import SwiftUI

/// Bills, renewals and dues coming up, soonest first, from mail and payments
/// that repeat. Ticking one paid stops its heads-ups. Nothing here pays: Open
/// only opens the biller's own page.
struct BillsView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var radar: DuesRadar?
    @State private var error: String?

    var body: some View {
        PageScroll(top: top, bottom: bottom) {
            ErrorLine(text: error)
            if let r = radar {
                let open = r.items.filter { !$0.paid }
                let done = r.items.filter { $0.paid }
                let month = open.filter { (0...30).contains($0.daysLeft) }.compactMap(\.amount).reduce(0, +)
                Card {
                    Text("Coming up").font(.rain(14, .bold)).foregroundStyle(Theme.muted)
                    if open.isEmpty {
                        Text("Nothing due").font(.rain(30, .heavy))
                        Note("\(name) looks again each time you open this page.")
                    } else {
                        Text(month > 0 ? rupees(month) : "\(open.count) to pay").font(.rain(34, .heavy))
                        let soon = open.filter { (0...3).contains($0.daysLeft) }.count
                        let late = open.filter { $0.daysLeft < 0 }.count
                        let parts = [month > 0 ? "in the next 30 days" : nil,
                                     late > 0 ? "\(late) past the date" : nil,
                                     soon > 0 ? "\(soon) in the next 3 days" : nil].compactMap { $0 }
                        Text(parts.isEmpty ? "Nothing in the next 3 days" : parts.joined(separator: " · "))
                            .font(.rain(15)).foregroundStyle(Theme.ink2)
                    }
                    Divider().overlay(Theme.line)
                    Toggle(isOn: Binding(get: { r.alerts }, set: { on in
                        radar?.alerts = on
                        Task {
                            if case .failure(let e) = await work({ try Store.core.setDueAlerts(tools: AppTools.shared, on: on) }) { error = friendly(e) }
                        }
                    })) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Heads-ups").font(.rain(16, .bold))
                            Text("3 days before and on the day").font(.rain(14)).foregroundStyle(Theme.muted)
                        }
                    }
                    .tint(Theme.ink)
                }
                ForEach(open, id: \.key) { bill in BillRow(bill: bill) { paid(bill, $0) } }
                if !done.isEmpty {
                    GroupLabel("Paid")
                    ForEach(done, id: \.key) { bill in BillRow(bill: bill) { paid(bill, $0) } }
                }
                if !r.note.isEmpty { Note(r.note) }
            } else {
                Note("Looking through your mail…")
            }
        }
        .task { await reload() }
    }

    private func paid(_ bill: Due, _ value: Bool) {
        if let i = radar?.items.firstIndex(where: { $0.key == bill.key }) { radar?.items[i].paid = value }
        let key = bill.key
        Task {
            if case .failure(let e) = await work({ try Store.core.setDuePaid(tools: AppTools.shared, key: key, paid: value) }) { error = friendly(e) }
            await reload()
        }
    }

    private func reload() async {
        switch await work({ try Store.core.dues(tools: AppTools.shared) }) {
        case .success(let r): radar = r; error = nil
        case .failure(let e): error = friendly(e)
        }
    }
}

private struct BillRow: View {
    var bill: Due
    var onPaid: (Bool) -> Void
    @Environment(\.openURL) private var openURL

    var body: some View {
        Card {
            HStack(spacing: 14) {
                Button { onPaid(!bill.paid) } label: {
                    ZStack {
                        Circle().fill(bill.paid ? Theme.ink : Theme.s2).frame(width: 30, height: 30)
                        if bill.paid { Image(systemName: "checkmark").font(.system(size: 14, weight: .bold)).foregroundStyle(Theme.bg) }
                    }
                }
                .buttonStyle(Pressable())
                .accessibilityLabel("Paid: \(bill.name)")
                .accessibilityValue(bill.paid ? "Paid" : "Not paid")
                VStack(alignment: .leading, spacing: 2) {
                    Text(bill.name).font(.rain(17, .bold)).lineLimit(1)
                        .strikethrough(bill.paid)
                        .foregroundStyle(bill.paid ? Theme.faint : (bill.daysLeft < 0 ? Theme.danger : Theme.ink))
                    Text(bill.line).font(.rain(15)).foregroundStyle(bill.daysLeft < 0 && !bill.paid ? Theme.danger : Theme.ink2)
                    Text(([kindWord] + bill.sources).joined(separator: " · ") + (bill.guessed ? " · guessed from past payments" : ""))
                        .font(.rain(13)).foregroundStyle(Theme.muted)
                }
                Spacer(minLength: 0)
                if !bill.paid {
                    let near = bill.daysLeft <= 1
                    Text(whenWord).font(.rain(13, .bold)).lineLimit(1)
                        .padding(.horizontal, 10).padding(.vertical, 6)
                        .foregroundStyle(near ? Theme.bg : Theme.ink)
                        .background(near ? Theme.ink : Theme.s2, in: Capsule())
                }
            }
            if !bill.paid, let link = bill.link, let url = URL(string: link) {
                Button("Open") { openURL(url) }.buttonStyle(PillStyle(kind: .soft, height: 40))
            }
        }
    }

    private var kindWord: String {
        switch bill.kind {
        case .subscription: return "Subscription"
        case .bill: return "Bill"
        case .card: return "Card"
        case .loan: return "Loan"
        case .insurance: return "Insurance"
        case .recharge: return "Recharge"
        }
    }

    private var whenWord: String {
        switch bill.daysLeft {
        case ..<0: return "Late"
        case 0: return "Today"
        case 1: return "Tomorrow"
        default: return "\(bill.daysLeft) days"
        }
    }
}
