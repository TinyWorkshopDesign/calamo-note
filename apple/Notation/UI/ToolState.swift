import Combine
import SwiftUI

/// Tool palette state: current tool and the preset color and width of each tool.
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
        .pen: 0.5...10, .pencil: 0.8...12, .highlighter: 4...40, .eraser: 3...48,
    ]
    static let defaultWidths: [ToolKind: Double] = [.pen: 2, .pencil: 2.4, .highlighter: 14, .eraser: 12]
    /// Eraser radius in screen points.

    @Published private(set) var kind: ToolKind = .pen
    @Published private(set) var lastInkKind: ToolKind = .pen
    @Published private(set) var previousKind: ToolKind = .pen
    @Published private(set) var penColors = ToolState.loadColors("colors.pen", ToolState.defaultPenColors)
    @Published private(set) var pencilColors = ToolState.loadColors("colors.pencil", ToolState.defaultPencilColors)
    @Published private(set) var highlighterColors = ToolState.loadColors("colors.highlighter", ToolState.defaultHighlighterColors)
    @Published var penColor = 0
    @Published var penType: InkTool = .pen
    @Published var penDash: LineDash = .solid
    @Published var highlighterDash: LineDash = .solid
    @Published var highlighterPressure = false
    @Published var pencilColor = 0
    @Published var highlighterColor = 0
    /// Current size per tool, saved in UserDefaults.
    @Published private(set) var widths: [ToolKind: Double] = ToolState.loadWidths()
    @Published var eraserPartial = true
    /// The size slider is being dragged: show the size preview.
    @Published var adjustingSize = false

    func select(_ k: ToolKind) {
        guard k != kind else { return }
        if k != .eraser { lastInkKind = k }
        previousKind = kind
        kind = k
    }

    /// Tool to return to when a held squeeze ends; nil when not holding.
    private var heldFrom: ToolKind?

    /// Squeeze held: eraser until `endHeldEraser`, without touching the
    /// previous-tool history.
    func beginHeldEraser() {
        guard heldFrom == nil, kind != .eraser else { return }
        heldFrom = kind
        kind = .eraser
    }

    var isHoldingEraser: Bool { heldFrom != nil }

    /// A quick squeeze: keep the eraser after release (the return tool becomes
    /// the previous tool).
    func keepHeldEraser() {
        guard let from = heldFrom else { return }
        heldFrom = nil
        previousKind = from
        if from != .eraser { lastInkKind = from }
    }

    private static func loadColors(_ key: String, _ defaults: [UInt32]) -> [UInt32] {
        guard let saved = UserDefaults.standard.array(forKey: key) as? [Int], saved.count == defaults.count else { return defaults }
        return saved.map { UInt32(truncatingIfNeeded: $0) }
    }

    /// Replaces swatch `index` of the current tool with `rgb` (0xRRGGBB00 used,
    /// alpha set per tool) and selects it.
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
        case .eraser, .lasso: return
        }
        colorIndex = index
    }

    /// Back to the last ink tool (after erasing).
    func returnToInk() {
        select(lastInkKind)
    }

    func endHeldEraser() {
        guard let from = heldFrom else { return }
        heldFrom = nil
        kind = from
    }

    /// Back to the tool used before the current one.
    func switchToPrevious() {
        select(previousKind)
    }

    /// Pencil double tap: eraser on, or back to the previous ink tool.
    func toggleEraser() {
        select(kind == .eraser ? lastInkKind : .eraser)
    }

    var selection: ToolSelection {
        ToolSelection(
            kind: kind,
            penStyle: InkStyle(tool: penType, color: penColors[penColor], width: Float(width(.pen)), dash: penDash),
            pencilStyle: InkStyle(tool: .pencil, color: pencilColors[pencilColor], width: Float(width(.pencil))),
            highlighterStyle: InkStyle(tool: .highlighter, color: highlighterColors[highlighterColor],
                                       width: Float(width(.highlighter)),
                                       dash: highlighterDash, pressure: highlighterPressure),
            eraserPartial: eraserPartial,
            eraserRadius: CGFloat(width(.eraser)))
    }

    /// Colors offered for the current tool (none for the eraser).
    var colors: [UInt32] {
        switch kind {
        case .pen: return penColors
        case .pencil: return pencilColors
        case .highlighter: return highlighterColors
        case .eraser, .lasso: return []
        }
    }

    var colorIndex: Int {
        get {
            switch kind {
            case .highlighter: return highlighterColor
            case .pencil: return pencilColor
            default: return penColor
            }
        }
        set {
            switch kind {
            case .highlighter: highlighterColor = newValue
            case .pencil: pencilColor = newValue
            default: penColor = newValue
            }
        }
    }

    func width(_ tool: ToolKind) -> Double {
        widths[tool] ?? Self.defaultWidths[tool] ?? 2
    }

    private static func loadWidths() -> [ToolKind: Double] {
        var out = defaultWidths
        for tool in out.keys {
            let v = UserDefaults.standard.double(forKey: "width." + tool.rawValue)
            if v > 0, let r = widthRanges[tool] { out[tool] = min(max(v, r.lowerBound), r.upperBound) }
        }
        return out
    }

    /// Slider position 0...1 for the current tool's size (logarithmic, so the
    /// fine sizes get most of the travel).
    var widthSlider: Double {
        get {
            guard let r = Self.widthRanges[kind] else { return 0 }
            return log(width(kind) / r.lowerBound) / log(r.upperBound / r.lowerBound)
        }
        set {
            guard let r = Self.widthRanges[kind] else { return }
            let v = r.lowerBound * pow(r.upperBound / r.lowerBound, min(max(newValue, 0), 1))
            let rounded = (v * 10).rounded() / 10
            widths[kind] = rounded
            UserDefaults.standard.set(rounded, forKey: "width." + kind.rawValue)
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
