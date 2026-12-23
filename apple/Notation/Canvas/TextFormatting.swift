#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

extension NSAttributedString.Key {
    /// A `TextStyle`; fonts, colors and the rest are derived from it.
    static let boxStyle = NSAttributedString.Key("notation.style")
    /// Raw value of a `TextList`, on whole paragraphs.
    static let boxList = NSAttributedString.Key("notation.list")
}

/// A change of how text looks.
enum TextFormat: Equatable {
    case font(AppFont)
    case size(CGFloat)
    case bigger, smaller
    case color(UInt32)
    /// On, or off if all of the text has it already.
    case bold, italic, underline, strike
    // Of the whole box.
    case align(TextBoxAlign)
    case spacing(CGFloat)
    // Of the paragraphs.
    case list(TextList?)

    static let sizes: [CGFloat] = [8, 10, 12, 14, 16, 18, 20, 24, 28, 36, 48, 64, 96]
    static let spacings: [CGFloat] = [1, 1.15, 1.5, 2]
    static let sizeRange: ClosedRange<CGFloat> = 6...288

    /// Whether it is the same setting, whatever its value.
    func isSameKind(as other: TextFormat) -> Bool {
        switch (self, other) {
        case (.font, .font), (.size, .size), (.color, .color), (.spacing, .spacing): return true
        default: return false
        }
    }
}

/// How the selected text looks: font, size and color as at its start; what can be
/// on or off is on if all of it has it.
struct TextLook: Equatable {
    var style: TextStyle
    var list: TextList?

    /// What a format that can be on or off does here.
    func turnsOn(_ format: TextFormat) -> Bool {
        switch format {
        case .bold: return !style.bold
        case .italic: return !style.italic
        case .underline: return !style.underline
        case .strike: return !style.strike
        default: return true
        }
    }

    mutating func add(_ other: TextStyle) {
        style.bold = style.bold && other.bold
        style.italic = style.italic && other.italic
        style.underline = style.underline && other.underline
        style.strike = style.strike && other.strike
    }
}

/// Reads and changes text with `boxStyle` and `boxList`.
enum TextFormatting {
    static func style(_ s: NSAttributedString, at i: Int) -> TextStyle? {
        i >= 0 && i < s.length ? s.attribute(.boxStyle, at: i, effectiveRange: nil) as? TextStyle : nil
    }

    static func list(_ s: NSAttributedString, at i: Int) -> TextList? {
        guard i >= 0, i < s.length, let raw = s.attribute(.boxList, at: i, effectiveRange: nil) as? String else { return nil }
        return TextList(rawValue: raw)
    }

    /// The paragraphs that `range` touches, each with its line break. An empty last
    /// line is not one of them.
    static func paragraphs(_ s: NSAttributedString, in range: NSRange, _ body: (NSRange) -> Void) {
        let text = s.string as NSString
        var at = paragraph(text, at: range.location).location
        repeat {
            let r = paragraph(text, at: at)
            guard r.length > 0 else { return }
            body(r)
            at = NSMaxRange(r)
        } while at < NSMaxRange(range)
    }

    /// Only a line feed ends a paragraph, as in the file.
    static func paragraph(_ text: NSString, at i: Int) -> NSRange {
        let before = text.range(of: "\n", options: .backwards, range: NSRange(location: 0, length: min(i, text.length)))
        let start = before.location == NSNotFound ? 0 : NSMaxRange(before)
        let after = text.range(of: "\n", range: NSRange(location: start, length: text.length - start))
        return NSRange(location: start, length: (after.location == NSNotFound ? text.length : NSMaxRange(after)) - start)
    }

    static func look(_ s: NSAttributedString, in range: NSRange) -> TextLook? {
        guard range.length > 0, let first = style(s, at: range.location) else { return nil }
        var look = TextLook(style: first, list: list(s, at: range.location))
        s.enumerateAttribute(.boxStyle, in: range) { value, _, _ in if let style = value as? TextStyle { look.add(style) } }
        return look
    }

    static func apply(_ format: TextFormat, on: Bool, to style: inout TextStyle) {
        func clamped(_ v: CGFloat) -> CGFloat { min(max(v, TextFormat.sizeRange.lowerBound), TextFormat.sizeRange.upperBound) }
        switch format {
        case .font(let f): style.font = f
        case .size(let v): style.size = clamped(v)
        case .bigger, .smaller:
            let step: CGFloat = style.size < (format == .bigger ? 24 : 24.01) ? 1 : style.size < (format == .bigger ? 48 : 48.01) ? 2 : 4
            style.size = clamped(style.size.rounded() + (format == .bigger ? step : -step))
        case .color(let c): style.color = c
        case .bold: style.bold = on
        case .italic: style.italic = on
        case .underline: style.underline = on
        case .strike: style.strike = on
        case .align(let a): style.align = a
        case .spacing(let v): style.spacing = v
        case .list: break
        }
    }

    /// `range` counts for the letters: alignment and spacing change in all of the
    /// text, lists in the paragraphs it touches.
    static func apply(_ format: TextFormat, on: Bool, to s: NSMutableAttributedString, in range: NSRange) {
        var range = range
        let all = NSRange(location: 0, length: s.length)
        switch format {
        case .align, .spacing: range = all
        case .list(let list):
            paragraphs(s, in: range) { r in
                if let list { s.addAttribute(.boxList, value: list.rawValue, range: r) } else { s.removeAttribute(.boxList, range: r) }
            }
            dress(s, in: range)
            return
        default: break
        }
        guard range.length > 0 else { return }
        var changes: [(NSRange, TextStyle)] = []
        s.enumerateAttribute(.boxStyle, in: range) { value, r, _ in
            guard var style = value as? TextStyle else { return }
            apply(format, on: on, to: &style)
            changes.append((r, style))
        }
        for (r, style) in changes { restyle(s, style, in: r) }
        dress(s, in: range)
    }

    static func restyle(_ s: NSMutableAttributedString, _ style: TextStyle, in r: NSRange) {
        s.removeAttribute(.underlineStyle, range: r)
        s.removeAttribute(.strikethroughStyle, range: r)
        s.addAttributes(style.attributes, range: r)
    }

    /// Gives the paragraphs that `range` touches their indents and line heights,
    /// where they are not right yet.
    static func dress(_ s: NSMutableAttributedString, in range: NSRange) {
        paragraphs(s, in: range) { r in
            guard let first = style(s, at: r.location) else { return }
            var lineHeight: CGFloat = 0
            if first.spacing != 1 {
                s.enumerateAttribute(.boxStyle, in: r) { value, _, _ in
                    if let style = value as? TextStyle { lineHeight = max(lineHeight, style.uiFont.lineHeight) }
                }
            }
            let wanted = first.paragraph(list(s, at: r.location), lineHeight: lineHeight)
            var known = NSRange()
            if let now = s.attribute(.paragraphStyle, at: r.location, longestEffectiveRange: &known, in: r) as? NSParagraphStyle,
               known == r, now == wanted { return }
            s.addAttribute(.paragraphStyle, value: wanted, range: r)
        }
    }

    /// The word that has `i` inside, not at its ends.
    static func word(_ s: NSAttributedString, around i: Int) -> NSRange? {
        let text = s.string as NSString
        guard i > 0, i < text.length else { return nil }
        var found: NSRange?
        text.enumerateSubstrings(in: paragraph(text, at: i), options: [.byWords, .substringNotRequired]) { _, r, _, stop in
            if r.location < i, i < NSMaxRange(r) { found = r }
            if r.location >= i { stop.pointee = true }
        }
        return found
    }
}
