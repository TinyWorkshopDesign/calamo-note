import Foundation
import NotationCoreFFI
import SwiftUI

// Swift wrapper over the Rust core's C ABI (core/notation-ffi/include/notation_core.h).

enum PageTemplate: String, Codable, CaseIterable, Identifiable {
    case blank, lined, grid, dotted, genkoyoshi, vertical
    var id: String { rawValue }
    var index: UInt32 {
        switch self {
        case .blank: return UInt32(NT_TEMPLATE_BLANK)
        case .lined: return UInt32(NT_TEMPLATE_LINED)
        case .grid: return UInt32(NT_TEMPLATE_GRID)
        case .dotted: return UInt32(NT_TEMPLATE_DOTTED)
        case .genkoyoshi: return UInt32(NT_TEMPLATE_GENKOYOSHI)
        case .vertical: return UInt32(NT_TEMPLATE_VERTICAL)
        }
    }
    var title: String {
        switch self {
        case .blank: return loc("Blank")
        case .lined: return loc("Lined")
        case .grid: return loc("Grid")
        case .dotted: return loc("Dotted")
        case .genkoyoshi: return loc("Genkō Yōshi")
        case .vertical: return loc("Vertical Lines")
        }
    }
    var symbol: String {
        switch self {
        case .blank: return "doc"
        case .lined: return "line.3.horizontal"
        case .grid: return "squareshape.split.3x3"
        case .dotted: return "circle.grid.3x3"
        case .genkoyoshi: return "rectangle.split.3x3"
        case .vertical: return "rectangle.split.3x1"
        }
    }
}

struct PaperInfo: Decodable, Equatable, Hashable {
    var width: CGFloat
    var height: CGFloat
    /// 0xRRGGBBAA.
    var color: UInt32
    /// Ruling spacing in points, 0 = template default.
    var spacing: CGFloat

    static let a4 = PaperInfo(width: 595, height: 842, color: 0xFFFFFFFF, spacing: 0)

    var size: CGSize { CGSize(width: width, height: height) }
    var isLandscape: Bool { width > height }

    init(width: CGFloat, height: CGFloat, color: UInt32, spacing: CGFloat) {
        self.width = width
        self.height = height
        self.color = color
        self.spacing = spacing
    }

    private enum Keys: String, CodingKey { case width, height, color, spacing }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        width = try c.decode(CGFloat.self, forKey: .width)
        height = try c.decode(CGFloat.self, forKey: .height)
        spacing = try c.decodeIfPresent(CGFloat.self, forKey: .spacing) ?? 0
        let hex = try c.decode(String.self, forKey: .color).trimmingCharacters(in: CharacterSet(charactersIn: "#"))
        color = UInt32(hex, radix: 16) ?? 0xFFFFFFFF
    }
}

/// Imported document page under the ink: package-relative path, 0-based page.
struct BackgroundInfo: Decodable, Equatable, Hashable {
    var asset: String
    var page: Int
    /// Clockwise quarter turns (0...3) it is shown with, those of its notebook page.
    var turns = 0

    private enum CodingKeys: String, CodingKey { case asset, page }
}

struct PageInfo: Decodable, Identifiable, Equatable {
    var id: String
    var template: PageTemplate
    var revision: UInt64
    var strokeCount: Int
    /// Changes with the handwriting; 0 if there is none.
    var ink: UInt64
    /// Clockwise quarter turns (0...3) it is shown with.
    var turns: Int
    /// As shown: width and height are swapped if the page is on its side.
    var paper: PaperInfo
    var background: BackgroundInfo?
    /// Typed text, in drawing order.
    var texts: [TextBoxInfo]
    /// In drawing order, under the texts. `CoreNotebook.info` fills it.
    var tables: [TableInfo] = []
    /// Changes with how the tables look, not with the rest of the page.
    var tablesRevision: UInt64
    /// Whether there are tables, also before they are in `tables`.
    fileprivate var hasTables: Bool

    /// Whether there is anything to draw over the paper or the document.
    var isWritten: Bool { strokeCount > 0 || !texts.isEmpty || !tables.isEmpty }
    /// Whether there may be text to search.
    var hasSearchableText: Bool { background != nil || !texts.isEmpty || !tables.isEmpty || ink != 0 }

    /// Tables are compared by their revision: they can have thousands of cells.
    static func == (a: PageInfo, b: PageInfo) -> Bool {
        a.revision == b.revision && a.tablesRevision == b.tablesRevision && a.id == b.id && a.tables.count == b.tables.count && a.template == b.template
            && a.strokeCount == b.strokeCount && a.ink == b.ink && a.turns == b.turns && a.paper == b.paper && a.background == b.background && a.texts == b.texts
    }

    /// To be shown with white paper in another color (0xRRGGBB); never what is saved or exported.
    func toned(_ paperTone: UInt32?) -> PageInfo {
        guard let paperTone, background == nil, paper.color == 0xFFFFFFFF else { return self }
        var out = self
        out.paper.color = paperTone << 8 | 0xFF
        return out
    }

    private enum Keys: String, CodingKey { case id, template, revision, strokeCount, ink, paper, rotation, background, texts, tables, tablesRevision }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        id = try c.decode(String.self, forKey: .id)
        template = try c.decode(PageTemplate.self, forKey: .template)
        revision = try c.decode(UInt64.self, forKey: .revision)
        strokeCount = try c.decode(Int.self, forKey: .strokeCount)
        ink = try c.decode(UInt64.self, forKey: .ink)
        turns = try c.decode(Int.self, forKey: .rotation) / 90
        paper = try c.decode(PaperInfo.self, forKey: .paper)
        background = try c.decodeIfPresent(BackgroundInfo.self, forKey: .background)
        background?.turns = turns
        texts = try c.decodeIfPresent([TextBoxInfo].self, forKey: .texts) ?? []
        tablesRevision = try c.decodeIfPresent(UInt64.self, forKey: .tablesRevision) ?? 0
        hasTables = !(try c.decodeIfPresent([String].self, forKey: .tables) ?? []).isEmpty
    }
}

/// Strokes of a page that make a line of writing.
struct InkLine {
    /// The same as long as the line is.
    var key: UInt64
    /// Typical height of its letters.
    var height: CGFloat
    /// Points of the page as shown.
    var strokes: [[CGPoint]]
}

struct NotebookInfo: Decodable, Equatable {
    var id: String
    var title: String
    /// Folder the notebook is listed in ("" = none).
    var folder: String
    var cover: CoverInfo
    var created: Int64
    var modified: Int64
    /// When it was deleted (0 = it is not), and from when it can be removed for good.
    var deleted: Int64
    var expires: Int64
    var favorite: Bool
    var pages: [PageInfo]
    var canUndo: Bool
    var canRedo: Bool
    var revision: UInt64

    var modifiedDate: Date { Date(timeIntervalSince1970: TimeInterval(modified) / 1000) }
    var isDeleted: Bool { deleted != 0 }
    var expiryDate: Date { Date(timeIntervalSince1970: TimeInterval(expires) / 1000) }
    var createdDate: Date { Date(timeIntervalSince1970: TimeInterval(created) / 1000) }
}

/// A text of the app in the language of the device: the key is the English one.
func loc(_ text: String.LocalizationValue) -> String { String(localized: text) }

/// With one digit after the comma, or the point.
func decimal(_ value: CGFloat) -> String { Double(value).formatted(.number.precision(.fractionLength(1))) }

struct CoreError: LocalizedError {
    var message: String
    var errorDescription: String? { message }

    static func last() -> CoreError {
        // The messages of the core are in English; those people can meet are translated.
        CoreError(message: loc(String.LocalizationValue(String(cString: nt_last_error()))))
    }
}

/// Must match NT_TOOL_* in notation_core.h.
enum InkTool: UInt32, CaseIterable, Identifiable {
    case pen = 0
    case highlighter = 1
    case ballpoint = 2
    case fountain = 3
    case brush = 4
    case pencil = 5

    var id: UInt32 { rawValue }

    var title: String {
        switch self {
        case .pen: return loc("Felt Pen")
        case .highlighter: return loc("Highlighter")
        case .ballpoint: return loc("Ballpoint")
        case .fountain: return loc("Fountain Pen")
        case .brush: return loc("Brush Pen")
        case .pencil: return loc("Pencil")
        }
    }

    var symbol: String {
        switch self {
        case .pen: return "scribble.variable"
        case .highlighter: return "highlighter"
        case .ballpoint: return "pencil.line"
        case .fountain: return "pencil.tip"
        case .brush: return "paintbrush.pointed"
        case .pencil: return "pencil"
        }
    }

    /// Drawn for the app; types of pen without a drawing of their own have a symbol of the system.
    var glyph: String? {
        switch self {
        case .pen: return "GlyphFelt"
        case .fountain: return "GlyphPen"
        case .pencil: return "GlyphPencil"
        case .highlighter: return "GlyphHighlighter"
        case .ballpoint, .brush: return nil
        }
    }
}

/// RGBA color as 0xRRGGBBAA.
struct InkStyle: Equatable {
    var tool: InkTool
    var color: UInt32
    var width: Float
    var dash: LineDash = .solid
    /// Highlighter: width follows pressure.
    var pressure = false

    var ffi: NtStyle {
        NtStyle(tool: tool.rawValue, color: color, width: width, dash: dash.rawValue, flags: pressure ? 1 : 0)
    }
}

/// Line pattern (NtStyle.dash).
enum LineDash: UInt32, CaseIterable, Identifiable {
    case solid = 0, dashed = 1, dotted = 2
    var id: UInt32 { rawValue }
    var title: String {
        switch self {
        case .solid: return loc("Solid")
        case .dashed: return loc("Dashed")
        case .dotted: return loc("Dotted")
        }
    }
    var symbol: String {
        switch self {
        case .solid: return "line.diagonal"
        case .dashed: return "line.3.horizontal.decrease"
        case .dotted: return "ellipsis"
        }
    }
}

typealias InkSample = NtSample

enum Core {
    static let pageWidth = CGFloat(nt_page_width())
    static let pageHeight = CGFloat(nt_page_height())
    static let packageExtension = String(cString: nt_package_extension())

    static func takeString(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { nt_string_free(p) }
        return String(cString: p)
    }

    static func decode<T: Decodable>(_ type: T.Type, _ json: String?) -> T? { json.flatMap { try? JSONDecoder().decode(type, from: Data($0.utf8)) } }

    static func json(_ value: some Encodable) -> String { (try? JSONEncoder().encode(value)).flatMap { String(data: $0, encoding: .utf8) } ?? "" }

    /// How the core reads and writes numbers, dates and formulas for this person: the language of
    /// the app, and the region of the system.
    static let locale: String = {
        let now = Locale.current
        var date = DateFormatter.dateFormat(fromTemplate: "dMMyyyy", options: 0, locale: now) ?? "dd/MM/yyyy"
        date = date.replacingOccurrences(of: "'", with: "")
        // Only the order and what stands between: the core writes them in two and four digits.
        let short = date.reduce(into: "") { out, c in
            let c = Character(c.lowercased())
            if out.last != c, "dmy/.-".contains(c) { out.append(c) }
        }
        var trimmed = short
        while let last = trimmed.last, !"dmy".contains(last) { trimmed.removeLast() }
        let group = now.groupingSeparator ?? ","
        return json(["language": Bundle.main.preferredLocalizations.first ?? "en", "decimal": now.decimalSeparator ?? ".", "group": group, "date": trimmed])
    }()

    /// Between the arguments of a function.
    static let argumentSeparator = (Locale.current.decimalSeparator ?? ".") == "," ? ";" : ","
    static let decimalSeparator = Locale.current.decimalSeparator ?? "."

    /// Names of the functions, in English and in the language of the app.
    static let functions: [(english: String, name: String)] =
        (decode([[String]].self, takeString(nt_table_functions(locale))) ?? []).filter { $0.count == 2 }.map { ($0[0], $0[1]) }

    static func decodeInfo(_ json: String?) -> NotebookInfo? {
        guard let data = json?.data(using: .utf8) else { return nil }
        return try? JSONDecoder().decode(NotebookInfo.self, from: data)
    }

    /// Adds a notebook package to another place, or to the same notebook there.
    /// Returns why it could not; nil: all of it is there.
    static func mergePackage(_ from: URL, into: URL) -> String? {
        nt_package_merge(from.path, into.path) ? nil : CoreError.last().localizedDescription
    }

    /// Adds text recognized in a notebook to the log of a device (`recognized.rs`). How
    /// much of it was new, -1: error; with `onlyLook` nothing is written.
    static func addRecognized(_ json: String, to package: URL, device: String, onlyLook: Bool) -> Int32 {
        nt_recognized_add(package.path, device, json, onlyLook)
    }

    /// Title, pages and dates of a notebook package without keeping it open.
    static func summary(at url: URL) -> NotebookInfo? {
        try? CoreNotebook.open(at: url, device: "reader").info
    }

    static func templateMesh(_ template: PageTemplate) -> CoreMesh {
        CoreMesh(nt_template_mesh(template.index, nt_page_width(), nt_page_height()))
    }

    /// Page background (edge, paper, ruling) for a page.
    static func paperMesh(_ template: PageTemplate, _ paper: PaperInfo) -> CoreMesh {
        CoreMesh(nt_paper_mesh(template.index, Float(paper.width), Float(paper.height), paper.color, Float(paper.spacing)))
    }

    static func polylineMesh(_ points: [CGPoint], width: CGFloat, dash: CGFloat, gap: CGFloat, color: UInt32) -> CoreMesh {
        let xy = points.flatMap { [Float($0.x), Float($0.y)] }
        return xy.withUnsafeBufferPointer {
            CoreMesh(nt_polyline_mesh($0.baseAddress, points.count, Float(width), Float(dash), Float(gap), color))
        }
    }

    /// A stroke that belongs to no notebook, as it would be drawn on a page.
    static func strokeMesh(_ samples: [InkSample], style: InkStyle) -> CoreMesh {
        samples.withUnsafeBufferPointer { CoreMesh(nt_stroke_mesh($0.baseAddress, $0.count, style.ffi)) }
    }

    static let selectionPadding = CGFloat(NT_SELECTION_PADDING)
    static let handleRadius = CGFloat(NT_HANDLE_RADIUS)
    static let rotateHandleOffset = CGFloat(NT_ROTATE_HANDLE_OFFSET)

    static func ringMesh(x: Float, y: Float, radius: Float, width: Float, color: UInt32) -> CoreMesh {
        CoreMesh(nt_ring_mesh(x, y, radius, width, color))
    }
}

/// A triangle mesh owned by the core. Vertices are `NtVertex` (16 bytes).
final class CoreMesh {
    private let raw: UnsafeMutablePointer<NtMesh>

    init(_ raw: UnsafeMutablePointer<NtMesh>!) {
        self.raw = raw
    }

    deinit { nt_mesh_free(raw) }

    var vertexCount: Int { raw.pointee.vertex_count }
    var indexCount: Int { raw.pointee.index_count }
    var isEmpty: Bool { indexCount == 0 }
    var vertexBytes: UnsafeRawPointer? { UnsafeRawPointer(raw.pointee.vertices) }
    var indexBytes: UnsafeRawPointer? { UnsafeRawPointer(raw.pointee.indices) }
    static let vertexStride = MemoryLayout<NtVertex>.stride

    /// Triangles of a paper mesh after its first three rectangles (edge and paper).
    var rulingPath: Path {
        var path = Path()
        let v = raw.pointee.vertices, i = raw.pointee.indices
        guard let v, let i else { return path }
        func point(_ k: Int) -> CGPoint { CGPoint(x: CGFloat(v[Int(i[k])].x), y: CGFloat(v[Int(i[k])].y)) }
        for t in stride(from: 18, to: indexCount - 2, by: 3) {
            path.addLines([point(t), point(t + 1), point(t + 2)])
            path.closeSubpath()
        }
        return path
    }
}

/// An open notebook in the core. Not thread safe: use from the main thread.
final class CoreNotebook {
    private let raw: OpaquePointer

    init(_ raw: OpaquePointer) {
        self.raw = raw
    }

    deinit { nt_notebook_free(raw) }

    static func create(at url: URL, device: String, id: String, title: String, template: PageTemplate) throws -> CoreNotebook {
        guard let p = nt_notebook_create(url.path, device, id, title, template.index) else { throw CoreError.last() }
        return CoreNotebook(p)
    }

    static func open(at url: URL, device: String) throws -> CoreNotebook {
        guard let p = nt_notebook_open(url.path, device) else { throw CoreError.last() }
        return CoreNotebook(p)
    }

    /// For the list: also a secure notebook that is locked. Of that only title, folder, cover,
    /// favorite and deletion are known, and can be changed.
    static func openListed(at url: URL, device: String) throws -> CoreNotebook {
        guard let p = nt_notebook_open_listed(url.path, device) else { throw CoreError.last() }
        return CoreNotebook(p)
    }

    var isLocked: Bool { nt_notebook_is_locked(raw) }
    /// The list shows something else while this secure notebook is locked, as one written
    /// by an older version.
    var isListingOld: Bool { nt_notebook_is_listing_old(raw) }
    /// Corrects that. True if there was something to correct.
    @discardableResult
    func updateListing() -> Bool { nt_notebook_update_listing(raw) }

    var info: NotebookInfo {
        guard var info = Core.decodeInfo(Core.takeString(nt_notebook_info_json(raw))) else {
            fatalError("core returned invalid notebook info")
        }
        for i in info.pages.indices where info.pages[i].hasTables { info.pages[i].tables = tables(info.pages[i]) }
        return info
    }

    /// Those decoded last, by page: a stroke changes the page and not them.
    private var knownTables: [String: (key: TablesKey, tables: [TableInfo])] = [:]
    private struct TablesKey: Equatable {
        var revision: UInt64
        var turns: Int
        var paper: CGSize
    }

    private func tables(_ page: PageInfo) -> [TableInfo] {
        let key = TablesKey(revision: page.tablesRevision, turns: page.turns, paper: page.paper.size)
        if let known = knownTables[page.id], known.key == key { return known.tables }
        let now = Core.decode([TableInfo].self, Core.takeString(nt_tables_json(raw, page.id, Core.locale))) ?? []
        knownTables[page.id] = (key, now)
        return now
    }

    var revision: UInt64 { nt_notebook_revision(raw) }
    var hasPending: Bool { nt_notebook_has_pending(raw) }

    /// Merges operations written by other devices. Returns true if anything changed.
    func reload() throws -> Bool {
        let r = nt_notebook_reload(raw)
        if r < 0 { throw CoreError.last() }
        return r == 1
    }

    func secureRecovery(saving: Bool) throws {
        let root = URL.applicationSupportDirectory.appendingPathComponent("Notation Recovery", isDirectory: true)
        if !nt_notebook_secure_recovery(raw, root.path, saving) { throw CoreError.last() }
    }

    func flush() throws {
        if nt_notebook_flush(raw) != 0 { throw CoreError.last() }
    }

    func setTitle(_ title: String) { nt_notebook_set_title(raw, title) }
    func setFolder(_ folder: String) { nt_notebook_set_folder(raw, folder) }
    func setDeleted(_ date: Date?) { nt_notebook_set_deleted(raw, date.map { UInt64($0.timeIntervalSince1970 * 1000) } ?? 0) }
    func setFavorite(_ favorite: Bool) { nt_notebook_set_favorite(raw, favorite) }
    func setCover(_ cover: CoverInfo) { _ = nt_notebook_set_cover(raw, cover.json) }

    @discardableResult
    func addPage(_ template: PageTemplate) -> String? { Core.takeString(nt_notebook_add_page(raw, template.index)) }

    /// Inserts a page after `after` (nil: first); nil template copies the previous page's.
    @discardableResult
    func addPage(after: String?, template: PageTemplate?) -> String? {
        Core.takeString(nt_notebook_add_page_after(raw, after, template.map { Int32($0.index) } ?? -1))
    }

    /// One page per document page after `after` (nil: first); returns the first new page id.
    @discardableResult
    func insertDocumentPages(after: String?, asset: String, sizes: [CGSize]) -> String? {
        let flat = sizes.flatMap { [Float($0.width), Float($0.height)] }
        return flat.withUnsafeBufferPointer {
            Core.takeString(nt_notebook_insert_document_pages(raw, after, asset, $0.baseAddress, sizes.count))
        }
    }

    @discardableResult
    func movePage(_ page: String, to index: Int) -> Bool { nt_notebook_move_page(raw, page, index) }

    @discardableResult
    func duplicatePage(_ page: String) -> String? { Core.takeString(nt_notebook_duplicate_page(raw, page)) }

    /// Paper of a page, or of all pages when `page` is nil.
    @discardableResult
    func setPaper(_ paper: PaperInfo, page: String?) -> Bool {
        nt_notebook_set_paper(raw, page, Float(paper.width), Float(paper.height), paper.color, Float(paper.spacing))
    }

    /// Turns a page with its ink by clockwise quarter turns, or all pages of its document.
    @discardableResult
    func rotatePage(_ page: String, by quarterTurns: Int, wholeDocument: Bool) -> Bool {
        nt_notebook_rotate_page(raw, page, Int32(quarterTurns), wholeDocument)
    }

    @discardableResult
    func setTemplate(_ template: PageTemplate, page: String) -> Bool { nt_notebook_set_page_template(raw, page, template.index) }

    @discardableResult
    func deletePage(_ page: String) -> Bool { nt_notebook_delete_page(raw, page) }

    @discardableResult
    func undo() -> Bool { nt_notebook_undo(raw) }

    @discardableResult
    func redo() -> Bool { nt_notebook_redo(raw) }

    func beginGroup() { nt_notebook_begin_group(raw) }
    func endGroup() { nt_notebook_end_group(raw) }

    func erase(page: String, from a: CGPoint, to b: CGPoint, radius: CGFloat, partial: Bool) -> Bool {
        nt_notebook_erase(raw, page, Float(a.x), Float(a.y), Float(b.x), Float(b.y), Float(radius), partial)
    }

    func beginStroke(page: String, style: InkStyle) -> Bool { nt_stroke_begin(raw, page, style.ffi) }

    func addSamples(_ samples: [InkSample]) {
        samples.withUnsafeBufferPointer { nt_stroke_add(raw, $0.baseAddress, $0.count) }
    }

    func setPredicted(_ samples: [InkSample]) {
        samples.withUnsafeBufferPointer { nt_stroke_predict(raw, $0.baseAddress, $0.count) }
    }

    @discardableResult
    func endStroke() -> Bool { nt_stroke_end(raw) }

    #if PENCIL_DIAGNOSTICS
    func endStrokeMeasured() -> Double? {
        let length = nt_stroke_end_measured(raw)
        return length >= 0 ? length : nil
    }
    #endif

    func cancelStroke() { nt_stroke_cancel(raw) }

    /// Snaps the live stroke to a clean shape; false if it is not one.
    func snapStroke() -> Bool { nt_stroke_snap(raw) }

    func activeMesh() -> CoreMesh { CoreMesh(nt_stroke_active_mesh(raw)) }

    /// The handwriting of a page, split in lines for text recognition.
    func inkLines(_ page: String) -> [InkLine] {
        guard let raw = nt_notebook_ink_lines(raw, page) else { return [] }
        defer { nt_ink_lines_free(raw) }
        let all = raw.pointee
        var stroke = 0, point = 0
        return (0..<all.line_count).map { i in
            let line = all.lines[i]
            let strokes = (0..<Int(line.stroke_count)).map { _ in
                let from = point
                point += Int(all.point_counts[stroke])
                stroke += 1
                return (from..<point).map { CGPoint(x: CGFloat(all.xy[2 * $0]), y: CGFloat(all.xy[2 * $0 + 1])) }
            }
            return InkLine(key: line.key, height: CGFloat(line.height), strokes: strokes)
        }
    }

    func pageMesh(_ page: String) -> CoreMesh { CoreMesh(nt_notebook_page_mesh(raw, page)) }

    // MARK: Text

    private static func json(_ box: TextBoxInfo) -> String? { (try? JSONEncoder().encode(box)).flatMap { String(data: $0, encoding: .utf8) } }

    /// Adds a text box to its page; returns its id.
    func addText(_ box: TextBoxInfo) -> String? { Self.json(box).flatMap { Core.takeString(nt_text_add(raw, $0)) } }
    /// Changes the text box with the same id. False if it was the same.
    @discardableResult
    func updateText(_ box: TextBoxInfo) -> Bool { Self.json(box).map { nt_text_update(raw, $0) } ?? false }
    @discardableResult
    func deleteText(_ id: String) -> Bool { nt_text_delete(raw, id) }

    /// Ids of the text boxes in the selection.
    var selectedTexts: Set<String> {
        guard let json = Core.takeString(nt_selection_texts(raw)) else { return [] }
        return (try? JSONDecoder().decode(Set<String>.self, from: Data(json.utf8))) ?? []
    }

    // MARK: Tables

    /// Returns its id; nil if there are too many tables, rows or columns.
    func addTable(page: String, at p: CGPoint, width: CGFloat, rows: Int, columns: Int, name: String) -> String? {
        Core.takeString(nt_table_add(raw, page, Float(p.x), Float(p.y), Float(width), rows, columns, name))
    }

    /// Returns the name it got, with a number if there is another table with the same.
    @discardableResult
    func renameTable(_ id: String, _ name: String) -> String? { Core.takeString(nt_table_rename(raw, id, name)) }

    /// Formulas of other tables that read these.
    func tableReaders(_ ids: [String]) -> Int { nt_table_readers(raw, Core.json(ids)) }
    @discardableResult
    func deleteTable(_ id: String) -> Bool { nt_table_delete(raw, id) }

    /// Adds rows or columns beside another, or after the last one that is not a total. Returns their ids.
    @discardableResult
    func insertLines(_ table: String, columns: Bool, beside line: String?, after: Bool, count: Int = 1) -> [String] {
        Core.decode([String].self, Core.takeString(nt_table_insert(raw, table, columns, line, after, count))) ?? []
    }

    @discardableResult
    func removeLines(_ table: String, columns: Bool, _ lines: [String]) -> Bool { nt_table_remove(raw, table, columns, Core.json(lines)) }
    @discardableResult
    func moveLine(_ table: String, columns: Bool, _ line: String, to: Int) -> Bool { nt_table_move(raw, table, columns, line, to) }

    /// `size`: page points, as shown in a table made larger by `scale`.
    @discardableResult
    func setLineSize(_ table: String, columns: Bool, _ line: String, _ size: CGFloat, scale: CGFloat) -> Bool {
        nt_table_set_line_size(raw, table, columns, line, Int32((size / scale * 100).rounded()))
    }

    /// More of them in one step to undo. Higher rows push down the tables under this one; false if there is no room for all.
    @discardableResult
    func setLineSizes(_ table: String, columns: Bool, _ sizes: [(line: String, size: CGFloat)], scale: CGFloat) -> Bool {
        let list = sizes.map { [$0.line, Int32(($0.size / scale * 100).rounded())] as [Any] }
        guard let data = try? JSONSerialization.data(withJSONObject: list), let json = String(data: data, encoding: .utf8) else { return false }
        return nt_table_set_line_sizes(raw, table, columns, json)
    }

    /// How much higher a table can get, in page points, with nothing leaving the page.
    func tableRoom(_ table: String) -> CGFloat { CGFloat(nt_table_room(raw, table)) }

    /// How many lines at the start are headers, and how many at the end are totals.
    @discardableResult
    func setSections(_ table: String, columns: Bool, headers: Int, footers: Int) -> Bool { nt_table_set_sections(raw, table, columns, headers, footers) }

    /// Writes in some cells, as typed, in one step to undo. False if nothing changed.
    @discardableResult
    func writeCells(_ table: String, _ cells: [(cell: TableCellID, text: String)]) -> Bool {
        nt_table_write(raw, table, Core.json(cells.map { [$0.cell.row, $0.cell.column, $0.text] }), Core.locale)
    }

    /// What is written in a cell, to change it.
    func cellInput(_ table: String, _ cell: TableCellID) -> String {
        Core.takeString(nt_table_input(raw, table, cell.row, cell.column, Core.locale)) ?? ""
    }

    /// How a cell would look with a text in it.
    func cellLook(_ table: String, _ cell: TableCellID, text: String) -> CellLook? {
        Core.decode(CellLook.self, Core.takeString(nt_table_look(raw, table, cell.row, cell.column, text, Core.locale)))
    }

    /// How a cell, or an area by two corners, is written in a formula of the table `from`.
    func cellReference(from: String, to table: String, _ a: TableCellID, _ b: TableCellID) -> String? {
        let corners = a == b ? [a] : [a, b]
        return Core.takeString(nt_table_reference(raw, from, table, Core.json(corners.map { [$0.row, $0.column] })))
    }

    /// Copies a cell to others; references move along.
    @discardableResult
    func fillCells(_ table: String, from: TableCellID, to: [TableCellID]) -> Bool {
        nt_table_fill(raw, table, Core.json([from.row, from.column]), Core.json(to.map { [$0.row, $0.column] }))
    }

    /// Those where rows and columns cross, for `pasteCells`.
    func copyCells(_ table: String, rows: [String], columns: [String]) -> String? {
        Core.takeString(nt_table_copy(raw, table, Core.json(rows), Core.json(columns)))
    }

    /// Puts copied cells from one on. `isCut`: the formulas that read them read the new ones.
    func pasteCells(_ table: String, at cell: TableCellID, _ cells: String, isCut: Bool) -> Bool {
        nt_table_paste(raw, table, Core.json([cell.row, cell.column]), cells, isCut)
    }

    @discardableResult
    func setCellStyle(_ table: String, _ cells: [TableCellID], _ style: CellStyle?) -> Bool {
        nt_table_set_style(raw, table, Core.json(cells.map { [$0.row, $0.column] }), style.map(Core.json))
    }

    @discardableResult
    func setColumnStyle(_ table: String, _ column: String, _ style: CellStyle) -> Bool { nt_table_set_column_style(raw, table, column, Core.json(style)) }

    /// Ids of the tables in the selection.
    var selectedTables: Set<String> { Core.decode(Set<String>.self, Core.takeString(nt_selection_tables(raw))) ?? [] }
    @discardableResult
    /// `itself` and what is drawn on it: strokes that are on it for the most part. False if there is nothing of that.
    func selectTable(_ id: String, itself: Bool = true, ink: Bool = false) -> Bool { nt_select_table(raw, id, itself, ink) }

    // MARK: Selection

    private static func flat(_ points: [CGPoint]) -> [Float] {
        points.flatMap { [Float($0.x), Float($0.y)] }
    }

    /// Selects the strokes and text boxes mostly inside the lasso (page coordinates).
    /// With `extend` they join the selection.
    func selectLasso(page: String, points: [CGPoint], extend: Bool = false) -> Int {
        let xy = Self.flat(points)
        return xy.withUnsafeBufferPointer { nt_select_lasso(raw, page, $0.baseAddress, points.count, extend) }
    }

    /// Selects the topmost thing within `radius` of a point; with `extend` adds it to
    /// the selection or takes it out. False if there is none.
    @discardableResult
    func select(at p: CGPoint, radius: CGFloat, page: String, extend: Bool) -> Bool {
        nt_select_at(raw, page, Float(p.x), Float(p.y), Float(radius), extend)
    }

    func clearSelection() { nt_selection_clear(raw) }
    var selectionCount: Int { nt_selection_count(raw) }
    var selectionPage: String? { Core.takeString(nt_selection_page(raw)) }

    /// Bounds of the selection before the live transform (page coordinates).
    var selectionBounds: CGRect? {
        var b = [Float](repeating: 0, count: 4)
        guard nt_selection_bounds(raw, &b) else { return nil }
        return CGRect(x: CGFloat(b[0]), y: CGFloat(b[1]), width: CGFloat(b[2] - b[0]), height: CGFloat(b[3] - b[1]))
    }

    func setSelectionTransform(_ t: CGAffineTransform) {
        nt_selection_set_transform(raw, Float(t.a), Float(t.b), Float(t.c), Float(t.d), Float(t.tx), Float(t.ty))
    }

    func selectionMesh() -> CoreMesh { CoreMesh(nt_selection_mesh(raw)) }
    func selectionOutlineMesh(zoom: CGFloat) -> CoreMesh { CoreMesh(nt_selection_outline_mesh(raw, Float(zoom))) }
    @discardableResult func commitSelection() -> Bool { nt_selection_commit(raw) }
    @discardableResult func deleteSelection() -> Bool { nt_selection_delete(raw) }
    @discardableResult func recolorSelection(_ rgba: UInt32) -> Bool { nt_selection_recolor(raw, rgba) }
    func copySelection() -> String? { Core.takeString(nt_selection_copy(raw)) }

    @discardableResult
    func paste(json: String, page: String, at p: CGPoint) -> Int {
        nt_selection_paste(raw, page, json, Float(p.x), Float(p.y))
    }
}
