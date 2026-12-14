import SwiftUI
import UIKit

/// Pencil gestures the app reacts to. Squeeze exists on Apple Pencil Pro only.
enum PencilGesture {
    case doubleTap
    case squeeze
}

/// What a Pencil gesture does.
enum PencilAction: String, CaseIterable, Identifiable {
    /// Use the action chosen in the system Apple Pencil settings.
    case system
    case toggleEraser
    case previousTool
    case showPalette
    case undo
    case nothing

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: return "System Setting"
        case .toggleEraser: return "Switch to Eraser"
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

    /// Action to run for a gesture, after resolving "System Setting".
    static func action(for gesture: PencilGesture) -> PencilAction {
        let key = gesture == .doubleTap ? doubleTapKey : squeezeKey
        let chosen = UserDefaults.standard.string(forKey: key).flatMap(PencilAction.init(rawValue:)) ?? .system
        guard chosen == .system else { return chosen }
        switch gesture {
        case .doubleTap: return .fromSystem(UIPencilInteraction.preferredTapAction)
        case .squeeze: return .fromSystem(UIPencilInteraction.preferredSqueezeAction)
        }
    }
}

/// Toolbar menu to choose the double tap and squeeze actions.
struct PencilSettingsMenu: View {
    @AppStorage(PencilSettings.doubleTapKey) private var doubleTap: PencilAction = .system
    @AppStorage(PencilSettings.squeezeKey) private var squeeze: PencilAction = .system

    var body: some View {
        Menu {
            Picker(selection: $doubleTap) {
                ForEach(PencilAction.allCases) { Label($0.title, systemImage: $0.symbol).tag($0) }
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
        } label: {
            Image(systemName: "applepencil")
        }
        .accessibilityLabel("Apple Pencil settings")
    }
}
