import SwiftUI

private let travelChoices: [UInt32] = [15, 30, 45, 60, 90, 120]

/// Trains and flights from mail: when to leave, seats, live status where there
/// is a source for it, and the booking itself. Reading only; nothing here
/// books, cancels or changes a ticket.
struct TripsView: View {
    var name: String
    var top: CGFloat
    var bottom: CGFloat
    @State private var overview: TripsOverview?
    @State private var error: String?
    @State private var key = ""

    var body: some View {
        PageScroll(top: top, bottom: bottom) {
            ErrorLine(text: error)
            if let o = overview {
                if o.trips.isEmpty {
                    Card {
                        Text("No trips coming up").font(.rain(19, .bold))
                        Note("When a train or flight booking lands in your mail, \(name) puts it here with when to leave.")
                    }
                }
                ForEach(o.trips, id: \.key) { trip in
                    TripCard(trip: trip) { remove(trip) }
                }
                Card {
                    Text("Time to the station or airport").font(.rain(17, .bold))
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(travelChoices, id: \.self) { m in
                                chip(label(m), o.travelMinutes == m) { setTravel(m) }
                            }
                        }
                    }
                    Note("\(name) reminds you when to leave, plus time to get through the gates.")
                }
                if o.trips.contains(where: { $0.mode == .flight }) {
                    Card {
                        Text("Live flight status").font(.rain(17, .bold))
                        Note(o.hasFlightKey
                             ? "Your AeroDataBox key is saved on this iPhone. Flights in the next day show live times and gates."
                             : "Optional. Add your own AeroDataBox key for live times and gates. Without it, \(name) shows the times as booked.")
                        SecureField(o.hasFlightKey ? "Type a new key to replace it" : "AeroDataBox key", text: $key)
                            .font(.rain(17))
                            .padding(12)
                            .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
                            .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(Theme.line, lineWidth: 1))
                        HStack(spacing: 8) {
                            if !key.isEmpty {
                                Button("Save key") {
                                    Keys.put(flightKeySecretName(), key)
                                    key = ""
                                    Task { await reload() }
                                }
                                .buttonStyle(QuietButtonStyle())
                            }
                            if o.hasFlightKey {
                                Button("Remove key") {
                                    Keys.put(flightKeySecretName(), nil)
                                    Task { await reload() }
                                }
                                .buttonStyle(QuietButtonStyle(danger: true))
                            }
                        }
                    }
                }
                if !o.note.isEmpty { Note(o.note) }
            } else {
                Note("Looking for tickets in your mail…")
            }
        }
        .task { await reload() }
    }

    private func label(_ m: UInt32) -> String {
        if m < 60 { return "\(m) min" }
        return m % 60 == 0 ? "\(m / 60) h" : "\(m / 60) h \(m % 60)"
    }

    private func chip(_ text: String, _ on: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(text).font(.rain(15, .bold))
                .padding(.horizontal, 14).frame(height: 36)
                .foregroundStyle(on ? Theme.bg : Theme.ink)
                .background(on ? Theme.ink : Theme.s3, in: Capsule())
        }
        .buttonStyle(Pressable())
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func setTravel(_ m: UInt32) {
        overview?.travelMinutes = m
        Task {
            if case .failure(let e) = await work({ try Store.core.setTravelMinutes(tools: AppTools.shared, minutes: m) }) { error = friendly(e) }
            await reload()
        }
    }

    private func remove(_ trip: Trip) {
        overview?.trips.removeAll { $0.key == trip.key }
        let key = trip.key
        Task {
            if case .failure(let e) = await work({ try Store.core.removeTrip(tools: AppTools.shared, key: key) }) { error = friendly(e) }
            await reload()
        }
    }

    private func reload() async {
        switch await work({ try Store.core.trips(tools: AppTools.shared) }) {
        case .success(let o): overview = o; error = nil
        case .failure(let e): error = friendly(e)
        }
    }
}

private struct TripCard: View {
    var trip: Trip
    var onRemove: () -> Void
    @Environment(\.openURL) private var openURL
    @State private var showTicket = false

    var body: some View {
        Card {
            HStack(spacing: 12) {
                Image(systemName: trip.mode == .flight ? "airplane" : "tram")
                    .font(.system(size: 18, weight: .semibold))
                    .frame(width: 42, height: 42)
                    .background(Theme.s2, in: Circle())
                VStack(alignment: .leading, spacing: 2) {
                    Text(route).font(.rain(17, .bold)).lineLimit(2)
                    Text([trip.mode == .flight ? "Flight" : "Train", trip.number].filter { !$0.isEmpty }.joined(separator: " "))
                        .font(.rain(14)).foregroundStyle(Theme.muted)
                }
            }
            if let at = trip.departsAt {
                HStack(alignment: .top, spacing: 18) {
                    fact("Leaves", dateTimeText(at))
                    if let arrives = trip.arrivesAt { fact("Arrives", timeText(arrives)) }
                }
            }
            if let leave = trip.leaveBy, leave > Int64(Date().timeIntervalSince1970) {
                fact("Leave home by", dateTimeText(leave), strong: true)
            }
            HStack(spacing: 8) {
                if trip.live { Circle().fill(Theme.go).frame(width: 8, height: 8) }
                Text(trip.status).font(.rain(15)).foregroundStyle(Theme.ink2)
            }
            let details = [trip.seats.isEmpty ? nil : "Seats \(trip.seats)",
                           trip.`class`.isEmpty ? nil : trip.`class`,
                           trip.gate.isEmpty ? nil : trip.gate,
                           trip.pnr.isEmpty ? nil : "PNR \(trip.pnr)"].compactMap { $0 }
            if !details.isEmpty { Text(details.joined(separator: " · ")).font(.rain(15)) }
            Text("From \(trip.source)").font(.rain(13)).foregroundStyle(Theme.muted)
            if showTicket, !trip.ticket.isEmpty {
                Text(trip.ticket).font(.rain(14)).foregroundStyle(Theme.ink2)
                    .padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(Theme.s2, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    if let url = URL(string: trip.checkLink), !trip.checkLink.isEmpty {
                        Button("Check status") { openURL(url) }.buttonStyle(PillStyle(kind: .soft, height: 40))
                    }
                    if !trip.ticket.isEmpty {
                        Button(showTicket ? "Hide ticket" : "Ticket") { showTicket.toggle() }.buttonStyle(PillStyle(kind: .soft, height: 40))
                    }
                    if let link = trip.link, let url = URL(string: link) {
                        Button("Open") { openURL(url) }.buttonStyle(PillStyle(kind: .soft, height: 40))
                    }
                    Button("Remove", action: onRemove).buttonStyle(PillStyle(kind: .outline, height: 40))
                }
            }
        }
    }

    private var route: String {
        let r = [trip.from, trip.to].filter { !$0.isEmpty }.joined(separator: " to ")
        return r.isEmpty ? trip.title : r
    }

    private func fact(_ label: String, _ value: String, strong: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.rain(13, .bold)).foregroundStyle(Theme.muted)
            Text(value).font(.rain(strong ? 18 : 16, strong ? .heavy : .regular))
        }
    }
}
