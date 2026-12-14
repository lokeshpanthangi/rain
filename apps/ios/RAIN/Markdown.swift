import SwiftUI

/// The bit of Markdown models write in chat: paragraphs, headings, bullet
/// and numbered lists, quotes, code blocks, and inside a line **bold**,
/// *italic*, `code` and [links](https://…). Anything else shows as written.
/// Only http and https links open. Same rules as the Android app.
enum MarkBlock: Equatable {
    case para(String)
    case heading(String)
    case item(marker: String, text: String, depth: Int)
    case quote(String)
    case code(String)
}

enum Markdown {
    private static let heading = try! NSRegularExpression(pattern: #"^#{1,6}\s+(.*)$"#)
    private static let bullet = try! NSRegularExpression(pattern: #"^(\s*)[-*+•]\s+(.*)$"#)
    private static let numbered = try! NSRegularExpression(pattern: #"^(\s*)(\d{1,3})[.)]\s+(.*)$"#)
    private static let rule = try! NSRegularExpression(pattern: #"^\s*([-*_])(\s*\1){2,}\s*$"#)

    private static func groups(_ re: NSRegularExpression, _ s: String) -> [String]? {
        let ns = s as NSString
        guard let m = re.firstMatch(in: s, range: NSRange(location: 0, length: ns.length)) else { return nil }
        return (0..<m.numberOfRanges).map { m.range(at: $0).location == NSNotFound ? "" : ns.substring(with: m.range(at: $0)) }
    }

    static func blocks(_ text: String) -> [MarkBlock] {
        var out: [MarkBlock] = []
        var para = ""
        func flush() {
            if !para.isEmpty { out.append(.para(para)) }
            para = ""
        }
        let lines = text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n")
        var i = 0
        while i < lines.count {
            let line = lines[i]
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            if trimmed.hasPrefix("```") {
                flush()
                var code: [String] = []
                i += 1
                while i < lines.count && !lines[i].trimmingCharacters(in: .whitespaces).hasPrefix("```") {
                    code.append(lines[i])
                    i += 1
                }
                out.append(.code(code.joined(separator: "\n")))
            } else if trimmed.isEmpty || groups(rule, line) != nil {
                flush()
            } else if let h = groups(heading, trimmed) {
                flush()
                out.append(.heading(h[1].trimmingCharacters(in: CharacterSet(charactersIn: "# "))))
            } else if let b = groups(bullet, line) {
                flush()
                out.append(.item(marker: "•", text: b[2], depth: b[1].count / 2))
            } else if let n = groups(numbered, line) {
                flush()
                out.append(.item(marker: n[2] + ".", text: n[3], depth: n[1].count / 2))
            } else if trimmed.hasPrefix(">") {
                flush()
                out.append(.quote(String(trimmed.dropFirst()).trimmingCharacters(in: .whitespaces)))
            } else {
                para += para.isEmpty ? trimmed : "\n" + trimmed
            }
            i += 1
        }
        flush()
        return out
    }

    /// Inline marks in one block of text.
    static func inline(_ text: String, size: CGFloat, weight: Font.Weight = .regular, italic: Bool = false) -> AttributedString {
        var out = AttributedString()
        let chars = Array(text)
        var plain = ""
        func base(_ s: String) -> AttributedString {
            var a = AttributedString(s)
            var font = Font.rain(size, weight)
            if italic { font = font.italic() }
            a.font = font
            return a
        }
        func flushPlain() {
            if !plain.isEmpty { out += base(plain); plain = "" }
        }
        func find(_ mark: [Character], from: Int) -> Int? {
            var j = from
            while j + mark.count <= chars.count {
                if Array(chars[j..<j + mark.count]) == mark { return j }
                j += 1
            }
            return nil
        }
        var i = 0
        while i < chars.count {
            let c = chars[i]
            if c == "`", let end = find(["`"], from: i + 1), end > i + 1 {
                flushPlain()
                var a = AttributedString(String(chars[i + 1..<end]))
                a.font = .system(size: size - 2, design: .monospaced)
                a.backgroundColor = Theme.s2
                out += a
                i = end + 1
                continue
            }
            if (c == "*" || c == "_"), i + 1 < chars.count, chars[i + 1] == c,
               let end = find([c, c], from: i + 2), end > i + 2 {
                flushPlain()
                out += inline(String(chars[i + 2..<end]), size: size, weight: .bold, italic: italic)
                i = end + 2
                continue
            }
            if (c == "*" || c == "_"), i + 1 < chars.count, chars[i + 1] != " ",
               let end = find([c], from: i + 1), end > i + 1, chars[end - 1] != " ",
               c == "*" || i == 0 || !chars[i - 1].isLetter {
                flushPlain()
                out += inline(String(chars[i + 1..<end]), size: size, weight: weight, italic: true)
                i = end + 1
                continue
            }
            if c == "[", let close = find(["]", "("], from: i + 1), let end = find([")"], from: close + 2) {
                let label = String(chars[i + 1..<close])
                let target = String(chars[close + 2..<end]).trimmingCharacters(in: .whitespaces)
                if let url = URL(string: target), let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https" {
                    flushPlain()
                    var a = inline(label, size: size, weight: weight, italic: italic)
                    a.link = url
                    a.underlineStyle = .single
                    out += a
                    i = end + 1
                    continue
                }
            }
            plain.append(c)
            i += 1
        }
        flushPlain()
        return out
    }
}

/// A reply drawn from its Markdown, with an optional tail (the typing caret).
struct MarkdownText: View {
    var text: String
    var tail: String = ""
    var size: CGFloat = 17

    var body: some View {
        let parts = Markdown.blocks(text)
        VStack(alignment: .leading, spacing: 10) {
            if parts.isEmpty {
                Text(tail).font(.rain(size))
            }
            ForEach(Array(parts.enumerated()), id: \.offset) { index, block in
                let last = index == parts.count - 1
                view(block, tail: last ? tail : "")
            }
        }
        .foregroundStyle(Theme.ink)
        .tint(Theme.ink)
        .textSelection(.enabled)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder private func view(_ block: MarkBlock, tail: String) -> some View {
        switch block {
        case .para(let s):
            Text(Markdown.inline(s + tail, size: size)).lineSpacing(4)
        case .heading(let s):
            Text(Markdown.inline(s + tail, size: size + 2, weight: .heavy)).padding(.top, 2)
        case .item(let marker, let s, let depth):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(marker).font(.rain(size, .bold)).foregroundStyle(Theme.muted)
                    .frame(minWidth: 14, alignment: .trailing)
                Text(Markdown.inline(s + tail, size: size)).lineSpacing(4)
            }
            .padding(.leading, CGFloat(min(depth, 4)) * 16)
        case .quote(let s):
            HStack(spacing: 10) {
                Capsule().fill(Theme.line3).frame(width: 3)
                Text(Markdown.inline(s + tail, size: size, italic: false)).foregroundStyle(Theme.ink2).lineSpacing(4)
            }
            .fixedSize(horizontal: false, vertical: true)
        case .code(let s):
            ScrollView(.horizontal, showsIndicators: false) {
                Text(s + tail).font(.system(size: size - 3, design: .monospaced)).padding(12)
            }
            .background(Theme.s2, in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
    }
}
