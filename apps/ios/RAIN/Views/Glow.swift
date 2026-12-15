import SwiftUI

extension Theme {
    /// The browser's glow: the space's own colour, or the accent.
    static func glow(_ space: String?) -> Color { Theme.space(space)?.dot ?? Theme.accent }
}

/// A soft halo in the space's colour while the assistant uses the browser.
/// It breathes slowly, and holds still when Reduce Motion is on.
private struct AgentGlow: ViewModifier {
    var on: Bool
    var color: Color
    var corner: CGFloat
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var high = false

    func body(content: Content) -> some View {
        content
            .overlay {
                if on {
                    RoundedRectangle(cornerRadius: corner, style: .continuous)
                        .stroke(color, lineWidth: 2.5)
                        .shadow(color: color.opacity(high ? 0.85 : 0.45), radius: high ? 14 : 8)
                        .allowsHitTesting(false)
                        .transition(.opacity)
                }
            }
            .animation(still ? nil : .easeInOut(duration: 0.25), value: on)
            .onAppear { pulse() }
            .onChange(of: on) { _, _ in pulse() }
            .onChange(of: still) { _, _ in pulse() }
    }

    private func pulse() {
        guard on, !still else { high = false; return }
        withAnimation(.easeInOut(duration: 1.1).repeatForever(autoreverses: true)) { high = true }
    }
}

extension View {
    func agentGlow(_ on: Bool, color: Color, corner: CGFloat) -> some View {
        modifier(AgentGlow(on: on, color: color, corner: corner))
    }
}
