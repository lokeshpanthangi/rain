import SwiftUI
import UIKit

/// The RAIN look, light and dark, from one token set. Each colour follows
/// the light or dark setting of the screen it is drawn on, so the Look
/// switch in Settings only has to set that.
enum Theme {
    static let bg = dyn(0xE9EBE6, 0x0D0E0C)
    static let s1 = dyn(0xF7F8F4, 0x1C1D1A)
    static let s2 = dyn(0xE1E4DC, 0x262724)
    static let s3 = dyn(0xDCDFD6, 0x2E302B)
    static let field = dyn(0xFFFFFF, 0x141513)
    static let sheet = dyn(0xF3F4F0, 0x161715)
    static let sheet2 = dyn(0xECEEE8, 0x111210)
    static let group = dyn(0xFAFBF7, 0x1F201D)
    static let drawer = dyn(0xF1F2ED, 0x0A0B09)
    static let line = dyn(0xD3D6CC, 0x2F312C)
    static let line2 = dyn(0xC3C7BC, 0x3A3C36)
    static let line3 = dyn(0x9FA398, 0x4A4C45)
    static let ink = dyn(0x161814, 0xF1F2ED)
    static let ink2 = dyn(0x383B34, 0xC9CDC3)
    static let muted = dyn(0x585C53, 0xA9ADA3)
    static let faint = dyn(0x6A6E64, 0x8D9187)
    static let knob = dyn(0xFFFFFF, 0xA9ADA3)
    static let goInk = dyn(0x44701C, 0x9FD36A)
    static let goWash = Color(UIColor { t in
        t.userInterfaceStyle == .dark ? UIColor(red: 159 / 255, green: 211 / 255, blue: 106 / 255, alpha: 0.14) : UIColor(hex: 0xE3F2D1)
    })
    static let danger = dyn(0x9B2C1F, 0xF0907F)
    static let scrim = Color.black.opacity(0.45)

    /// New-leaf green. Only for "waits for your yes".
    static let go = Color(hex: 0x9FD36A)
    static let onGo = Color(hex: 0x10120E)

    // The older names, so every screen picks up the new look.
    static let mist = bg
    static let mistDeep = s2
    static let paper = s1
    static let inkSoft = muted
    static let accent = go
    static let accentWash = goWash
    static let accentDeep = goInk
    static let ok = goInk

    static let fontName = "Atkinson Hyperlegible Next"

    static let controlRadius: CGFloat = 26
    static let cardRadius: CGFloat = 26

    /// The mock-up's easing, cubic-bezier(.2, .8, .2, 1).
    static func ease(_ duration: Double) -> Animation { .timingCurve(0.2, 0.8, 0.2, 1, duration: duration) }

    /// A space's colour: your messages' fill, the ink on it, and a dot for the picker.
    /// Warm and green only, never blue or violet; names match the core's list.
    static func space(_ name: String?) -> (bubble: Color, ink: Color, dot: Color)? {
        guard let name, let s = spaceShades[name] else { return nil }
        return (dyn(s.0, s.1), dyn(0x161814, s.2), dyn(s.3, s.4))
    }
    static let spaceNames: [(String, String)] = [
        ("leaf", "Leaf"), ("moss", "Moss"), ("sand", "Sand"), ("amber", "Amber"),
        ("clay", "Clay"), ("rose", "Rose"), ("stone", "Stone"),
    ]
    // light fill, dark fill, dark ink, light dot, dark dot
    private static let spaceShades: [String: (UInt32, UInt32, UInt32, UInt32, UInt32)] = [
        "leaf": (0xDDEFC9, 0x2F4020, 0xEEF5E6, 0x9FD36A, 0x9FD36A),
        "moss": (0xD5E0CC, 0x2C3627, 0xEBEFE6, 0x6F8F55, 0x8FAE74),
        "sand": (0xEFE5CF, 0x3B3424, 0xF3EEE2, 0xC9AE74, 0xD9C08A),
        "amber": (0xF6DDBB, 0x45321A, 0xF7EBDA, 0xE09A3E, 0xE8A955),
        "clay": (0xEDD3C3, 0x412B21, 0xF5E7DF, 0xC07752, 0xD08B66),
        "rose": (0xF2D7D4, 0x432C2A, 0xF6E8E6, 0xD08A84, 0xDDA09A),
        "stone": (0xDCDDD7, 0x34362F, 0xE9EBE6, 0x8A8E85, 0xA6AAA0),
    ]

    private static func dyn(_ light: UInt32, _ dark: UInt32) -> Color {
        Color(UIColor { $0.userInterfaceStyle == .dark ? UIColor(hex: dark) : UIColor(hex: light) })
    }
}

/// Light, Dark, or follow the phone.
enum Look: String, CaseIterable, Identifiable {
    case light, dark, phone
    var id: String { rawValue }
    var label: String { self == .light ? "Light" : self == .dark ? "Dark" : "Phone" }
    var symbol: String { self == .light ? "sun.max" : self == .dark ? "moon" : "iphone" }
    var scheme: ColorScheme? { self == .light ? .light : self == .dark ? .dark : nil }
}

/// How big RAIN draws text, as steps from the iPhone's own text size, which
/// still applies: Default is one step smaller than the iPhone's, Small two.
enum UiSize: String, CaseIterable, Identifiable {
    case small, normal, large
    var id: String { rawValue }
    var label: String { self == .small ? "Small" : self == .normal ? "Default" : "Large" }
    var steps: Int { self == .small ? -2 : self == .normal ? -1 : 1 }

    func apply(to system: DynamicTypeSize) -> DynamicTypeSize {
        let all = DynamicTypeSize.allCases
        guard let i = all.firstIndex(of: system) else { return system }
        return all[min(max(i + steps, 0), all.count - 1)]
    }
}

/// Shifts the text size for everything inside by the chosen steps.
struct SizedByChoice: ViewModifier {
    @AppStorage(Prefs.size) private var raw = UiSize.normal.rawValue
    @Environment(\.dynamicTypeSize) private var system
    func body(content: Content) -> some View {
        content.dynamicTypeSize((UiSize(rawValue: raw) ?? .normal).apply(to: system))
    }
}

extension UIColor {
    convenience init(hex: UInt32) {
        self.init(
            red: CGFloat((hex >> 16) & 0xFF) / 255,
            green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255,
            alpha: 1
        )
    }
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
                        colors: [Theme.goInk, Theme.go, Theme.goInk],
                        startPoint: UnitPoint(x: phase, y: 0.5),
                        endPoint: UnitPoint(x: phase + 1, y: 0.5)
                    )
                    .mask(Text("AI").font(.rain(size, .heavy)))
                }
            Text("N")
        }
        .font(.rain(size, .heavy))
        .foregroundStyle(Theme.ink)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("RAIN")
        .onAppear {
            guard !still else { phase = 0; return }
            withAnimation(.easeInOut(duration: 2.4).repeatForever(autoreverses: true)) { phase = 1 }
        }
    }
}

/// Press feedback from the mock-up: shrink to 95%.
struct Pressable: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.95 : 1)
            .animation(Theme.ease(0.18), value: configuration.isPressed)
    }
}

enum PillKind { case ink, outline, go, danger, soft }

/// The app's one button shape: a full pill. Ink for the main step, green only for a yes.
struct PillStyle: ButtonStyle {
    var kind: PillKind = .ink
    var height: CGFloat = 52
    var wide = false
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        let (bg, fg, edge): (Color, Color, Color?) = {
            switch kind {
            case .ink: return (Theme.ink, Theme.bg, nil)
            case .outline: return (Theme.s1, Theme.ink, Theme.line)
            case .go: return (Theme.go, Theme.onGo, nil)
            case .danger: return (Theme.s1, Theme.danger, Theme.line)
            case .soft: return (Theme.s3, Theme.ink, nil)
            }
        }()
        configuration.label
            .font(.rain(17, .heavy))
            .lineLimit(1)
            .fixedSize(horizontal: !wide, vertical: false)
            .padding(.horizontal, 22)
            .frame(minHeight: height)
            .frame(maxWidth: wide ? .infinity : nil)
            .background(enabled ? bg : Theme.s2, in: Capsule())
            .overlay { if let edge { Capsule().stroke(edge, lineWidth: 1) } }
            .foregroundStyle(enabled ? fg : Theme.faint)
            .scaleEffect(configuration.isPressed ? 0.95 : 1)
            .animation(Theme.ease(0.18), value: configuration.isPressed)
    }
}

struct PrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        PillStyle(kind: .ink, height: 48).makeBody(configuration: configuration)
    }
}

struct QuietButtonStyle: ButtonStyle {
    var danger = false
    func makeBody(configuration: Configuration) -> some View {
        PillStyle(kind: danger ? .danger : .outline, height: 44).makeBody(configuration: configuration)
    }
}

/// A round icon button: the drawer, Settings, Memory.
struct CircleIcon: View {
    var symbol: String
    var label: String
    var size: CGFloat = 56
    var fill: Color = Theme.s1
    var edge: Color? = Theme.line
    var tint: Color = Theme.ink
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size * 0.38, weight: .semibold))
                .foregroundStyle(tint)
                .frame(width: size, height: size)
                .background(fill, in: Circle())
                .overlay { if let edge { Circle().stroke(edge, lineWidth: 1) } }
        }
        .buttonStyle(Pressable())
        .accessibilityLabel(label)
    }
}

/// A raised block on the s1 surface with soft corners.
struct Card<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 12) { content }
            .padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.s1, in: RoundedRectangle(cornerRadius: Theme.cardRadius, style: .continuous))
    }
}

/// Rows on one rounded block, with hairlines between them.
struct RowGroup<Content: View>: View {
    @ViewBuilder var content: Content
    var body: some View {
        VStack(spacing: 0) { content }
            .background(Theme.group, in: RoundedRectangle(cornerRadius: 24, style: .continuous))
    }
}

struct GroupLabel: View {
    var text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(.rain(15)).foregroundStyle(Theme.ink2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, 18).padding(.top, 14).padding(.bottom, 6)
    }
}

struct Note: View {
    var text: String
    init(_ text: String) { self.text = text }
    var body: some View {
        Text(text).font(.rain(15)).foregroundStyle(Theme.muted)
    }
}

/// The one signature mark: a small new-leaf dot beside anything that waits
/// for the person's yes, with a slow ring. Used nowhere else.
struct LeafDot: View {
    var size: CGFloat = 8
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var ring = false
    var body: some View {
        Circle().fill(Theme.go).frame(width: size, height: size)
            .background {
                if !still {
                    Circle().stroke(Theme.go, lineWidth: 1.5)
                        .scaleEffect(ring ? 2.4 : 1).opacity(ring ? 0 : 0.7)
                }
            }
            .onAppear {
                guard !still else { return }
                withAnimation(.easeOut(duration: 2).repeatForever(autoreverses: false)) { ring = true }
            }
            .accessibilityHidden(true)
    }
}

/// "Waits for your yes" with the leaf dot, for a step that has stopped for the person.
struct WaitsForYou: View {
    var text = "Waits for your yes"
    var body: some View {
        HStack(spacing: 8) {
            LeafDot()
            Text(text).font(.rain(15, .bold)).foregroundStyle(Theme.goInk)
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
        .background(Theme.goWash, in: Capsule())
    }
}

struct ErrorLine: View {
    var text: String?
    var body: some View {
        if let text { Text(text).font(.rain(15)).foregroundStyle(Theme.danger) }
    }
}

/// A rounded field on the field colour.
struct Field: View {
    var label: String
    @Binding var text: String
    var lines: ClosedRange<Int> = 1...1
    var body: some View {
        TextField(label, text: $text, axis: lines.upperBound > 1 ? .vertical : .horizontal)
            .lineLimit(lines)
            .font(.rain(17))
            .padding(.horizontal, 18).padding(.vertical, 14)
            .background(Theme.field, in: RoundedRectangle(cornerRadius: lines.upperBound > 1 ? 22 : 28, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: lines.upperBound > 1 ? 22 : 28, style: .continuous).stroke(Theme.line2, lineWidth: 1))
    }
}

/// The mock-up's switch: ink when on.
struct InkToggle: View {
    var title: String
    var sub: String?
    @Binding var on: Bool
    var body: some View {
        Toggle(isOn: $on) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.rain(17, .bold)).foregroundStyle(Theme.ink)
                if let sub { Text(sub).font(.rain(14)).foregroundStyle(Theme.muted) }
            }
        }
        .tint(Theme.ink)
        .padding(.horizontal, 18).padding(.vertical, 12)
    }
}

extension View {
    /// The ground behind a scrolling screen.
    func mistGround() -> some View {
        scrollContentBackground(.hidden).background(Theme.bg)
    }
}
