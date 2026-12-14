import SwiftUI

/// The grey monsoon look: mist ground, ink text, one leaf-green accent.
enum Theme {
    static let mist = Color(hex: 0xE9EBE6)
    static let mistDeep = Color(hex: 0xDDE0D9)
    static let paper = Color(hex: 0xF6F7F3)
    static let ink = Color(hex: 0x161814)
    static let inkSoft = Color(hex: 0x4F544B)
    static let line = Color(hex: 0xC9CDC4)
    static let accent = Color(hex: 0x9FD36A)
    static let accentWash = Color(hex: 0xE8F5D8)
    static let accentDeep = Color(hex: 0x44701C)
    static let ok = Color(hex: 0x1F7A4D)
    static let danger = Color(hex: 0xB3261E)

    static let fontName = "Atkinson Hyperlegible Next"

    /// Buttons and fields share one corner; cards and bubbles another.
    /// Spacing elsewhere is on a 4-point grid: 4, 8, 12, 16, 20, 24, 32.
    static let controlRadius: CGFloat = 10
    static let cardRadius: CGFloat = 16
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }
}

extension Font {
    /// Atkinson Hyperlegible Next, scaled with the person's text size.
    static func rain(_ size: CGFloat, _ weight: Font.Weight = .regular, relativeTo style: Font.TextStyle = .body) -> Font {
        .custom(Theme.fontName, size: size, relativeTo: style).weight(weight)
    }
}

/// "RAIN", with a slow leaf-green shimmer on "AI" only.
struct Wordmark: View {
    var size: CGFloat = 22
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var phase: CGFloat = -1

    var body: some View {
        HStack(spacing: 0) {
            Text("R")
            Text("AI")
                .overlay {
                    LinearGradient(
                        colors: [Theme.accentDeep, Theme.accent, Theme.accentDeep],
                        startPoint: UnitPoint(x: phase, y: 0.5),
                        endPoint: UnitPoint(x: phase + 1, y: 0.5)
                    )
                    .mask(Text("AI").font(.rain(size, .bold)))
                }
            Text("N")
        }
        .font(.rain(size, .bold))
        .foregroundStyle(Theme.ink)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("RAIN")
        .onAppear {
            guard !still else { phase = 0; return }
            withAnimation(.easeInOut(duration: 2.4).repeatForever(autoreverses: true)) { phase = 1 }
        }
    }
}

struct PrimaryButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.rain(16, .medium))
            .padding(.horizontal, 20).padding(.vertical, 12)
            .background(enabled ? Theme.ink : Theme.mistDeep, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
            .foregroundStyle(enabled ? Theme.paper : Theme.inkSoft)
            .opacity(configuration.isPressed ? 0.8 : 1)
    }
}

struct QuietButtonStyle: ButtonStyle {
    var danger = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.rain(15))
            .padding(.horizontal, 16).padding(.vertical, 8)
            .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(danger ? Theme.danger : Theme.line, lineWidth: 1))
            .foregroundStyle(danger ? Theme.danger : Theme.ink)
            .opacity(configuration.isPressed ? 0.6 : 1)
    }
}

/// A paper card with a hairline edge.
struct Card<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 12) { content }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.cardRadius))
            .overlay(RoundedRectangle(cornerRadius: Theme.cardRadius).stroke(Theme.line, lineWidth: 1))
    }
}

struct Note: View {
    var text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(.rain(15)).foregroundStyle(Theme.inkSoft)
    }
}

/// The one signature mark: a small new-leaf dot beside anything that waits
/// for the person's yes. Used nowhere else, so it always means the same thing.
struct LeafDot: View {
    var body: some View {
        Circle().fill(Theme.accent).frame(width: 8, height: 8).accessibilityHidden(true)
    }
}

/// "Waits for your yes" with the leaf dot, for a step that has stopped for the person.
struct WaitsForYou: View {
    var text = "Waits for your yes"
    var body: some View {
        HStack(spacing: 8) {
            LeafDot()
            Text(text).font(.rain(15, .medium)).foregroundStyle(Theme.accentDeep)
        }
    }
}

struct ErrorLine: View {
    var text: String?
    var body: some View {
        if let text { Text(text).font(.rain(15)).foregroundStyle(Theme.danger) }
    }
}

/// A text field on paper with a hairline edge.
struct Field: View {
    var label: String
    @Binding var text: String
    var lines: ClosedRange<Int> = 1...1
    var body: some View {
        TextField(label, text: $text, axis: lines.upperBound > 1 ? .vertical : .horizontal)
            .lineLimit(lines)
            .font(.rain(17))
            .padding(12)
            .background(Theme.paper, in: RoundedRectangle(cornerRadius: Theme.controlRadius))
            .overlay(RoundedRectangle(cornerRadius: Theme.controlRadius).stroke(Theme.line, lineWidth: 1))
    }
}

extension View {
    /// The mist ground behind a scrolling screen.
    func mistGround() -> some View {
        scrollContentBackground(.hidden).background(Theme.mist)
    }
}
