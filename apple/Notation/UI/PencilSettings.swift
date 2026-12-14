import SwiftUI
import UIKit

/// Pencil gestures the app reacts to. Squeeze exists on Apple Pencil Pro only.
enum PencilGesture {
    case doubleTap
    /// Squeeze pressed (Apple Pencil Pro).
    case squeezeBegan
    /// Squeeze released: the moment one-shot actions run.
    case squeeze
    /// Squeeze interrupted by the system.
    case squeezeCancelled
}

/// What a Pencil gesture does.
enum PencilAction: String, CaseIterable, Identifiable {
    /// Use the action chosen in the system Apple Pencil settings.
    case system
    case toggleEraser
    /// Eraser only while the squeeze is held (squeeze only).
    case holdEraser
    case previousTool
    case showPalette
    case undo
    case nothing

    var id: String { rawValue }

    /// Holding only exists for squeeze; double tap is a single event.
    static let doubleTapChoices = allCases.filter { $0 != .holdEraser }

    var title: String {
        switch self {
        case .system: return "System Setting"
        case .toggleEraser: return "Eraser On/Off"
        case .holdEraser: return "Eraser: Hold or Quick Squeeze"
        case .previousTool: return "Switch to Previous Tool"
        case .showPalette: return "Show Tool Palette"
        case .undo: return "Undo"
        case .nothing: return "Off"
        }
    }

    var symbol: String {
        switch self {
        case .system: return "gearshape"
        case .toggleEraser: return "eraser"
        case .holdEraser: return "eraser.line.dashed"
        case .previousTool: return "arrow.left.arrow.right"
        case .showPalette: return "paintpalette"
        case .undo: return "arrow.uturn.backward"
        case .nothing: return "nosign"
        }
    }

    /// The system preference translated to an app action.
    static func fromSystem(_ p: UIPencilPreferredAction) -> PencilAction {
        switch p {
        case .switchEraser: return .toggleEraser
        case .switchPrevious: return .previousTool
        case .showColorPalette, .showInkAttributes, .showContextualPalette: return .showPalette
        default: return .nothing // .ignore, .runSystemShortcut (handled by the system)
        }
    }
}

enum PencilSettings {
    static let doubleTapKey = "pencil.doubleTap"
    static let squeezeKey = "pencil.squeeze"
    static let autoDeselectEraserKey = "eraser.autoDeselect"
    /// Hold the Pencil still at the end of a stroke to snap it to a shape (default on).
    static let shapesKey = "ink.shapes"
    /// Show the tool tip while the Pencil hovers (default on).
    static let hoverKey = "pencil.hover"
    /// Fingers draw too; scrolling then takes two fingers. (Also the
    /// `-fingerDraws YES` launch argument.)
    static let fingerDrawsKey = "fingerDraws"
    /// A squeeze released sooner than this is a quick squeeze.
    static let quickSqueeze: TimeInterval = 0.35

    /// Action to run for a gesture, after resolving "System Setting".
    static func action(for gesture: PencilGesture) -> PencilAction {
        let isTap = gesture == .doubleTap
        let chosen = UserDefaults.standard.string(forKey: isTap ? doubleTapKey : squeezeKey)
            .flatMap(PencilAction.init(rawValue:)) ?? .system
        switch chosen {
        case .system:
            return .fromSystem(isTap ? UIPencilInteraction.preferredTapAction : UIPencilInteraction.preferredSqueezeAction)
        case .holdEraser where isTap:
            return .toggleEraser
        default:
            return chosen
        }
    }
}

/// Toolbar menu to choose the double tap and squeeze actions.
struct PencilSettingsMenu: View {
    @AppStorage(PencilSettings.doubleTapKey) private var doubleTap: PencilAction = .system
    @AppStorage(PencilSettings.squeezeKey) private var squeeze: PencilAction = .system
    @AppStorage(PencilSettings.autoDeselectEraserKey) private var autoDeselectEraser = false
    @AppStorage(PencilSettings.shapesKey) private var shapes = true
    @AppStorage(PencilSettings.hoverKey) private var hover = true
    @AppStorage(PencilSettings.fingerDrawsKey) private var fingerDraws = false

    var body: some View {
        Menu {
            Picker(selection: $doubleTap) {
                ForEach(PencilAction.doubleTapChoices) { Label($0.title, systemImage: $0.symbol).tag($0) }
            } label: {
                Label("Double Tap", systemImage: "hand.tap")
                Text(doubleTap.title)
            }
            .pickerStyle(.menu)
            Picker(selection: $squeeze) {
                ForEach(PencilAction.allCases) { Label($0.title, systemImage: $0.symbol).tag($0) }
            } label: {
                Label("Squeeze (Apple Pencil Pro)", systemImage: "hand.pinch")
                Text(squeeze.title)
            }
            .pickerStyle(.menu)
            Divider()
            Toggle(isOn: $shapes) {
                Label("Shape Recognition", systemImage: "triangle")
                Text("Hold the Pencil still to straighten lines and shapes")
            }
            Toggle(isOn: $hover) {
                Label("Hover Preview", systemImage: "circle.dashed")
                Text("Show the tool tip before the Pencil touches")
            }
            Toggle(isOn: $fingerDraws) {
                Label("Draw with Finger", systemImage: "hand.draw")
                Text("Scroll and zoom with two fingers")
            }
            Toggle(isOn: $autoDeselectEraser) {
                Label("Auto-Deselect Eraser", systemImage: "eraser.line.dashed")
                Text("Back to the last pen after erasing")
            }
            Text("Two-finger tap: undo · Three-finger tap: redo")
        } label: {
            Image(systemName: "applepencil")
        }
        .accessibilityLabel("Apple Pencil settings")
    }
}
