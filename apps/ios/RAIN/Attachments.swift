import Foundation
import PDFKit
import UIKit
import UniformTypeIdentifiers
import Vision

/// Photos and files that go with a message. Each is copied into the app,
/// and its words are read on the phone (Vision for photos, PDFKit for PDFs),
/// so a phone model can use them too. Nothing leaves the phone unless the
/// person picked an online model.
enum Attachments {
    static let most = 8

    static var dir: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let url = base.appendingPathComponent("attachments", isDirectory: true)
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    /// A file the person picked or shared.
    static func take(_ url: URL) -> Attachment? {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let type = UTType(filenameExtension: url.pathExtension) ?? .data
        if type.conforms(to: .image), let data = try? Data(contentsOf: url), let image = UIImage(data: data) {
            return photo(image, name: url.lastPathComponent)
        }
        let mime = type.preferredMIMEType ?? "application/octet-stream"
        let dest = dir.appendingPathComponent(UUID().uuidString + "-" + safe(url.lastPathComponent))
        do { try FileManager.default.copyItem(at: url, to: dest) } catch { return nil }
        return Attachment(name: url.lastPathComponent, mime: mime, path: dest.path, text: words(dest, type: type))
    }

    /// A photo from the library or the camera: made smaller, saved as JPEG, its words read.
    static func photo(_ image: UIImage, name: String? = nil) -> Attachment? {
        let small = shrink(image, longest: 1600)
        guard let data = small.jpegData(compressionQuality: 0.85) else { return nil }
        let dest = dir.appendingPathComponent(UUID().uuidString + ".jpg")
        do { try data.write(to: dest) } catch { return nil }
        let base = (name.map { ($0 as NSString).deletingPathExtension } ?? "Photo")
        return Attachment(name: base + ".jpg", mime: "image/jpeg", path: dest.path, text: read(small))
    }

    static func discard(_ list: [Attachment]) {
        for item in list { try? FileManager.default.removeItem(atPath: item.path) }
    }

    static func thumbnail(_ item: Attachment) -> UIImage? {
        guard item.mime.hasPrefix("image/"), let image = UIImage(contentsOfFile: item.path) else { return nil }
        return shrink(image, longest: 240)
    }

    private static func safe(_ name: String) -> String {
        String(name.map { "/\\:".contains($0) ? "_" : $0 }.suffix(80))
    }

    private static func shrink(_ image: UIImage, longest: CGFloat) -> UIImage {
        let side = max(image.size.width, image.size.height)
        guard side > longest else { return image.normalized() }
        let scale = longest / side
        let size = CGSize(width: image.size.width * scale, height: image.size.height * scale)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in image.draw(in: CGRect(origin: .zero, size: size)) }
    }

    private static func words(_ url: URL, type: UTType) -> String? {
        if type.conforms(to: .pdf), let doc = PDFDocument(url: url) {
            var text = doc.string ?? ""
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                // A scanned PDF: read the first pages as pictures.
                for i in 0..<min(doc.pageCount, 12) {
                    guard let page = doc.page(at: i) else { continue }
                    let image = page.thumbnail(of: CGSize(width: 1600, height: 1600), for: .mediaBox)
                    if let got = read(image) { text += got + "\n\n" }
                }
            }
            return clip(text)
        }
        if type.conforms(to: .text) || type.conforms(to: .json) || type.conforms(to: .xml) || type.conforms(to: .sourceCode) {
            return clip((try? String(contentsOf: url, encoding: .utf8)) ?? (try? String(contentsOf: url, encoding: .isoLatin1)))
        }
        if type.conforms(to: .rtf), let text = try? NSAttributedString(url: url, options: [.documentType: NSAttributedString.DocumentType.rtf], documentAttributes: nil).string {
            return clip(text)
        }
        return nil
    }

    /// The words in a picture, read on the phone.
    private static func read(_ image: UIImage) -> String? {
        guard let cg = image.cgImage else { return nil }
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.usesLanguageCorrection = true
        try? VNImageRequestHandler(cgImage: cg, orientation: .up).perform([request])
        let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
        return clip(lines.joined(separator: "\n"))
    }

    private static func clip(_ text: String?) -> String? {
        guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        return String(text.prefix(200_000))
    }
}

private extension UIImage {
    /// Draws the photo upright, so a sideways camera photo isn't sent sideways.
    func normalized() -> UIImage {
        guard imageOrientation != .up else { return self }
        let format = UIGraphicsImageRendererFormat()
        format.scale = scale
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in draw(in: CGRect(origin: .zero, size: size)) }
    }
}
