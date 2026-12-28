import Metal
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

enum TextBoxAlign: String, Codable, CaseIterable, Identifiable {
    case left, center, right
    var id: String { rawValue }
    var title: String {
        switch self {
        case .left: return loc("Left")
        case .center: return loc("Center")
        case .right: return loc("Right")
        }
    }
    var symbol: String {
        switch self {
        case .left: return "text.alignleft"
        case .center: return "text.aligncenter"
        case .right: return "text.alignright"
        }
    }
    /// Left is the side where writing starts, for languages written the other way too.
    var paragraph: NSTextAlignment {
        switch self {
        case .left: return .natural
        case .center: return .center
        case .right: return .right
        }
    }
}

/// How text looks. Alignment and spacing are the same in a whole box.
struct TextStyle: Equatable, Hashable {
    var font = AppFont.system
    /// Page points.
    var size: CGFloat = 16
    /// 0xRRGGBBAA
    var color: UInt32 = 0x1C1C1EFF
    var align = TextBoxAlign.left
    var bold = false
    var italic = false
    var underline = false
    var strike = false
    /// Height of the lines: 1 is the font's own.
    var spacing: CGFloat = 1

    var uiFont: UIFont {
        let upright = font.font(size: size, weight: bold ? .bold : .regular)
        guard italic else { return upright }
        let slanted: UIFontDescriptor? = upright.fontDescriptor.withSymbolicTraits(upright.fontDescriptor.symbolicTraits.union(.traitItalic))
        return slanted.flatMap { UIFont.with($0, size: size) } ?? upright
    }

    /// Of the letters; those of the paragraph depend on all of it (`TextFormatting.dress`).
    var attributes: [NSAttributedString.Key: Any] {
        var out: [NSAttributedString.Key: Any] = [.boxStyle: self, .font: uiFont, .foregroundColor: UIColor(cgColor: PdfAssets.cgColor(color))]
        if underline { out[.underlineStyle] = NSUnderlineStyle.single.rawValue }
        if strike { out[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
        return out
    }

    /// Of a paragraph that starts like this.
    func paragraph(_ list: TextList?, lineHeight: CGFloat) -> NSParagraphStyle {
        let p = NSMutableParagraphStyle()
        p.alignment = align.paragraph
        p.lineSpacing = (spacing - 1) * lineHeight
        if list != nil { (p.firstLineHeadIndent, p.headIndent) = (indent, indent) }
        return p
    }

    /// Room for the bullet or the number before the lines of a list.
    var indent: CGFloat { (size * 1.7).rounded() }
}

enum TextList: String, CaseIterable, Identifiable {
    case bullet, number
    var id: String { rawValue }
    var title: String { self == .bullet ? loc("Bulleted List") : loc("Numbered List") }
    var symbol: String { self == .bullet ? "list.bullet" : "list.number" }
}

/// Part of a text in one style.
struct TextRun: Equatable, Hashable {
    /// UTF-16 units.
    var length: Int
    var style: TextStyle
}

/// Typed text on a page, as shown (see `TextBox` in the core).
struct TextBoxInfo: Equatable, Hashable, Identifiable {
    /// Empty until it is added to the notebook.
    var id = ""
    var page: String
    /// Where the text starts, in page points; it runs from there in the direction
    /// of `angle` and wraps at `width`.
    var origin: CGPoint
    var size: CGSize
    /// Clockwise, in radians.
    var angle: CGFloat = 0
    var text: String
    var style: TextStyle
    /// From the start of the text; what comes after them is in `style`.
    var runs: [TextRun] = []
    /// One for each paragraph; those missing are not in a list.
    var lists: [TextList?] = []

    /// Points of the box (from where the text starts) to page points.
    var toPage: CGAffineTransform { CGAffineTransform(translationX: origin.x, y: origin.y).rotated(by: angle) }

    var corners: [CGPoint] {
        [.zero, CGPoint(x: size.width, y: 0), CGPoint(x: size.width, y: size.height), CGPoint(x: 0, y: size.height)].map { $0.applying(toPage) }
    }

    /// Whether a page point is in the box, or closer to it than `slack`.
    func contains(_ p: CGPoint, slack: CGFloat) -> Bool {
        CGRect(origin: .zero, size: size).insetBy(dx: -slack, dy: -slack).contains(p.applying(toPage.inverted()))
    }

    /// The same text, looking the same.
    func isWritten(like other: TextBoxInfo) -> Bool {
        text == other.text && style == other.style && runs == other.runs && lists == other.lists
    }

    /// How far a wider box starts before the narrower one, for the text to stay.
    static func shift(_ more: CGFloat, _ align: TextBoxAlign) -> CGFloat {
        switch align {
        case .left: 0
        case .center: more / 2
        case .right: more
        }
    }

    /// As wide as given: its left edge, its middle or its right edge stays, as the
    /// text is aligned.
    func resized(width: CGFloat) -> TextBoxInfo {
        var box = self
        box.origin = CGPoint(x: -Self.shift(width - size.width, style.align), y: 0).applying(toPage)
        box.size.width = width
        return box
    }

    /// After scaling: many fonts space their letters differently at each size, so
    /// the width is adjusted a little for the lines to break where they did in `old`.
    func breakingLines(as old: TextBoxInfo) -> TextBoxInfo {
        let wanted = TextLayout(old).lineStarts
        for step in 0...12 {
            for factor in step == 0 ? [1] : [1 + CGFloat(step) / 100, 1 - CGFloat(step) / 100] {
                let layout = TextLayout(self, width: size.width * factor)
                guard layout.lineStarts == wanted else { continue }
                var box = resized(width: size.width * factor)
                box.size.height = layout.used.height
                return box
            }
        }
        var box = self
        box.size.height = TextLayout(self).used.height
        return box
    }

    /// The box is as wide as its text.
    var fitsText: Bool { text.isEmpty || abs(size.width - naturalWidth) < 2.5 }

    /// Without wrapping.
    var naturalWidth: CGFloat { TextLayout(self, width: nil).used.width }

    static let minWidth: CGFloat = 24

    /// How wide it can grow on its page: to the edge, a little less.
    func room(on paper: CGSize) -> CGFloat {
        let margin: CGFloat = 16
        var w = max(size.width, paper.width / 2)
        if abs(angle.remainder(dividingBy: 2 * .pi)) < 0.01 {
            let left = origin.x, right = left + size.width
            switch style.align {
            case .left: w = paper.width - margin - left
            case .center: w = 2 * min((left + right) / 2, paper.width - (left + right) / 2) - margin
            case .right: w = right - margin
            }
        }
        return max(w, size.width, Self.minWidth)
    }

    /// With all of its text changed.
    func formatted(_ format: TextFormat, on: Bool, paper: CGSize) -> TextBoxInfo {
        let s = attributed, all = NSRange(location: 0, length: s.length)
        TextFormatting.apply(format, on: on, to: s, in: all)
        let fitted = fitsText
        var box = self
        var end = style, list = trailingList
        TextFormatting.apply(format, on: on, to: &end)
        if case .list(let l) = format, trailingList != nil || text.isEmpty { list = l }
        box.take(s, trailing: list, style: end)
        if fitted { box = box.resized(width: min(box.naturalWidth + 1, room(on: paper))) }
        box.size.height = TextLayout(box).used.height
        return box
    }

    var isBlank: Bool { text.allSatisfy(\.isWhitespace) }

    // MARK: - Attributed text

    /// The list of the last line when nothing is on it: no letter there can have it.
    var trailingList: TextList? {
        guard text.isEmpty || text.hasSuffix("\n") else { return nil }
        let n = text.utf16.reduce(0) { $1 == 10 ? $0 + 1 : $0 }
        return lists.indices.contains(n) ? lists[n] : nil
    }

    var attributed: NSMutableAttributedString {
        let s = NSMutableAttributedString(string: text)
        var at = 0
        for run in runs + [TextRun(length: s.length, style: style)] {
            let n = min(run.length, s.length - at)
            guard n > 0 else { continue }
            s.addAttributes(run.style.attributes, range: NSRange(location: at, length: n))
            at += n
        }
        var i = 0
        TextFormatting.paragraphs(s, in: NSRange(location: 0, length: s.length)) { r in
            if lists.indices.contains(i), let list = lists[i] { s.addAttribute(.boxList, value: list.rawValue, range: r) }
            i += 1
        }
        TextFormatting.dress(s, in: NSRange(location: 0, length: s.length))
        return s
    }

    /// Takes over text and look. `other`: the style if there is no text.
    mutating func take(_ s: NSAttributedString, trailing: TextList?, style other: TextStyle) {
        text = s.string
        var found: [TextRun] = [], used: [TextStyle: Int] = [:]
        let all = NSRange(location: 0, length: s.length)
        s.enumerateAttribute(.boxStyle, in: all) { value, r, _ in
            let style = value as? TextStyle ?? other
            used[style, default: 0] += r.length
            if found.last?.style == style { found[found.count - 1].length += r.length } else { found.append(TextRun(length: r.length, style: style)) }
        }
        // The one most of the text has.
        let most = used.values.max() ?? 0
        style = found.first { used[$0.style] == most }?.style ?? other
        if found.last?.style == style { found.removeLast() }
        runs = found
        lists = []
        TextFormatting.paragraphs(s, in: all) { r in lists.append(TextFormatting.list(s, at: r.location)) }
        if s.length == 0 || s.string.hasSuffix("\n") { lists.append(trailing) }
        while let last = lists.last, last == nil { lists.removeLast() }
    }
}

extension TextBoxInfo: Codable {
    private enum Keys: String, CodingKey {
        case id, page, x, y, width, height, angle, text, font, size, color, align, bold, italic, underline, strike, spacing, runs, lists
    }

    /// What differs from the style of the box.
    private struct Run: Codable {
        /// Unicode code points.
        var length: Int
        var font: String?
        var size: Int?
        var color: String?
        var bold: Bool?
        var italic: Bool?
        var underline: Bool?
        var strike: Bool?
    }

    private static func hundredths(_ v: CGFloat) -> Int { Int((v * 100).rounded()) }
    private static func hex(_ color: UInt32) -> String { String(format: "#%08x", color) }
    private static func color(_ hex: String) -> UInt32 { UInt32(hex.trimmingCharacters(in: CharacterSet(charactersIn: "#")), radix: 16) ?? 0x1C1C1EFF }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        func length(_ key: Keys) throws -> CGFloat { CGFloat(try c.decode(Int.self, forKey: key)) / 100 }
        func flag(_ key: Keys) throws -> Bool { try c.decodeIfPresent(Bool.self, forKey: key) ?? false }
        id = try c.decode(String.self, forKey: .id)
        page = try c.decode(String.self, forKey: .page)
        origin = CGPoint(x: try length(.x), y: try length(.y))
        size = CGSize(width: try length(.width), height: try length(.height))
        angle = CGFloat(try c.decodeIfPresent(Int.self, forKey: .angle) ?? 0) / 18000 * .pi
        text = try c.decode(String.self, forKey: .text)
        let base = TextStyle(font: AppFont(rawValue: try c.decodeIfPresent(String.self, forKey: .font) ?? ""), size: try length(.size),
                             color: Self.color(try c.decode(String.self, forKey: .color)),
                             align: try c.decodeIfPresent(TextBoxAlign.self, forKey: .align) ?? .left,
                             bold: try flag(.bold), italic: try flag(.italic), underline: try flag(.underline), strike: try flag(.strike),
                             spacing: CGFloat(try c.decodeIfPresent(Int.self, forKey: .spacing) ?? 100) / 100)
        style = base
        lists = (try c.decodeIfPresent([String].self, forKey: .lists) ?? []).map { TextList(rawValue: $0) }
        var letters = text.unicodeScalars.makeIterator()
        for run in try c.decodeIfPresent([Run].self, forKey: .runs) ?? [] {
            var units = 0
            for _ in 0..<max(run.length, 0) {
                guard let u = letters.next() else { break }
                units += UTF16.width(u)
            }
            guard units > 0 else { continue }
            var s = base
            if let v = run.font { s.font = AppFont(rawValue: v) }
            if let v = run.size { s.size = CGFloat(v) / 100 }
            if let v = run.color { s.color = Self.color(v) }
            if let v = run.bold { s.bold = v }
            if let v = run.italic { s.italic = v }
            if let v = run.underline { s.underline = v }
            if let v = run.strike { s.strike = v }
            runs.append(TextRun(length: units, style: s))
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        func length(_ v: CGFloat, _ key: Keys) throws { try c.encode(Self.hundredths(v), forKey: key) }
        try c.encode(id, forKey: .id)
        try c.encode(page, forKey: .page)
        try length(origin.x, .x)
        try length(origin.y, .y)
        try length(size.width, .width)
        try length(size.height, .height)
        try c.encode((Int((angle / .pi * 18000).rounded()) % 36000 + 36000) % 36000, forKey: .angle)
        try c.encode(text, forKey: .text)
        try c.encode(style.font.rawValue, forKey: .font)
        try length(style.size, .size)
        try c.encode(Self.hex(style.color), forKey: .color)
        try c.encode(style.align, forKey: .align)
        for (on, key) in [(style.bold, Keys.bold), (style.italic, .italic), (style.underline, .underline), (style.strike, .strike)] {
            try c.encode(on, forKey: key)
        }
        try length(style.spacing, .spacing)
        try c.encode(lists.map { $0?.rawValue ?? "" }, forKey: .lists)

        func differs<T: Equatable>(_ a: T, _ b: T) -> T? { a == b ? nil : a }
        var at = text.utf16.startIndex
        try c.encode(runs.map { run in
            let end = text.utf16.index(at, offsetBy: run.length, limitedBy: text.utf16.endIndex) ?? text.utf16.endIndex
            defer { at = end }
            let s = run.style
            return Run(length: text.unicodeScalars.distance(from: at, to: end), font: differs(s.font, style.font)?.rawValue,
                       size: differs(Self.hundredths(s.size), Self.hundredths(style.size)), color: differs(s.color, style.color).map(Self.hex),
                       bold: differs(s.bold, style.bold), italic: differs(s.italic, style.italic),
                       underline: differs(s.underline, style.underline), strike: differs(s.strike, style.strike))
        }, forKey: .runs)
    }
}

/// Text laid out in lines. The editor uses the same classes, so that nothing moves
/// when editing starts or ends. Use each one from one thread at a time.
final class TextLayout {
    let storage: NSTextStorage
    let manager = NSLayoutManager()
    let container: NSTextContainer
    private let trailing: TextList?
    private let style: TextStyle

    /// Without `width` only the text's own line breaks count.
    init(_ box: TextBoxInfo, width: CGFloat?) {
        storage = NSTextStorage(attributedString: box.attributed)
        container = Self.container(width: width ?? 100_000)
        (trailing, style) = (box.trailingList, box.style)
        manager.addTextContainer(container)
        storage.addLayoutManager(manager)
    }

    convenience init(_ box: TextBoxInfo) { self.init(box, width: box.size.width) }

    static func container(width: CGFloat) -> NSTextContainer {
        let c = NSTextContainer(size: CGSize(width: width, height: .greatestFiniteMagnitude))
        c.lineFragmentPadding = 0
        return c
    }

    /// Covered by the text, with the bullets and numbers of lists.
    static func used(_ manager: NSLayoutManager, _ container: NSTextContainer) -> CGRect {
        manager.ensureLayout(for: container)
        var r = manager.usedRect(for: container)
        guard let s = manager.textStorage, s.length > 0 else { return r }
        var hasList = false
        s.enumerateAttribute(.boxList, in: NSRange(location: 0, length: s.length)) { v, _, stop in if v != nil { (hasList, stop.pointee) = (true, true) } }
        guard hasList else { return r }
        manager.enumerateLineFragments(forGlyphRange: manager.glyphRange(for: container)) { _, used, _, glyphs, _ in
            let i = manager.characterIndexForGlyph(at: glyphs.location)
            guard let p = s.attribute(.paragraphStyle, at: i, effectiveRange: nil) as? NSParagraphStyle, p.headIndent > 0 else { return }
            r = r.union(CGRect(x: used.minX - p.headIndent, y: used.minY, width: p.headIndent, height: used.height))
        }
        return r
    }

    var used: CGRect { Self.used(manager, container) }

    /// Where each line starts in the text.
    var lineStarts: [Int] {
        var out: [Int] = []
        manager.enumerateLineFragments(forGlyphRange: manager.glyphRange(for: container)) { [manager] _, _, _, glyphs, _ in
            out.append(manager.characterIndexForGlyph(at: glyphs.location))
        }
        return out
    }

    /// Draws in the current UIKit context, from the start of the text.
    func draw() {
        manager.drawGlyphs(forGlyphRange: manager.glyphRange(for: container), at: .zero)
        Self.drawMarkers(manager, container, trailing: trailing, style: style)
    }

    /// The bullets and numbers of lists. `trailing` and `style` are of the last line
    /// if nothing is on it.
    static func drawMarkers(_ manager: NSLayoutManager, _ container: NSTextContainer, trailing: TextList?, style: TextStyle) {
        guard let s = manager.textStorage else { return }
        var count = 0
        /// Before the text that starts at `x`.
        func draw(_ list: TextList?, _ style: TextStyle, x: CGFloat, baseline: (UIFont) -> CGFloat) {
            count = list == .number ? count + 1 : 0
            guard let list else { return }
            var plain = style
            (plain.underline, plain.strike) = (false, false)
            let font = plain.uiFont
            let marker = NSAttributedString(string: list == .bullet ? "•" : "\(count).", attributes: plain.attributes)
            marker.draw(at: CGPoint(x: x - style.size * 0.5 - marker.size().width, y: baseline(font) - font.ascender))
        }
        TextFormatting.paragraphs(s, in: NSRange(location: 0, length: s.length)) { r in
            let glyph = manager.glyphIndexForCharacter(at: r.location)
            let line = manager.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil), at = manager.location(forGlyphAt: glyph)
            // The place of a line break alone is not on the baseline.
            let isEmpty = s.mutableString.character(at: r.location) == 10
            draw(TextFormatting.list(s, at: r.location), TextFormatting.style(s, at: r.location) ?? style, x: line.minX + at.x) {
                line.minY + (isEmpty ? $0.ascender : at.y)
            }
        }
        if let trailing, s.length == 0 || s.string.hasSuffix("\n") {
            let y = s.length == 0 ? 0 : manager.extraLineFragmentRect.minY
            draw(trailing, style, x: emptyLineStart(style, trailing, width: container.size.width)) { y + $0.ascender }
        }
    }

    /// Where writing starts on a line without text.
    static func emptyLineStart(_ style: TextStyle, _ list: TextList?, width: CGFloat) -> CGFloat {
        let indent = list == nil ? 0 : style.indent
        switch style.align {
        case .left: return indent
        case .center: return (width + indent) / 2
        case .right: return width
        }
    }

    /// One rectangle for each line that part of the text is on.
    func rects(for range: NSRange) -> [CGRect] {
        guard NSMaxRange(range) <= storage.length else { return [] }
        var out: [CGRect] = []
        let glyphs = manager.glyphRange(forCharacterRange: range, actualCharacterRange: nil)
        manager.enumerateEnclosingRects(forGlyphRange: glyphs, withinSelectedGlyphRange: NSRange(location: NSNotFound, length: 0), in: container) { r, _ in
            out.append(r)
        }
        return out
    }
}

/// Text boxes drawn with Core Graphics.
enum TextDrawing {
    /// Draws in page points from the top-left corner of the page, `y` down.
    static func draw(_ texts: [TextBoxInfo], in ctx: CGContext) {
        UIGraphicsPushContext(ctx)
        for t in texts {
            ctx.saveGState()
            ctx.concatenate(t.toPage)
            TextLayout(t).draw()
            ctx.restoreGState()
        }
        UIGraphicsPopContext()
    }

    /// A transparent picture of what `draw` draws (`y` down, in points) of `region`.
    static func texture(region: CGRect, width: Int, height: Int, device: MTLDevice, draw: (CGContext) -> Void) -> MTLTexture? {
        guard width > 0, height > 0, width <= 16384, height <= 16384, let ctx = PdfAssets.bitmap(width: width, height: height) else { return nil }
        ctx.translateBy(x: 0, y: CGFloat(height))
        ctx.scaleBy(x: CGFloat(width) / region.width, y: -CGFloat(height) / region.height)
        ctx.translateBy(x: -region.minX, y: -region.minY)
        draw(ctx)
        return PdfAssets.texture(of: ctx, device: device)
    }
}

/// Textures of the text boxes on the canvas. Each has one of the whole box, sharp
/// at the present zoom unless that would take too much memory: then a second one
/// has the part in view. They are only made again when the view is at rest.
final class TextRasters {
    struct Raster {
        /// Covered area in points of the box.
        var rect: CGRect
        /// Pixels per point.
        var scale: CGFloat
        var texture: MTLTexture
    }

    private struct Entry {
        var box: TextBoxInfo
        var layout: TextLayout
        var whole: Raster?
        var detail: Raster?
    }

    /// Largest picture of a whole box, in pixels (4 bytes each).
    private static let wholePixels: CGFloat = 3_000_000

    private let device: MTLDevice
    private var entries: [String: Entry] = [:]

    init(device: MTLDevice) { self.device = device }

    func removeAll() { entries.removeAll() }

    func keep(_ ids: Set<String>) {
        if entries.contains(where: { !ids.contains($0.key) }) { entries = entries.filter { ids.contains($0.key) } }
    }

    /// `visible`: the part of the box in view, in its points; `phase`: where it
    /// starts, in pixels (nil if turned), so that texels and pixels coincide.
    func rasters(_ box: TextBoxInfo, scale: CGFloat, visible: CGRect, phase: CGPoint?, atRest: Bool) -> [Raster] {
        var e: Entry
        if let known = entries[box.id], known.box.isWritten(like: box), known.box.size.width == box.size.width {
            e = known
        } else {
            e = Entry(box: box, layout: TextLayout(box))
        }
        e.box = box
        // Letters can reach out of their line, and lines that could not be wrapped out of the box.
        let used = e.layout.used
        let pad = ([box.style.size] + box.runs.map(\.style.size)).max()! * 0.35
        let full = CGRect(x: 0, y: 0, width: max(box.size.width, used.maxX), height: used.maxY).insetBy(dx: -pad, dy: -pad)
        let wholeScale = min(scale, (Self.wholePixels / (full.width * full.height)).squareRoot())
        if e.whole == nil || (atRest && !Self.fits(e.whole, full, scale: wholeScale, phase: phase)) {
            e.whole = raster(e.layout, full, scale: wholeScale, phase: phase) ?? e.whole
        }
        if wholeScale > scale * 0.98 {
            e.detail = nil
        } else if atRest {
            let part = full.intersection(visible)
            if part.isEmpty {
                e.detail = nil
            } else if !Self.fits(e.detail, part, scale: scale, phase: phase) {
                e.detail = raster(e.layout, part, scale: scale, phase: phase)
            }
        } else if let d = e.detail, abs(d.scale - scale) > scale * 0.3 {
            e.detail = nil
        }
        entries[box.id] = e
        return [e.whole, e.detail].compactMap { $0 }
    }

    static func fits(_ r: Raster?, _ rect: CGRect, scale: CGFloat, phase: CGPoint?) -> Bool {
        guard let r, abs(r.scale - scale) < scale * 0.001, r.rect.insetBy(dx: -1.5 / scale, dy: -1.5 / scale).contains(rect) else { return false }
        guard let phase else { return true }
        let x = phase.x + r.rect.minX * scale, y = phase.y + r.rect.minY * scale
        return abs(x - x.rounded()) < 0.1 && abs(y - y.rounded()) < 0.1
    }

    private func raster(_ layout: TextLayout, _ rect: CGRect, scale: CGFloat, phase: CGPoint?) -> Raster? {
        Self.raster(rect, scale: scale, phase: phase, device: device) { _ in layout.draw() }
    }

    /// `draw`: in the points of what is drawn, also in the current UIKit context.
    static func raster(_ rect: CGRect, scale: CGFloat, phase: CGPoint?, device: MTLDevice, draw: (CGContext) -> Void) -> Raster? {
        let o = phase ?? .zero
        let x0 = (o.x + rect.minX * scale).rounded(.down), y0 = (o.y + rect.minY * scale).rounded(.down)
        let x1 = (o.x + rect.maxX * scale).rounded(.up), y1 = (o.y + rect.maxY * scale).rounded(.up)
        guard x1 > x0, y1 > y0 else { return nil }
        let r = CGRect(x: (x0 - o.x) / scale, y: (y0 - o.y) / scale, width: (x1 - x0) / scale, height: (y1 - y0) / scale)
        return TextDrawing.texture(region: r, width: Int(x1 - x0), height: Int(y1 - y0), device: device) { ctx in
            UIGraphicsPushContext(ctx)
            draw(ctx)
            UIGraphicsPopContext()
        }.map { Raster(rect: r, scale: scale, texture: $0) }
    }
}
