import CoreText
import Foundation
import ImageIO
import NotationCoreFFI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// Where the picture of a photo cover comes from.
enum CoverPhoto: Hashable, Sendable {
    /// Stored inside a notebook package (`assets/<id>.jpg`).
    case asset(String, in: URL)
    /// Temporary file chosen before the cover is saved.
    case temporary(URL)
}

/// Cover of a notebook as stored in its log. An empty design shows the first page.
struct CoverInfo: Codable, Hashable {
    var design = ""
    /// The app chose it. Files of before do not say: theirs count as chosen by someone.
    var automatic = false
    /// `#rrggbb`, one of the design's colors.
    var color = ""
    /// How the title is shown; empty: as the design prefers.
    var label = ""
    /// Picture of a photo cover, relative to the package.
    var asset: String?

    static let firstPage = CoverInfo()
    static let photoDesign = "photo"

    var isFirstPage: Bool { design.isEmpty }
    var isPhoto: Bool { design == Self.photoDesign }

    /// Given by the app to a new notebook and never chosen. Only these look different with the
    /// theme Leonardo, and only on the screen; the Linux app has the same rule.
    var isGiven: Bool { automatic && label.isEmpty && asset == nil && Covers.design(design) != nil }

    /// As written when someone chooses it: the same picture, with its color.
    var chosen: CoverInfo {
        var out = self
        out.automatic = false
        if color.isEmpty { out.color = Covers.design(design)?.variants.first?.color ?? "" }
        return out
    }

    init(design: String = "", automatic: Bool = false, color: String = "", label: String = "", asset: String? = nil) {
        (self.design, self.automatic, self.color, self.label, self.asset) = (design, automatic, color, label, asset)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        design = try c.decodeIfPresent(String.self, forKey: .design) ?? ""
        automatic = try c.decodeIfPresent(Bool.self, forKey: .automatic) ?? false
        color = try c.decodeIfPresent(String.self, forKey: .color) ?? ""
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? ""
        asset = try c.decodeIfPresent(String.self, forKey: .asset)
    }

    var json: String {
        (try? JSONEncoder().encode(self)).flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
    }
}

/// A design of the core's catalog.
struct CoverDesign: Decodable, Identifiable {
    struct Variant: Decodable, Identifiable {
        var name: String
        var color: String
        var id: String { color }
        var rgba: UInt32 { (UInt32(color.dropFirst(), radix: 16) ?? 0) << 8 | 0xFF }
    }

    enum Group: String, Decodable { case simple, paper, pattern }

    var id: String
    var name: String
    var group: Group
    var label: String
    var variants: [Variant]
}

/// Ways of showing the title (`label` in the file format).
enum CoverLabel: String, CaseIterable, Identifiable {
    case label, plate, slip, band, plain, none
    var id: String { rawValue }
    var name: String {
        switch self {
        case .label: return loc("Label")
        case .plate: return loc("Framed Plate")
        case .slip: return loc("Vertical Slip")
        case .band: return loc("Band")
        case .plain: return loc("On the Cover")
        case .none: return loc("None")
        }
    }

    /// Pasted papers, whose corners can be rounded.
    var hasCorners: Bool { self == .label || self == .plate || self == .slip }
    /// Ending of the label's name in files when they are.
    static let round = "-round"
}

/// Draws covers: the paper in the core, the title here with the system's fonts.
enum Covers {
    static let catalog: [CoverDesign] = {
        let json = Core.takeString(nt_cover_catalog_json()) ?? "[]"
        var all = (try? JSONDecoder().decode([CoverDesign].self, from: Data(json.utf8))) ?? []
        // The core has the English names, which are the keys here.
        for i in all.indices {
            all[i].name = loc(String.LocalizationValue(all[i].name))
            for j in all[i].variants.indices { all[i].variants[j].name = loc(String.LocalizationValue(all[i].variants[j].name)) }
        }
        return all
    }()

    static let aspectRatio: CGFloat = 540.0 / 750.0

    /// Designs with a drawing, proposed for new notebooks. Their titles have serifs.
    static let motifs = ["rosette", "waves", "orbit", "leaf"]

    static func design(_ id: String) -> CoverDesign? { catalog.first { $0.id == id } }

    /// Label in use, whether chosen or the design's own.
    static func label(of cover: CoverInfo) -> CoverLabel {
        let name = hasRoundLabel(cover) ? String(cover.label.dropLast(CoverLabel.round.count)) : cover.label
        return CoverLabel(rawValue: name) ?? design(cover.design).flatMap { CoverLabel(rawValue: $0.label) } ?? .label
    }

    static func hasRoundLabel(_ cover: CoverInfo) -> Bool { cover.label.hasSuffix(CoverLabel.round) }

    /// `notebook` varies the paper (nil: sample); `photo`: picture of a photo cover.
    /// nil if the design is not known or the picture is not there (yet). Thread safe.
    static func image(_ cover: CoverInfo, title: String, notebook: String?, photo: CoverPhoto? = nil, width: Int) -> CGImage? {
        guard !cover.isFirstPage else { return nil }
        let serif = motifs.contains(cover.design) || label(of: cover) == .slip || label(of: cover) == .plate || design(cover.design).map { $0.group != .simple } == true
        let layout = TitleLayout(title, cover: cover, serif: serif, width: CGFloat(width))
        let size = layout?.fraction ?? NtTitleSize(width: 0, height: 0)
        let raw: UnsafeMutablePointer<NtCoverImage>?
        if cover.isPhoto {
            guard let photo, let pixels = picture(photo, width: width) else { return nil }
            raw = nt_cover_render_photo(cover.json, pixels.data, pixels.width, pixels.height, size)
        } else {
            raw = nt_cover_render(cover.json, notebook, width, size)
        }
        guard let raw else { return nil }
        defer { nt_cover_image_free(raw) }
        let image = raw.pointee
        guard let ctx = bitmap(width: image.width, height: image.height), let data = ctx.data else { return nil }
        data.copyMemory(from: image.pixels, byteCount: image.width * image.height * 4)
        if image.title.width > 0 { layout?.draw(in: image.title, context: ctx) }
        return ctx.makeImage()
    }

    private static func bitmap(width: Int, height: Int) -> CGContext? {
        CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                  space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    }

    // MARK: - Photo

    /// The picture filling a cover, as opaque RGBA.
    private static func picture(_ photo: CoverPhoto, width: Int) -> (data: [UInt8], width: Int, height: Int)? {
        let height = Int((CGFloat(width) / aspectRatio).rounded())
        guard let image = decode(photo, maxPixels: height * 2), let ctx = bitmap(width: width, height: height), let data = ctx.data else { return nil }
        let scale = max(CGFloat(width) / CGFloat(image.width), CGFloat(height) / CGFloat(image.height))
        let size = CGSize(width: CGFloat(image.width) * scale, height: CGFloat(image.height) * scale)
        ctx.interpolationQuality = .high
        ctx.draw(image, in: CGRect(x: (CGFloat(width) - size.width) / 2, y: (CGFloat(height) - size.height) / 2, width: size.width, height: size.height))
        return ([UInt8](UnsafeRawBufferPointer(start: data, count: width * height * 4)), width, height)
    }

    /// Upright, at most `maxPixels` on the long side.
    private static func decode(_ photo: CoverPhoto, maxPixels: Int) -> CGImage? {
        func read(_ file: URL) -> CGImageSource? { CGImageSourceCreateWithURL(file as CFURL, nil) }
        let source: CGImageSource?
        switch photo {
        case .asset(let path, in: let package):
            source = PdfAssets.open(path, in: package, file: read, data: { CGImageSourceCreateWithData($0 as CFData, nil) })
        case .temporary(let url):
            let temp = FileManager.default.temporaryDirectory.resolvingSymlinksInPath().standardizedFileURL
            let attrs = try? FileManager.default.attributesOfItem(atPath: url.path)
            let parent = url.deletingLastPathComponent().resolvingSymlinksInPath().standardizedFileURL
            guard attrs?[.type] as? FileAttributeType == .typeRegular, parent == temp else { return nil }
            source = read(url)
        }
        guard let source else { return nil }
        return thumbnail(source, maxPixels: maxPixels)
    }

    private static func thumbnail(_ source: CGImageSource, maxPixels: Int) -> CGImage? {
        CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maxPixels,
        ] as CFDictionary)
    }

    /// Writes a chosen photo, reduced to what a cover needs, to a temporary file.
    static func preparePhoto(_ data: Data) throws -> URL {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let image = thumbnail(source, maxPixels: 1600),
              let jpeg = UIImage(cgImage: image).jpegData(compressionQuality: 0.85) else {
            throw CoreError(message: loc("This picture could not be read."))
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("cover-\(UUID().uuidString).jpg")
        try jpeg.write(to: url, options: [.atomic, .completeFileProtection])
        return url
    }
}

/// A title in lines, as large as looks well: first in the usual room of its label,
/// then letting the label grow, and only then in smaller letters.
private struct TitleLayout {
    private let title: String
    private let serif: Bool
    /// Written on the cloth of a motif, with nothing behind it.
    private let bold: Bool
    private let vertical: Bool
    /// Of the cover, in pixels.
    private let cover: CGSize
    private var text: String
    private var size: CGFloat = 0
    private var lines = 0
    /// Of the longest line.
    private var length: CGFloat = 0

    /// Distance between lines, in font sizes.
    private static let leading: CGFloat = 1.22

    /// nil if the cover shows no title.
    init?(_ title: String, cover info: CoverInfo, serif: Bool, width: CGFloat) {
        var room = NtTitleRoom()
        guard nt_cover_title_room(info.json, &room) else { return nil }
        self.title = title
        self.serif = serif
        bold = Covers.motifs.contains(info.design) && Covers.label(of: info) == .plain
        vertical = room.vertical
        text = title
        cover = CGSize(width: width, height: (width / Covers.aspectRatio).rounded())
        // Lines advance across `depth` and are at most `length` long.
        func sides(_ w: Float, _ h: Float) -> (length: CGFloat, depth: CGFloat) {
            let (w, h) = (CGFloat(w) * cover.width, CGFloat(h) * cover.height)
            return room.vertical ? (h, w) : (w, h)
        }
        let usual = sides(room.usual_width, room.usual_height), most = sides(room.max_width, room.max_height)
        let unit = width / 540
        let largest = (vertical ? 46 : 58) * unit, comfortable = (vertical ? 32 : 36) * unit, smallest = 19 * unit

        size = largest
        while size > comfortable {
            if fit(usual) { return }
            size = max(size * 0.93, comfortable)
        }
        if fit(usual) { return }
        while size > smallest {
            if fit(most) { return }
            size = max(size * 0.93, smallest)
        }
        if fit(most) { return }
        // A word is too long for a line, or there is too much text: break words, then cut.
        size = 28 * unit
        while !fit(most, breakingWords: true) {
            if size > smallest {
                size = max(size * 0.93, smallest)
            } else if text.count > 1 {
                text = String(text.dropLast(text.last == "…" ? 2 : 1)).trimmingCharacters(in: .whitespaces) + "…"
            } else {
                return
            }
        }
    }

    /// A little more than the longest line, which must not wrap again when drawn.
    private var slack: CGFloat { 4 * cover.width / 540 }

    /// Room it takes, as fractions of the cover.
    var fraction: NtTitleSize {
        let along = length + slack, across = CGFloat(lines) * size * Self.leading
        let (w, h) = vertical ? (across, along) : (along, across)
        return NtTitleSize(width: Float(w / cover.width), height: Float(h / cover.height))
    }

    private var progression: CFDictionary {
        [kCTFrameProgressionAttributeName: (vertical ? CTFrameProgression.rightToLeft : .topToBottom).rawValue] as CFDictionary
    }

    private func framesetter(color: CGColor? = nil, centered: Bool = false) -> CTFramesetter {
        // Other scripts than the Latin one get theirs from the system.
        let font = bold ? CTFontCreateWithName("Georgia-Bold" as CFString, size, nil)
                         : serif ? CTFontCreateWithName("HiraMinProN-W6" as CFString, size, nil)
                         : CTFontCreateUIFontForLanguage(.emphasizedSystem, size, nil)!
        var alignment: CTTextAlignment = centered ? .center : .left
        var height = size * Self.leading
        // The font's own line gap would come on top of the line height.
        var gap: CGFloat = 0
        let style = withUnsafePointer(to: &alignment) { alignment in
            withUnsafePointer(to: &height) { height in
                withUnsafePointer(to: &gap) { gap in
                    let number = MemoryLayout<CGFloat>.size
                    return CTParagraphStyleCreate([
                        CTParagraphStyleSetting(spec: .alignment, valueSize: MemoryLayout<CTTextAlignment>.size, value: alignment),
                        CTParagraphStyleSetting(spec: .minimumLineHeight, valueSize: number, value: height),
                        CTParagraphStyleSetting(spec: .maximumLineHeight, valueSize: number, value: height),
                        CTParagraphStyleSetting(spec: .minimumLineSpacing, valueSize: number, value: gap),
                        CTParagraphStyleSetting(spec: .maximumLineSpacing, valueSize: number, value: gap),
                    ], 5)
                }
            }
        }
        var attributes: [NSAttributedString.Key: Any] = [
            .init(kCTFontAttributeName as String): font,
            .init(kCTVerticalFormsAttributeName as String): vertical,
            .init(kCTParagraphStyleAttributeName as String): style,
        ]
        if let color { attributes[.init(kCTForegroundColorAttributeName as String)] = color }
        return CTFramesetterCreateWithAttributedString(NSAttributedString(string: text, attributes: attributes))
    }

    /// Breaks the text into lines at the current size; false if they do not fit
    /// or one ends inside a word (text without spaces breaks anywhere).
    private mutating func fit(_ room: (length: CGFloat, depth: CGFloat), breakingWords: Bool = false) -> Bool {
        // A frame of unlimited depth, to count the lines.
        let most = room.length - slack
        let deep = vertical ? CGRect(x: 0, y: 0, width: 100_000, height: most) : CGRect(x: 0, y: 0, width: most, height: 100_000)
        let frame = CTFramesetterCreateFrame(framesetter(), CFRange(), CGPath(rect: deep, transform: nil), progression)
        let all = CTFrameGetLines(frame) as? [CTLine] ?? []
        lines = all.count
        length = all.map { CTLineGetTypographicBounds($0, nil, nil, nil) - CTLineGetTrailingWhitespaceWidth($0) }.max() ?? 0
        let ns = text as NSString
        let broken = !breakingWords && all.dropLast().contains { line in
            let r = CTLineGetStringRange(line), end = r.location + r.length
            guard end > 0, end < ns.length else { return false }
            let around = ns.substring(with: NSRange(location: end - 1, length: 2)).unicodeScalars
            return around.count == 2 && around.allSatisfy { CharacterSet.alphanumerics.contains($0) && $0.value < 0x2E80 }
        }
        return !broken && CGFloat(lines) * size * Self.leading <= room.depth + 0.5
    }

    /// Writes it in the middle of the area the label left for it.
    func draw(in area: NtTitleArea, context ctx: CGContext) {
        let w = CGFloat(ctx.width), h = CGFloat(ctx.height)
        let rect = CGRect(x: CGFloat(area.x) * w, y: h * (1 - CGFloat(area.y + area.height)),
                          width: CGFloat(area.width) * w, height: CGFloat(area.height) * h)
        let c = area.color
        let color = CGColor(srgbRed: CGFloat(c >> 24 & 255) / 255, green: CGFloat(c >> 16 & 255) / 255,
                            blue: CGFloat(c >> 8 & 255) / 255, alpha: CGFloat(c & 255) / 255)
        let used = CGFloat(lines) * size * Self.leading
        // With room to spare past the last line: Core Text drops lines that fit exactly.
        let spare = size * Self.leading
        let block = vertical
            ? CGRect(x: rect.midX - used / 2 - spare, y: rect.minY, width: used + spare, height: rect.height)
            : CGRect(x: rect.minX, y: rect.midY - used / 2 - spare, width: rect.width, height: used + spare)
        let setter = framesetter(color: color, centered: area.centered)
        let frame = CTFramesetterCreateFrame(setter, CFRange(), CGPath(rect: block, transform: nil), progression)
        ctx.saveGState()
        ctx.textMatrix = .identity
        if !vertical, lines > 0 {
            // Centered on the letters, from the top of the capitals to just under the last baseline.
            var origins = [CGPoint](repeating: .zero, count: CFArrayGetCount(CTFrameGetLines(frame)))
            CTFrameGetLineOrigins(frame, CFRange(), &origins)
            if let first = origins.first, let last = origins.last {
                let middle = block.minY + (first.y + size * 0.74 + last.y - size * 0.06) / 2
                ctx.translateBy(x: 0, y: rect.midY - middle)
            }
        }
        CTFrameDraw(frame, ctx)
        ctx.restoreGState()
    }
}

/// A cover being chosen, with the new picture if it is a photo.
struct CoverDraft: Equatable {
    var cover = CoverInfo.firstPage
    /// Temporary file, copied into the notebook when it is saved.
    var photo: URL?

    private static let nextKey = "notation.nextCover"
    /// Cover proposed for a new notebook: another drawing and color each time.
    static var next: CoverDraft {
        let motifs = Covers.motifs.compactMap(Covers.design), i = UserDefaults.standard.integer(forKey: nextKey)
        guard !motifs.isEmpty else { return CoverDraft() }
        let design = motifs[i % motifs.count]
        guard !design.variants.isEmpty else { return CoverDraft() }
        // So that every drawing gets every color in the end.
        let v = (i + i / 12) % design.variants.count
        return CoverDraft(cover: CoverInfo(design: design.id, automatic: true, color: design.variants[v].color))
    }

    static func advance() {
        UserDefaults.standard.set((UserDefaults.standard.integer(forKey: nextKey) + 1) % 1000, forKey: nextKey)
    }
}
