import Metal
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// A cell by the ids of its row and column: both can move meanwhile.
struct TableCellID: Hashable {
    var row: String
    var column: String
}

/// Rows and columns by their places, both ends included.
struct TableArea: Hashable {
    var rows: ClosedRange<Int>
    var columns: ClosedRange<Int>

    init(rows: ClosedRange<Int>, columns: ClosedRange<Int>) { (self.rows, self.columns) = (rows, columns) }

    init(_ a: TablePlace, _ b: TablePlace) {
        rows = min(a.row, b.row)...max(a.row, b.row)
        columns = min(a.column, b.column)...max(a.column, b.column)
    }

    var count: Int { rows.count * columns.count }
    func contains(_ p: TablePlace) -> Bool { rows.contains(p.row) && columns.contains(p.column) }
}

struct TablePlace: Hashable {
    var row: Int
    var column: Int

    /// `B3`
    var name: String { TableInfo.letters(column) + "\(row + 1)" }
}

/// Why a cell has no result (`ErrorKind` in the core).
enum TableError: String, Decodable {
    case syntax, name, reference, value, division, number, cycle
}

/// How a cell shows what is in it (`CellStyle` in the core).
struct CellStyle: Codable, Equatable, Hashable {
    enum Format: String, Codable { case auto, number, currency, percent, date, text }
    var format = Format.auto
    /// nil: as many as the format usually has.
    var decimals: Int?
    /// nil: numbers on the right.
    var align: TextBoxAlign?
    var bold = false

    private enum Keys: String, CodingKey { case format, decimals, align, bold }

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        format = try c.decodeIfPresent(Format.self, forKey: .format) ?? .auto
        decimals = try c.decodeIfPresent(Int.self, forKey: .decimals)
        align = try c.decodeIfPresent(TextBoxAlign.self, forKey: .align)
        bold = try c.decodeIfPresent(Bool.self, forKey: .bold) ?? false
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        try c.encode(format, forKey: .format)
        try c.encodeIfPresent(decimals, forKey: .decimals)
        try c.encodeIfPresent(align, forKey: .align)
        if bold { try c.encode(true, forKey: .bold) }
    }
}

/// How a cell looks with a text in it that may not be in the notebook yet (see `look.rs` in the core).
struct CellLook: Decodable, Equatable {
    enum Kind: String, Decodable { case empty, text, number, date, formula }
    enum Why: String, Decodable { case empty, zero, text, error }

    /// Cells named in a formula, and where, in UTF-16 units.
    struct Reference: Decodable, Equatable {
        var start: Int
        var length: Int
        var table: String
        /// The first and the last.
        var rows: [Int]
        var columns: [Int]

        var range: NSRange { NSRange(location: start, length: length) }
        var area: TableArea? {
            guard rows.count == 2, columns.count == 2, rows[0] <= rows[1], columns[0] <= columns[1] else { return nil }
            return TableArea(rows: rows[0]...rows[1], columns: columns[0]...columns[1])
        }
    }

    /// The cell an error comes from.
    struct Cause: Decodable, Equatable {
        var why: Why
        var table: String
        var row: String
        var column: String
        /// As a formula of the table names it.
        var name: String
    }

    var kind: Kind
    var result: String
    var error: TableError?
    var cause: Cause?
    var refs: [Reference]
    var style: CellStyle
    /// In use, also when it comes from what is calculated.
    var shown: CellStyle.Format
}

/// A table as it is drawn, on its page as shown (see `TableView` in the core).
struct TableInfo: Equatable, Hashable, Identifiable {
    enum Role: String, Decodable { case header, body, footer }

    struct Line: Equatable, Hashable {
        var id: String
        /// Page points.
        var size: CGFloat
        var role: Role
    }

    /// One that shows something.
    struct Cell: Equatable, Hashable {
        var row: Int
        var column: Int
        var text: String
        var error: TableError?
        var isFormula: Bool
        var align: TextBoxAlign
        var isBold: Bool
    }

    var id: String
    var page: String
    var name: String
    /// Its corner, in page points; rows go down and columns to the right from there, turned by `angle`.
    var origin: CGPoint
    /// Clockwise, in radians.
    var angle: CGFloat
    /// Lines and letters have been made larger by this much.
    var scale: CGFloat
    /// Of the letters, in page points.
    var letters: CGFloat
    private(set) var rows: [Line]
    private(set) var columns: [Line]
    /// Row by row.
    private(set) var cells: [Cell]
    /// Where each line starts, and the end of the last one.
    private(set) var top: [CGFloat]
    private(set) var left: [CGFloat]

    var size: CGSize { CGSize(width: left.last ?? 0, height: top.last ?? 0) }

    /// Points of the table (from its corner) to page points.
    var toPage: CGAffineTransform { CGAffineTransform(translationX: origin.x, y: origin.y).rotated(by: angle) }

    var corners: [CGPoint] {
        [.zero, CGPoint(x: size.width, y: 0), CGPoint(x: size.width, y: size.height), CGPoint(x: 0, y: size.height)].map { $0.applying(toPage) }
    }

    func contains(_ p: CGPoint, slack: CGFloat = 0) -> Bool {
        CGRect(origin: .zero, size: size).insetBy(dx: -slack, dy: -slack).contains(p.applying(toPage.inverted()))
    }

    // MARK: - Cells

    private static func line(at v: CGFloat, in starts: [CGFloat]) -> Int {
        var (low, high) = (0, starts.count - 1)
        while high - low > 1 {
            let mid = (low + high) / 2
            if starts[mid] <= v { low = mid } else { high = mid }
        }
        return low
    }

    /// The cell at a point of the page, or the nearest one.
    func place(at p: CGPoint) -> TablePlace {
        let q = p.applying(toPage.inverted())
        return TablePlace(row: Self.line(at: q.y, in: top), column: Self.line(at: q.x, in: left))
    }

    /// The rows and columns that part of the table is on.
    func lines(in r: CGRect) -> TableArea {
        TableArea(rows: Self.line(at: r.minY, in: top)...max(Self.line(at: r.minY, in: top), Self.line(at: r.maxY, in: top)),
                  columns: Self.line(at: r.minX, in: left)...max(Self.line(at: r.minX, in: left), Self.line(at: r.maxX, in: left)))
    }

    /// In points of the table.
    func rect(_ a: TableArea) -> CGRect {
        let rows = a.rows.clamped(to: 0...max(self.rows.count - 1, 0)), columns = a.columns.clamped(to: 0...max(self.columns.count - 1, 0))
        return CGRect(x: left[columns.lowerBound], y: top[rows.lowerBound], width: left[columns.upperBound + 1] - left[columns.lowerBound],
                      height: top[rows.upperBound + 1] - top[rows.lowerBound])
    }

    func rect(_ p: TablePlace) -> CGRect { rect(TableArea(p, p)) }

    /// The first of a row in `cells`, or of the next one that has any.
    private func firstCell(row: Int) -> Int {
        var (low, high) = (0, cells.count)
        while low < high {
            let mid = (low + high) / 2
            if cells[mid].row < row { low = mid + 1 } else { high = mid }
        }
        return low
    }

    func cells(in rows: ClosedRange<Int>) -> ArraySlice<Cell> { cells[firstCell(row: rows.lowerBound)..<firstCell(row: rows.upperBound + 1)] }

    func cell(_ p: TablePlace) -> Cell? { cells(in: p.row...p.row).first { $0.column == p.column } }

    func id(_ p: TablePlace) -> TableCellID? {
        guard rows.indices.contains(p.row), columns.indices.contains(p.column) else { return nil }
        return TableCellID(row: rows[p.row].id, column: columns[p.column].id)
    }

    func place(_ id: TableCellID) -> TablePlace? {
        guard let row = rows.firstIndex(where: { $0.id == id.row }), let column = columns.firstIndex(where: { $0.id == id.column }) else { return nil }
        return TablePlace(row: row, column: column)
    }

    var headerRows: Int { rows.prefix { $0.role == .header }.count }
    var headerColumns: Int { columns.prefix { $0.role == .header }.count }
    var footerRows: Int { rows.reversed().prefix { $0.role == .footer }.count }

    /// `A`, `B`… `Z`, `AA`…
    static func letters(_ column: Int) -> String {
        var (n, out) = (column + 1, "")
        while n > 0 {
            out = String(UnicodeScalar(UInt8(65 + (n - 1) % 26))) + out
            n = (n - 1) / 26
        }
        return out
    }

    // MARK: - Changes that are only shown

    private static func starts(_ lines: [Line]) -> [CGFloat] {
        var out: [CGFloat] = [0]
        out.reserveCapacity(lines.count + 1)
        for l in lines { out.append(out[out.count - 1] + l.size) }
        return out
    }

    /// While a line is being made larger, by hand or to write in it.
    func with(row: Int, height: CGFloat) -> TableInfo {
        guard rows.indices.contains(row) else { return self }
        var t = self
        t.rows[row].size = height
        t.top = Self.starts(t.rows)
        return t
    }

    func with(column: Int, width: CGFloat) -> TableInfo {
        guard columns.indices.contains(column) else { return self }
        var t = self
        t.columns[column].size = width
        t.left = Self.starts(t.columns)
        return t
    }

    /// While all of it is being made larger or smaller.
    func with(widths x: CGFloat, heights y: CGFloat) -> TableInfo {
        var t = self
        for i in t.columns.indices { t.columns[i].size *= x }
        for i in t.rows.indices { t.rows[i].size *= y }
        (t.left, t.top) = (Self.starts(t.columns), Self.starts(t.rows))
        return t
    }

    /// With `n` more lines like the last one that is not a total, or without the last `-n`.
    func with(more n: Int, columns isColumns: Bool) -> TableInfo {
        var t = self
        let end = isColumns ? columns.count : rows.count - footerRows
        guard end > 0, end + n > 0 else { return self }
        func change(_ lines: inout [Line]) {
            if n < 0 { lines.removeSubrange((end + n)..<end) } else {
                let last = lines[end - 1]
                lines.insert(contentsOf: (0..<n).map { Line(id: "+\($0)", size: last.size, role: last.role) }, at: end)
            }
        }
        if isColumns {
            change(&t.columns)
            t.cells.removeAll { $0.column >= t.columns.count }
            t.left = Self.starts(t.columns)
        } else {
            change(&t.rows)
            t.cells = cells.compactMap { c in
                guard c.row >= end + min(n, 0) else { return c }
                guard c.row >= end else { return nil }
                var c = c
                c.row += n
                return c
            }
            t.top = Self.starts(t.rows)
        }
        return t
    }

    /// One not in any notebook yet.
    static func blank(rows: Int, columns: Int, width: CGFloat, page: String, at origin: CGPoint, name: String) -> TableInfo {
        TableInfo(id: "", page: page, name: name, origin: origin, angle: 0, scale: 1, letters: 12,
                  rows: (0..<rows).map { Line(id: "\($0)", size: rowHeight, role: $0 == 0 && rows > 1 ? .header : .body) },
                  columns: (0..<columns).map { Line(id: "\($0)", size: width / CGFloat(columns), role: .body) }, cells: [])
    }

    /// Of new rows (`DEFAULT_HEIGHT` in the core).
    static let rowHeight: CGFloat = 24

    private init(id: String, page: String, name: String, origin: CGPoint, angle: CGFloat, scale: CGFloat, letters: CGFloat, rows: [Line], columns: [Line], cells: [Cell]) {
        (self.id, self.page, self.name, self.origin, self.angle, self.scale, self.letters) = (id, page, name, origin, angle, scale, letters)
        (self.rows, self.columns, self.cells) = (rows, columns, cells)
        (top, left) = (Self.starts(rows), Self.starts(columns))
    }

    // MARK: - Text

    /// What can be searched, cell by cell. Results of formulas too, not their errors.
    var searched: [Cell] { cells.filter { $0.error == nil } }

    /// To be read out of the app: the name, then a line for each row, with tabs.
    var plainText: String {
        var out = name
        var row = -1, column = 0
        for c in cells {
            if c.row != row { (out, row, column) = (out + "\n", c.row, 0) }
            while column < c.column { (out, column) = (out + "\t", column + 1) }
            out += c.text
        }
        return out
    }
}

extension TableInfo: Decodable {
    private enum Keys: String, CodingKey { case id, page, name, x, y, angle, scale, size, rows, columns, cells }

    private struct RawLine: Decodable {
        var id: String
        var size: Int
        var role: Role
    }

    private struct RawCell: Decodable {
        var row: Int
        var column: Int
        var text: String
        var error: TableError?
        var formula: Bool?
        var align: TextBoxAlign
        var bold: Bool?
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let scale = CGFloat(try c.decode(Int.self, forKey: .scale)) / 1000
        func length(_ v: Int) -> CGFloat { CGFloat(v) / 100 }
        func lines(_ key: Keys) throws -> [Line] {
            try c.decode([RawLine].self, forKey: key).map { Line(id: $0.id, size: length($0.size) * scale, role: $0.role) }
        }
        self.init(id: try c.decode(String.self, forKey: .id), page: try c.decode(String.self, forKey: .page), name: try c.decode(String.self, forKey: .name),
                  origin: CGPoint(x: length(try c.decode(Int.self, forKey: .x)), y: length(try c.decode(Int.self, forKey: .y))),
                  angle: CGFloat(try c.decodeIfPresent(Int.self, forKey: .angle) ?? 0) / 18000 * .pi, scale: scale,
                  letters: length(try c.decode(Int.self, forKey: .size)) * scale, rows: try lines(.rows), columns: try lines(.columns),
                  cells: try c.decode([RawCell].self, forKey: .cells).map {
                      Cell(row: $0.row, column: $0.column, text: $0.text, error: $0.error, isFormula: $0.formula ?? false, align: $0.align, isBold: $0.bold ?? false)
                  })
    }
}

/// Tables drawn with Core Graphics, for the canvas, pictures and PDFs.
enum TableDrawing {
    /// The colors of a table on some paper (0xRRGGBB).
    struct Colors: Equatable {
        var paper, ink, header, footer, heads, line, strongLine, faint, error: UInt32

        init(paper: UInt32) {
            func mix(_ over: UInt32, _ t: Double) -> UInt32 {
                [16, 8, 0].reduce(0) { sum, s in
                    let a = Double(paper >> s & 255), b = Double(over >> s & 255)
                    return sum | UInt32((a + (b - a) * t).rounded()) << s
                }
            }
            let isDark = [16, 8, 0].reduce(0) { $0 + Int(paper >> $1 & 255) } < 360
            self.paper = paper
            ink = isDark ? 0xF2F2F4 : 0x1C1C1E
            let slate: UInt32 = isDark ? 0xFFFFFF : 0x3A5A62
            (header, footer, heads) = (mix(slate, 0.1), mix(slate, 0.045), mix(slate, 0.06))
            (line, strongLine, faint) = (mix(slate, 0.26), mix(slate, 0.56), mix(isDark ? 0xFFFFFF : 0x1E2833, 0.66))
            error = isDark ? 0xFF8A80 : 0xB3261E
        }

        static func cg(_ rgb: UInt32) -> CGColor { PdfAssets.cgColor(rgb << 8 | 0xFF) }
    }

    /// Space between the name and the first row.
    static let nameGap: CGFloat = 6
    static func padding(_ t: TableInfo) -> CGFloat { min(7 * t.scale, t.letters * 0.6) }
    static func corner(_ t: TableInfo) -> CGFloat { 5 * t.scale }
    static func nameFont(_ t: TableInfo) -> UIFont { .systemFont(ofSize: 13 * t.scale, weight: .semibold) }

    static func font(_ t: TableInfo, bold: Bool) -> UIFont {
        // Digits of the same width: the numbers of a column stand one under the other.
        .monospacedDigitSystemFont(ofSize: t.letters, weight: bold ? .semibold : .regular)
    }

    /// Room for the numbers of the rows and the letters of the columns, while it is in use.
    static func heads(_ t: TableInfo) -> CGSize { CGSize(width: t.rows.count > 99 ? 28 * t.scale : 22 * t.scale, height: 16 * t.scale) }

    /// Of the name, in points of the table.
    static func nameRect(_ t: TableInfo, heads: Bool = false) -> CGRect {
        let size = NSAttributedString(string: t.name, attributes: [.font: nameFont(t)]).size(), room = heads ? Self.heads(t) : .zero
        return CGRect(x: -room.width, y: -size.height - nameGap * t.scale - room.height, width: size.width, height: size.height)
    }

    /// All it takes, with its name, in points of the table.
    static func outline(_ t: TableInfo, heads: Bool = false) -> CGRect {
        let room = heads ? Self.heads(t) : .zero
        let whole = CGRect(x: -room.width, y: -room.height, width: t.size.width + room.width, height: t.size.height + room.height)
        return whole.union(nameRect(t, heads: heads)).insetBy(dx: -2 * t.scale, dy: -2 * t.scale)
    }

    static func isBold(_ t: TableInfo, _ cell: TableInfo.Cell) -> Bool {
        cell.isBold || t.rows[cell.row].role != .body || t.columns[cell.column].role != .body
    }

    /// In points from the top-left corner of the page, `y` down.
    static func draw(_ tables: [TableInfo], paper: UInt32, in ctx: CGContext) {
        UIGraphicsPushContext(ctx)
        for t in tables {
            ctx.saveGState()
            ctx.concatenate(t.toPage)
            draw(t, colors: Colors(paper: paper >> 8), in: ctx)
            ctx.restoreGState()
        }
        UIGraphicsPopContext()
    }

    /// In the current context too, in points of the table. Only what is in the clip is drawn.
    /// `heads`: with the names of rows and columns, those of `area` in the color `accent`.
    static func draw(_ t: TableInfo, colors: Colors, heads: Bool = false, area: TableArea? = nil, accent: UInt32 = 0, in ctx: CGContext) {
        let grid = CGRect(origin: .zero, size: t.size), room = heads ? Self.heads(t) : .zero
        let whole = CGRect(x: -room.width, y: -room.height, width: grid.width + room.width, height: grid.height + room.height)
        let clip = ctx.boundingBoxOfClipPath
        let name = nameRect(t, heads: heads)
        if clip.intersects(name) {
            NSAttributedString(string: t.name, attributes: [.font: nameFont(t), .foregroundColor: UIColor(cgColor: Colors.cg(colors.ink))]).draw(at: name.origin)
        }
        guard clip.intersects(whole), !t.rows.isEmpty, !t.columns.isEmpty else { return }
        let seen = t.lines(in: clip.intersection(whole).intersection(grid.insetBy(dx: -room.width - 1, dy: -room.height - 1)))
        let round = min(corner(t), whole.width / 2, whole.height / 2)
        let border = CGPath(roundedRect: whole, cornerWidth: round, cornerHeight: round, transform: nil)

        ctx.saveGState()
        ctx.addPath(border)
        ctx.clip()
        let (headed, foot, sides) = (t.headerRows, t.rows.count - t.footerRows, t.headerColumns)
        func fill(_ color: UInt32, _ r: CGRect) {
            guard !r.isEmpty else { return }
            ctx.setFillColor(Colors.cg(color))
            ctx.fill(r)
        }
        fill(colors.paper, grid)
        fill(colors.header, CGRect(x: 0, y: t.top[headed], width: t.left[sides], height: t.size.height - t.top[headed]))
        fill(colors.footer, CGRect(x: 0, y: t.top[foot], width: t.size.width, height: t.size.height - t.top[foot]))
        fill(colors.header, CGRect(x: 0, y: 0, width: t.size.width, height: t.top[headed]))
        if heads {
            fill(colors.heads, CGRect(x: whole.minX, y: whole.minY, width: whole.width, height: room.height))
            fill(colors.heads, CGRect(x: whole.minX, y: whole.minY, width: room.width, height: whole.height))
            func label(_ text: String, _ r: CGRect, isIn: Bool) {
                let font = UIFont.monospacedDigitSystemFont(ofSize: min(10.5 * t.scale, r.height * 0.8), weight: isIn ? .bold : .medium)
                let s = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: UIColor(cgColor: Colors.cg(isIn ? accent : colors.faint))]), size = s.size()
                s.draw(at: CGPoint(x: r.midX - size.width / 2, y: r.midY - size.height / 2))
            }
            for c in seen.columns { label(TableInfo.letters(c), CGRect(x: t.left[c], y: -room.height, width: t.left[c + 1] - t.left[c], height: room.height), isIn: area?.columns.contains(c) ?? false) }
            for r in seen.rows { label("\(r + 1)", CGRect(x: -room.width, y: t.top[r], width: room.width, height: t.top[r + 1] - t.top[r]), isIn: area?.rows.contains(r) ?? false) }
        }

        for cell in t.cells(in: seen.rows) where seen.columns.contains(cell.column) { draw(cell, of: t, colors: colors, in: ctx) }

        func lines(_ color: UInt32, _ width: CGFloat, _ body: () -> Void) {
            ctx.setStrokeColor(Colors.cg(color))
            ctx.setLineWidth(width * t.scale)
            ctx.beginPath()
            body()
            ctx.strokePath()
        }
        func across(_ y: CGFloat) {
            ctx.move(to: CGPoint(x: max(whole.minX, clip.minX - 1), y: y))
            ctx.addLine(to: CGPoint(x: min(whole.maxX, clip.maxX + 1), y: y))
        }
        func down(_ x: CGFloat) {
            ctx.move(to: CGPoint(x: x, y: max(whole.minY, clip.minY - 1)))
            ctx.addLine(to: CGPoint(x: x, y: min(whole.maxY, clip.maxY + 1)))
        }
        lines(colors.line, 0.5) {
            for i in seen.rows where (i > 0 || heads) && i != headed && i != foot { across(t.top[i]) }
            for i in seen.columns where (i > 0 || heads) && i != sides { down(t.left[i]) }
        }
        lines(colors.strongLine, 1) {
            for i in Set([headed, foot]) where i > 0 && i < t.rows.count { across(t.top[i]) }
            if sides > 0, sides < t.columns.count { down(t.left[sides]) }
        }
        ctx.restoreGState()
        ctx.addPath(border)
        ctx.setStrokeColor(Colors.cg(colors.strongLine))
        ctx.setLineWidth(t.scale)
        ctx.strokePath()
    }

    private static func attributes(_ font: UIFont, _ color: UInt32, _ align: TextBoxAlign) -> [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.alignment = align.paragraph
        p.lineBreakMode = .byWordWrapping
        return [.font: font, .foregroundColor: UIColor(cgColor: Colors.cg(color)), .paragraphStyle: p]
    }

    private static func draw(_ cell: TableInfo.Cell, of t: TableInfo, colors: Colors, in ctx: CGContext) {
        let r = t.rect(TablePlace(row: cell.row, column: cell.column)), pad = padding(t)
        let room = r.insetBy(dx: pad, dy: 0)
        guard room.width > 1, r.height > 1 else { return }
        var font = font(t, bold: isBold(t, cell) || cell.error != nil)
        let color = cell.error == nil ? colors.ink : colors.error
        var text = NSAttributedString(string: cell.text, attributes: attributes(font, color, cell.align))
        var size = text.size()
        let isWhole = cell.align == .right || cell.isFormula || cell.error != nil || cell.text.allSatisfy { !$0.isWhitespace }
        var lines = false
        if size.width > room.width {
            if isWhole, !cell.text.contains(" ") {
                // A number with a part missing would be read as another one.
                let smaller = room.width / size.width
                if smaller >= 0.7 {
                    font = font.withSize(font.pointSize * smaller * 0.99)
                    text = NSAttributedString(string: cell.text, attributes: attributes(font, color, cell.align))
                } else {
                    let mark = NSAttributedString(string: "#", attributes: attributes(font, colors.faint, cell.align))
                    let isText = cell.text.contains { $0.isLetter } && cell.error == nil
                    if !isText { text = NSAttributedString(string: String(repeating: "#", count: max(1, Int(room.width / mark.size().width))), attributes: attributes(font, colors.faint, cell.align)) }
                    lines = isText
                }
                size = text.size()
            } else {
                lines = true
            }
        } else {
            lines = cell.text.contains("\n")
        }
        if lines {
            let line = font.lineHeight
            let shown = max(1, ((r.height - 2) / line).rounded(.down)) * line
            let needed = height(of: text, width: room.width)
            ctx.saveGState()
            ctx.clip(to: r)
            let height = min(needed, shown)
            let box = CGRect(x: room.minX, y: r.midY - height / 2, width: room.width, height: height + 0.5)
            text.draw(with: box, options: [.usesLineFragmentOrigin, .truncatesLastVisibleLine], context: nil)
            ctx.restoreGState()
        } else {
            let x: CGFloat
            switch cell.align {
            case .left: x = room.minX
            case .center: x = room.midX - size.width / 2
            case .right: x = room.maxX - size.width
            }
            text.draw(at: CGPoint(x: x, y: r.midY - size.height / 2))
        }
    }

    private static func height(of text: NSAttributedString, width: CGFloat) -> CGFloat {
        text.boundingRect(with: CGSize(width: width, height: .greatestFiniteMagnitude), options: [.usesLineFragmentOrigin], context: nil).height.rounded(.up)
    }

    /// How high a row has to be to show a cell on more lines; nil if it is one line, or it fits.
    static func neededHeight(_ cell: TableInfo.Cell, of t: TableInfo) -> CGFloat? {
        guard cell.error == nil, cell.text.contains(where: \.isWhitespace) else { return nil }
        let r = t.rect(TablePlace(row: cell.row, column: cell.column)), font = font(t, bold: isBold(t, cell))
        let text = NSAttributedString(string: cell.text, attributes: attributes(font, 0, cell.align))
        let needed = height(of: text, width: r.width - 2 * padding(t))
        return needed > font.lineHeight * 1.5 && needed + 6 * t.scale > r.height ? needed + 8 * t.scale : nil
    }
}

/// Textures of the tables on the canvas, made again when the view is at rest like those of the
/// text boxes: one of the whole table, and one of the part in view if that would be too large.
final class TableRasters {
    /// How a table is drawn now.
    struct Look: Equatable {
        var table: TableInfo
        var colors: TableDrawing.Colors
        /// With the names of rows and columns.
        var hasHeads = false
        var area: TableArea?
        var accent: UInt32 = 0
        /// Where a new one would go.
        var isGhost = false

        /// The same picture, also somewhere else on the page.
        func isDrawn(like other: Look) -> Bool {
            var l = other
            (l.table.origin, l.table.angle, l.table.page) = (table.origin, table.angle, table.page)
            return l == self
        }
    }

    private struct Entry {
        var look: Look
        var whole: TextRasters.Raster?
        var detail: TextRasters.Raster?
    }

    private static let wholePixels: CGFloat = 3_000_000
    /// A texture can not have longer sides, and one of many rows is long.
    private static let wholeSide: CGFloat = 8000

    private let device: MTLDevice
    private var entries: [String: Entry] = [:]

    init(device: MTLDevice) { self.device = device }

    func removeAll() { entries.removeAll() }

    func keep(_ ids: Set<String>) {
        if entries.contains(where: { !ids.contains($0.key) }) { entries = entries.filter { ids.contains($0.key) } }
    }

    /// See `TextRasters.rasters`.
    func rasters(_ look: Look, scale: CGFloat, visible: CGRect, phase: CGPoint?, atRest: Bool) -> [TextRasters.Raster] {
        let id = look.table.id
        var e = entries[id].flatMap { $0.look.isDrawn(like: look) ? $0 : nil } ?? Entry(look: look)
        e.look = look
        let full = TableDrawing.outline(look.table, heads: look.hasHeads)
        let wholeScale = min(scale, (Self.wholePixels / (full.width * full.height)).squareRoot(), Self.wholeSide / max(full.width, full.height))
        if e.whole == nil || (atRest && !TextRasters.fits(e.whole, full, scale: wholeScale, phase: phase)) {
            e.whole = raster(look, full, scale: wholeScale, phase: phase) ?? e.whole
        }
        if wholeScale > scale * 0.98 {
            e.detail = nil
        } else if atRest || e.detail == nil {
            let part = full.intersection(visible)
            if part.isEmpty {
                e.detail = nil
            } else if !TextRasters.fits(e.detail, part, scale: scale, phase: phase) {
                e.detail = raster(look, part, scale: scale, phase: phase)
            }
        } else if let d = e.detail, abs(d.scale - scale) > scale * 0.3 {
            e.detail = nil
        }
        entries[id] = e
        // Drawn over each other the edges, that are not opaque, would look blurred.
        if let d = e.detail, d.rect.insetBy(dx: -0.01, dy: -0.01).contains(full.intersection(visible)) { return [d] }
        return [e.whole, e.detail].compactMap { $0 }
    }

    private func raster(_ look: Look, _ rect: CGRect, scale: CGFloat, phase: CGPoint?) -> TextRasters.Raster? {
        TextRasters.raster(rect, scale: scale, phase: phase, device: device) { ctx in
            if look.isGhost {
                ctx.setAlpha(0.45)
                ctx.beginTransparencyLayer(auxiliaryInfo: nil)
            }
            TableDrawing.draw(look.table, colors: look.colors, heads: look.hasHeads, area: look.area, accent: look.accent, in: ctx)
            if look.isGhost { ctx.endTransparencyLayer() }
        }
    }
}
