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
    static let penWidths: [Float] = [1.2, 2.0, 3.5]
    static let pencilWidths: [Float] = [1.4, 2.4, 4.0]
    /// Pen types offered under the pen tool.
    static let penTypes: [InkTool] = [.pen, .ballpoint, .fountain, .brush]
    static let highlighterWidths: [Float] = [8, 14, 22]
    /// Eraser radius in screen points.
    static let eraserRadii: [CGFloat] = [6, 12, 24]

    @Published private(set) var kind: ToolKind = .pen
    @Published private(set) var lastInkKind: ToolKind = .pen
    @Published private(set) var previousKind: ToolKind = .pen
    @Published private(set) var penColors = ToolState.loadColors("colors.pen", ToolState.defaultPenColors)
    @Published private(set) var pencilColors = ToolState.loadColors("colors.pencil", ToolState.defaultPencilColors)
    @Published private(set) var highlighterColors = ToolState.loadColors("colors.highlighter", ToolState.defaultHighlighterColors)
    @Published var penColor = 0
    @Published var penWidth = 1
    @Published var penType: InkTool = .pen
    @Published var pencilColor = 0
    @Published var pencilWidth = 1
    @Published var highlighterColor = 0
    @Published var highlighterWidth = 1
    @Published var eraserPartial = true
    @Published var eraserSize = 1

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
            penStyle: InkStyle(tool: penType, color: penColors[penColor], width: Self.penWidths[penWidth]),
            pencilStyle: InkStyle(tool: .pencil, color: pencilColors[pencilColor], width: Self.pencilWidths[pencilWidth]),
            highlighterStyle: InkStyle(tool: .highlighter, color: highlighterColors[highlighterColor],
                                       width: Self.highlighterWidths[highlighterWidth]),
            eraserPartial: eraserPartial,
            eraserRadius: Self.eraserRadii[eraserSize])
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

    /// Number of width presets and the selected one for the current tool.
    var widthIndex: Int {
        get {
            switch kind {
            case .pen: return penWidth
            case .pencil: return pencilWidth
            case .highlighter: return highlighterWidth
            case .eraser: return eraserSize
            case .lasso: return 0
            }
        }
        set {
            switch kind {
            case .pen: penWidth = newValue
            case .pencil: pencilWidth = newValue
            case .highlighter: highlighterWidth = newValue
            case .eraser: eraserSize = newValue
            case .lasso: break
            }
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
