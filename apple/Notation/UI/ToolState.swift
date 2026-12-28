import Combine
import SwiftUI

/// One tool in the toolbox. Tools of the same kind can appear several times,
/// each with its own type, color, size and line style.
struct ToolSlot: Codable, Identifiable, Equatable {
    var id = UUID()
    var kind: ToolKind
    var penType: InkTool = .pen
    var color: UInt32
    /// Screen points (eraser: radius).
    var width: Double
    var dash: LineDash = .solid
    /// Highlighter: width follows pressure.
    var pressure = false
    /// Eraser: partial (true) or whole strokes.
    var eraserPartial = true
    // Text; absent in toolboxes saved before there was any.
    var font: AppFont?
    var align: TextBoxAlign?
    var bold: Bool?
    var italic: Bool?
    var underline: Bool?
    var strike: Bool?
    var spacing: Double?

    /// `width` is the size of the letters, in page points.
    var textStyle: TextStyle {
        get {
            TextStyle(font: font ?? .system, size: CGFloat(width), color: color, align: align ?? .left, bold: bold ?? false, italic: italic ?? false,
                      underline: underline ?? false, strike: strike ?? false, spacing: CGFloat(spacing ?? 1))
        }
        set {
            (font, width, color) = (newValue.font, Double(newValue.size), newValue.color)
            (align, bold, italic) = (newValue.align, newValue.bold, newValue.italic)
            (underline, strike, spacing) = (newValue.underline, newValue.strike, Double(newValue.spacing))
        }
    }

    var symbol: String {
        switch kind {
        case .pen: return penType.symbol
        case .pencil: return "pencil"
        case .highlighter: return "highlighter"
        case .eraser: return "eraser"
        case .lasso: return "lasso"
        case .select: return "cursorarrow"
        case .text: return "character.textbox"
        case .table: return "tablecells"
        }
    }

    /// Drawn for the app; see `InkTool.glyph` for the types of pen.
    var glyph: String? {
        switch kind {
        case .pen: return penType.glyph
        case .pencil: return "GlyphPencil"
        case .highlighter: return "GlyphHighlighter"
        case .eraser: return "GlyphEraser"
        case .lasso: return "GlyphLasso"
        case .select: return "GlyphSelect"
        case .text: return "GlyphText"
        case .table: return "GlyphTable"
        }
    }

    var title: String {
        switch kind {
        case .pen: return penType.title
        case .pencil: return loc("Pencil")
        case .highlighter: return loc("Highlighter")
        case .eraser: return eraserPartial ? loc("Eraser (Partial)") : loc("Eraser (Whole Strokes)")
        case .lasso: return loc("Lasso")
        case .select: return loc("Select")
        case .text: return loc("Text")
        case .table: return loc("Table")
        }
    }

    var hasColor: Bool { kind == .pen || kind == .pencil || kind == .highlighter || kind == .text }

    var inkStyle: InkStyle {
        switch kind {
        case .pencil: return InkStyle(tool: .pencil, color: color, width: Float(width))
        case .highlighter: return InkStyle(tool: .highlighter, color: color, width: Float(width), dash: dash, pressure: pressure)
        default: return InkStyle(tool: penType, color: color, width: Float(width), dash: dash)
        }
    }

    static func make(_ kind: ToolKind) -> ToolSlot {
        switch kind {
        case .pen: return ToolSlot(kind: .pen, color: ToolState.defaultPenColors[0], width: 2)
        case .pencil: return ToolSlot(kind: .pencil, color: ToolState.defaultPencilColors[0], width: 2.4)
        case .highlighter: return ToolSlot(kind: .highlighter, color: ToolState.defaultHighlighterColors[0], width: 14)
        case .eraser: return ToolSlot(kind: .eraser, color: 0, width: 12)
        case .lasso, .table, .select: return ToolSlot(kind: kind, color: 0, width: 0)
        case .text: return ToolSlot(kind: .text, color: ToolState.defaultPenColors[0], width: 16)
        }
    }
}

extension ToolKind: Codable {}
extension InkTool: Codable {}
extension LineDash: Codable {}
extension AppFont: Codable {}

/// The toolbox (ordered tool slots, saved in UserDefaults), the selected slot,
/// and the color swatches of each kind.
@MainActor
final class ToolState: ObservableObject {
    // Default swatches; the user can edit each one (saved in UserDefaults).
    static let defaultPenColors: [UInt32] = [0x1C1C1EFF, 0x1E4FD8FF, 0xD2281EFF, 0x1E8C3AFF, 0x8E44ADFF]
    static let defaultHighlighterColors: [UInt32] = [0xFFD60A66, 0x34C75966, 0xFF6FAE66, 0x5AC8FA66, 0xFF9F0A66]
    static let defaultPencilColors: [UInt32] = [0x38383CFF, 0x111114FF, 0x1E4FD8FF, 0xD2281EFF, 0x8B5A2BFF]
    /// Highlighters are always translucent.
    static let highlighterAlpha: UInt32 = 0x66
    /// Pen types offered under the pen tool.
    static let penTypes: [InkTool] = [.pen, .ballpoint, .fountain, .brush]
    /// Size ranges for the slider (screen points; the eraser value is its radius).
    static let widthRanges: [ToolKind: ClosedRange<Double>] = [
        .pen: 0.5...10, .pencil: 0.8...12, .highlighter: 4...40, .eraser: 3...48, .text: 8...96,
    ]
    private static let defaultSizes: [ToolKind: [Double]] = [
        .pen: [1, 2, 4], .pencil: [1.4, 2.4, 5], .highlighter: [8, 14, 24], .eraser: [5, 12, 28], .text: [12, 16, 28],
    ]
    static let defaultToolbox: [ToolKind] = [.pen, .pencil, .highlighter, .eraser, .lasso, .text, .table]
    private static let toolboxKey = "toolbox"
    /// Set once the text tool was added to a toolbox saved without it.
    private static let hasTextKey = "toolbox.hasText"
    /// The same for the table tool.
    private static let hasTableKey = "toolbox.hasTable"

    @Published private(set) var slots: [ToolSlot] {
        didSet { saveToolbox() }
    }
    /// The arrow of the mouse: beside the toolbox, not in it (see `PointerDevice`).
    static let arrow = ToolSlot.make(.select)
    /// For a table that is opened when its tool is not in the toolbox.
    private static let table = ToolSlot.make(.table)
    /// The table in use.
    let tables = TableEditor()
    @Published private(set) var selectedID: UUID
    /// Kind of the selected tool (kept in sync for observers).
    @Published private(set) var kind: ToolKind = .pen
    @Published private(set) var penColors = ToolState.loadColors("colors.pen", ToolState.defaultPenColors)
    @Published private(set) var pencilColors = ToolState.loadColors("colors.pencil", ToolState.defaultPencilColors)
    @Published private(set) var textColors = ToolState.loadColors("colors.text", ToolState.defaultPenColors)
    @Published private(set) var highlighterColors = ToolState.loadColors("colors.highlighter", ToolState.defaultHighlighterColors)
    /// Three sizes offered for each kind.
    @Published private var sizesByKind = ToolState.defaultSizes
    /// The options of the selected tool are open in the bar; working on the page closes them.
    @Published var showsOptions = false {
        didSet { if !showsOptions { optionsPart = .all } }
    }
    /// All of them from the tool itself, or those of one of the small controls after the tools.
    enum OptionsPart { case all, colors, line }
    @Published private(set) var optionsPart = OptionsPart.all
    /// Opened by holding a tool.
    let picker = ToolPicker()
    /// The ruler lies over the page, whatever the tool.
    @Published var showsRuler = false
    /// The size slider is being dragged: show the size preview.
    @Published var adjustingSize = false

    private var previousID: UUID?
    private var lastInkID: UUID?
    /// Tool to return to when a held squeeze ends; nil when not holding.
    private var heldFrom: UUID?

    init() {
        let loaded = ToolState.loadToolbox()
        slots = loaded
        let first = loaded.first(where: { $0.kind == .pen }) ?? loaded[0]
        selectedID = first.id
        kind = first.kind
        lastInkID = first.id
        for (kind, defaults) in Self.defaultSizes {
            if let saved = UserDefaults.standard.array(forKey: Self.sizesKey(kind)) as? [Double], saved.count == defaults.count {
                sizesByKind[kind] = saved
            } else if let width = loaded.first(where: { $0.kind == kind })?.width, !defaults.contains(width) {
                // The size in use before there were three takes the place of the nearest.
                let i = defaults.indices.min { abs(log(defaults[$0] / width)) < abs(log(defaults[$1] / width)) }!
                sizesByKind[kind]![i] = width
                sizesByKind[kind]!.sort()
            }
        }
    }

    // MARK: Toolbox persistence

    private static func loadToolbox() -> [ToolSlot] {
        if let data = UserDefaults.standard.data(forKey: toolboxKey),
           var saved = try? JSONDecoder().decode([ToolSlot].self, from: data), !saved.isEmpty {
            if !UserDefaults.standard.bool(forKey: hasTextKey), !saved.contains(where: { $0.kind == .text }) {
                saved.insert(.make(.text), at: (saved.lastIndex { $0.kind == .lasso } ?? saved.count - 1) + 1)
                // Now: the next time it is not added again.
                save(saved)
            }
            if !UserDefaults.standard.bool(forKey: hasTableKey), !saved.contains(where: { $0.kind == .table }) {
                saved.insert(.make(.table), at: (saved.lastIndex { $0.kind == .text } ?? saved.count - 1) + 1)
                save(saved)
            }
            UserDefaults.standard.set(true, forKey: hasTextKey)
            UserDefaults.standard.set(true, forKey: hasTableKey)
            return saved
        }
        UserDefaults.standard.set(true, forKey: hasTextKey)
        UserDefaults.standard.set(true, forKey: hasTableKey)
        return defaultToolbox.map(ToolSlot.make)
    }

    private func saveToolbox() { Self.save(slots) }

    private static func save(_ slots: [ToolSlot]) {
        if let data = try? JSONEncoder().encode(slots) {
            UserDefaults.standard.set(data, forKey: toolboxKey)
        }
    }

    // MARK: Selection

    var current: ToolSlot {
        get { slot(selectedID) ?? slots[0] }
        set {
            guard let i = slots.firstIndex(where: { $0.id == newValue.id }) else { return }
            slots[i] = newValue
        }
    }

    private func slot(_ id: UUID?) -> ToolSlot? { slots.first { $0.id == id } ?? [Self.arrow, Self.table].first { $0.id == id } }

    /// The options of the tool are open, and it has some.
    var hasOptions: Bool {
        // Those of a table stay: they are about its cells. An iPhone has no room for that.
        kind == .table ? showsOptions || !isPhone : showsOptions && kind != .lasso && kind != .select
    }

    /// Too wide for a column.
    var hasWideOptions: Bool { kind == .text || kind == .table }
    /// Those that go at the bottom when the tools are at a side. Not over a page where cells are being taken.
    var showsWideOptions: Bool { hasWideOptions && hasOptions && !(kind == .table && takesCells) }
    /// A formula is being written.
    @Published var takesCells = false

    /// What to show of the options: not every tool has both parts.
    var shownPart: OptionsPart { kind == .text || kind == .table || kind == .eraser || (optionsPart == .colors && colors.isEmpty) ? .all : optionsPart }

    func toggleOptions(_ part: OptionsPart = .all) {
        if showsOptions, optionsPart == part { return showsOptions = false }
        optionsPart = part
        showsOptions = true
    }

    func select(id: UUID) {
        guard id != selectedID, let slot = slot(id) else { return }
        optionsPart = .all
        previousID = selectedID
        if ![.eraser, .lasso, .text, .table, .select].contains(slot.kind) { lastInkID = id }
        selectedID = id
        kind = slot.kind
    }

    /// Its button was tapped. The options of the tool in use open and close; where fingers write
    /// on an iPhone they open with the tool, and close with the first line.
    func tapped(_ slot: ToolSlot) {
        if slot.id == selectedID {
            toggleOptions()
        } else {
            select(id: slot.id)
            if isPhone, PencilSettings.fingerDraws || slot.kind == .table { showsOptions = true }
        }
    }

    /// Selects the current tool if it is of this kind, else the first of the kind.
    func select(_ k: ToolKind) {
        if kind == k { return }
        if k == .select { return select(id: Self.arrow.id) }
        if let slot = slots.first(where: { $0.kind == k }) { select(id: slot.id) } else if k == .table { select(id: Self.table.id) }
    }

    /// Squeeze held: eraser until `endHeldEraser`, without touching the
    /// previous-tool history.
    func beginHeldEraser() {
        guard heldFrom == nil, kind != .eraser, let eraser = slots.first(where: { $0.kind == .eraser }) else { return }
        heldFrom = selectedID
        selectedID = eraser.id
        kind = .eraser
    }

    var isHoldingEraser: Bool { heldFrom != nil }

    /// A quick squeeze: keep the eraser after release (the return tool becomes
    /// the previous tool).
    func keepHeldEraser() {
        guard let from = heldFrom else { return }
        heldFrom = nil
        previousID = from
    }

    func endHeldEraser() {
        guard let from = heldFrom else { return }
        heldFrom = nil
        if let slot = slot(from) {
            selectedID = from
            kind = slot.kind
        }
    }

    /// Back to the last ink tool (after erasing).
    func returnToInk() {
        if let id = lastInkID, slots.contains(where: { $0.id == id }) { select(id: id) } else { select(.pen) }
    }

    /// Back to the tool used before the current one.
    func switchToPrevious() {
        if let id = previousID, slot(id) != nil { select(id: id) }
    }

    /// Pencil double tap: eraser on, or back to the previous ink tool.
    func toggleEraser() {
        if kind == .eraser { returnToInk() } else { select(.eraser) }
    }

    // MARK: Editing the toolbox

    func duplicate(_ id: UUID) {
        guard let i = slots.firstIndex(where: { $0.id == id }) else { return }
        var copy = slots[i]
        copy.id = UUID()
        slots.insert(copy, at: i + 1)
        select(id: copy.id)
    }

    /// Removes a tool (the toolbox keeps at least one).
    func remove(_ id: UUID) {
        guard slots.count > 1, let i = slots.firstIndex(where: { $0.id == id }) else { return }
        slots.remove(at: i)
        if selectedID == id {
            let next = slots[min(i, slots.count - 1)]
            selectedID = next.id
            kind = next.kind
        }
    }

    func move(_ id: UUID, by offset: Int) {
        guard let i = slots.firstIndex(where: { $0.id == id }) else { return }
        let j = min(max(i + offset, 0), slots.count - 1)
        guard i != j else { return }
        let slot = slots.remove(at: i)
        slots.insert(slot, at: j)
    }

    func move(fromOffsets: IndexSet, toOffset: Int) {
        slots.move(fromOffsets: fromOffsets, toOffset: toOffset)
    }

    func remove(atOffsets: IndexSet) {
        for id in atOffsets.map({ slots[$0].id }) { remove(id) }
    }

    func add(_ kind: ToolKind) {
        let slot = ToolSlot.make(kind)
        slots.append(slot)
        select(id: slot.id)
    }

    func resetToolbox() {
        slots = Self.defaultToolbox.map(ToolSlot.make)
        selectedID = slots[0].id
        kind = slots[0].kind
        lastInkID = selectedID
        previousID = nil
    }

    // MARK: Properties of the selected tool

    var penType: InkTool {
        get { current.penType }
        set { current.penType = newValue }
    }
    var penDash: LineDash {
        get { current.dash }
        set { current.dash = newValue }
    }
    var highlighterDash: LineDash {
        get { current.dash }
        set { current.dash = newValue }
    }
    var highlighterPressure: Bool {
        get { current.pressure }
        set { current.pressure = newValue }
    }
    var eraserPartial: Bool {
        get { current.eraserPartial }
        set { current.eraserPartial = newValue }
    }

    private func first(_ k: ToolKind) -> ToolSlot {
        if current.kind == k { return current }
        return slots.first { $0.kind == k } ?? ToolSlot.make(k)
    }

    var selection: ToolSelection {
        ToolSelection(
            kind: kind,
            penStyle: first(.pen).inkStyle,
            pencilStyle: first(.pencil).inkStyle,
            highlighterStyle: first(.highlighter).inkStyle,
            eraserPartial: first(.eraser).eraserPartial,
            eraserRadius: CGFloat(first(.eraser).width),
            textStyle: first(.text).textStyle)
    }

    // MARK: Text

    /// Of the text being written or selected; nil if there is none.
    @Published var textLook: TextLook?
    /// Changes that text. Returns whether what is written next should look so too.
    var onFormat: (TextFormat) -> Bool = { _ in true }

    /// What the options show.
    var shownLook: TextLook { textLook ?? TextLook(style: first(.text).textStyle) }

    /// Changes the text being written or selected; without any, the text tool.
    func format(_ format: TextFormat) {
        let on = shownLook.turnsOn(format)
        guard onFormat(format), kind == .text else { return }
        self.format(format, on: on, slot: current)
    }

    /// Changes how a tool of the toolbox writes.
    func format(_ format: TextFormat, on: Bool, slot: ToolSlot) {
        guard var changed = slots.first(where: { $0.id == slot.id }) else { return }
        TextFormatting.apply(format, on: on, to: &changed.textStyle)
        if changed != slot { current = changed }
    }

    // MARK: Colors

    private static func loadColors(_ key: String, _ defaults: [UInt32]) -> [UInt32] {
        guard let saved = UserDefaults.standard.array(forKey: key) as? [Int], saved.count == defaults.count else { return defaults }
        return saved.map { UInt32(truncatingIfNeeded: $0) }
    }

    /// Swatches offered for the current tool (none for the eraser and lasso).
    var colors: [UInt32] {
        switch kind {
        case .pen: return penColors
        case .pencil: return pencilColors
        case .highlighter: return highlighterColors
        case .text: return textColors
        case .eraser, .lasso, .table, .select: return []
        }
    }

    /// Swatch matching the current tool's color, or -1.
    var colorIndex: Int {
        get { colors.firstIndex(of: kind == .text ? shownLook.style.color : current.color) ?? -1 }
        set {
            guard colors.indices.contains(newValue) else { return }
            if kind == .text { return format(.color(colors[newValue])) }
            current.color = colors[newValue]
        }
    }

    /// Writes in a color that is not one of the swatches, which stay as they are.
    var ink: UInt32 {
        get { kind == .text ? shownLook.style.color : current.color }
        set { if kind == .text { format(.color(newValue)) } else { current.color = newValue } }
    }

    /// Replaces swatch `index` of the current kind with `rgba` (alpha set per
    /// kind) and gives that color to the current tool.
    func setColor(_ rgba: UInt32, at index: Int) {
        func update(_ colors: inout [UInt32], key: String, alpha: UInt32) {
            guard colors.indices.contains(index) else { return }
            colors[index] = (rgba & 0xFFFF_FF00) | alpha
            UserDefaults.standard.set(colors.map { Int($0) }, forKey: key)
        }
        switch kind {
        case .pen: update(&penColors, key: "colors.pen", alpha: 0xFF)
        case .pencil: update(&pencilColors, key: "colors.pencil", alpha: 0xFF)
        case .highlighter: update(&highlighterColors, key: "colors.highlighter", alpha: Self.highlighterAlpha)
        case .text: update(&textColors, key: "colors.text", alpha: 0xFF)
        case .eraser, .lasso, .table, .select: return
        }
        colorIndex = index
    }

    // MARK: Size

    /// Size of the current tool if it is of this kind, else of the first one.
    func width(_ tool: ToolKind) -> Double {
        tool == .text ? Double(shownLook.style.size) : first(tool).width
    }

    private static func sizesKey(_ kind: ToolKind) -> String { "sizes.\(kind)" }

    /// Sizes offered for the current tool.
    var sizes: [Double] { sizesByKind[kind] ?? [] }

    /// Offered size matching the current tool's, or -1.
    var sizeIndex: Int {
        get { sizes.firstIndex(of: current.width) ?? -1 }
        set { if sizes.indices.contains(newValue) { current.width = sizes[newValue] } }
    }

    /// Changes size `index` and the current tool's to a slider position.
    func resize(to slider: Double, at index: Int) {
        guard sizes.indices.contains(index) else { return }
        widthSlider = slider
        sizesByKind[kind]![index] = current.width
        UserDefaults.standard.set(sizes, forKey: Self.sizesKey(kind))
    }

    /// Slider position 0...1 for the current tool's size (logarithmic, so the
    /// fine sizes get most of the travel).
    var widthSlider: Double {
        get {
            guard let r = Self.widthRanges[kind] else { return 0 }
            return log(min(max(width(kind), r.lowerBound), r.upperBound) / r.lowerBound) / log(r.upperBound / r.lowerBound)
        }
        set {
            guard let r = Self.widthRanges[kind] else { return }
            let v = r.lowerBound * pow(r.upperBound / r.lowerBound, min(max(newValue, 0), 1))
            if kind == .text { format(.size(CGFloat(v.rounded()))) } else { current.width = (v * 10).rounded() / 10 }
        }
    }
}

extension Color {
    init(rgba: UInt32) {
        self.init(.sRGB,
                  red: Double((rgba >> 24) & 0xFF) / 255,
                  green: Double((rgba >> 16) & 0xFF) / 255,
                  blue: Double((rgba >> 8) & 0xFF) / 255,
                  opacity: Double(rgba & 0xFF) / 255)
    }
}
