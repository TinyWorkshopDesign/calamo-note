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
        case .system: return loc("System Setting")
        case .toggleEraser: return loc("Eraser On/Off")
        case .holdEraser: return loc("Eraser: Hold or Quick Squeeze")
        case .previousTool: return loc("Switch to Previous Tool")
        case .showPalette: return loc("Show Tool Palette")
        case .undo: return loc("Undo")
        case .nothing: return loc("Off")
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

/// The hand the user writes with; popups go on the side it does not cover.
enum WritingHand: String, CaseIterable, Identifiable {
    case right, left
    static let key = "writingHand"
    var id: String { rawValue }
    var title: String { self == .right ? loc("Right Hand") : loc("Left Hand") }

    /// Right unless the user chose left.
    static var current: WritingHand {
        UserDefaults.standard.string(forKey: key).flatMap(WritingHand.init(rawValue:)) ?? .right
    }
    static var isChosen: Bool { UserDefaults.standard.string(forKey: key) != nil }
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
    /// A Pencil has written on this iPhone (the iPhone Duo takes one).
    static let phonePencilKey = "pencil.usedOnPhone"

    /// Unless it was chosen, fingers write on an iPhone, until a Pencil does.
    static var fingerDraws: Bool {
        let d = UserDefaults.standard
        return d.object(forKey: fingerDrawsKey) == nil ? isPhone && !d.bool(forKey: phonePencilKey) : d.bool(forKey: fingerDrawsKey)
    }

    static func pencilWasUsed() {
        guard isPhone, !UserDefaults.standard.bool(forKey: phonePencilKey) else { return }
        UserDefaults.standard.set(true, forKey: phonePencilKey)
    }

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

/// Menu to choose the double tap and squeeze actions.
struct PencilSettingsMenu: View {
    @AppStorage(PencilSettings.doubleTapKey) private var doubleTap: PencilAction = .system
    @AppStorage(PencilSettings.squeezeKey) private var squeeze: PencilAction = .system
    @AppStorage(PencilSettings.autoDeselectEraserKey) private var autoDeselectEraser = false
    @AppStorage(PencilSettings.shapesKey) private var shapes = true
    @AppStorage(PencilSettings.hoverKey) private var hover = true
    @AppStorage(PencilSettings.fingerDrawsKey) private var fingerDraws: Bool?
    @AppStorage(PencilSettings.phonePencilKey) private var phonePencil = false
    @AppStorage(WritingHand.key) private var hand: String = WritingHand.right.rawValue

    var body: some View {
        Menu {
            if !isMac { gestures }
            if !isMac { handPicker }
            if !isMac { Divider() }
            Toggle(isOn: $shapes) {
                Label("Shape Recognition", systemImage: "triangle")
                Text(isMac ? "Hold the pointer still to straighten lines and shapes" : isPhone ? "Hold still to straighten lines and shapes" : "Hold the Pencil still to straighten lines and shapes")
            }
            if !isPhone || phonePencil {
                Toggle(isOn: $hover) {
                    Label("Hover Preview", systemImage: "circle.dashed")
                    Text(isMac ? "Show the tool tip under the pointer" : "Show the tool tip before the Pencil touches")
                }
            }
            if !isMac {
                Toggle(isOn: Binding(get: { fingerDraws ?? (isPhone && !phonePencil) }, set: { fingerDraws = $0 })) {
                    Label("Draw with Finger", systemImage: "hand.draw")
                    Text("Scroll and zoom with two fingers")
                }
            }
            Toggle(isOn: $autoDeselectEraser) {
                Label("Auto-Deselect Eraser", systemImage: "eraser.line.dashed")
                Text("Back to the last pen after erasing")
            }
            if !isMac { Text("Two-finger tap: undo · Three-finger tap: redo") }
        } label: {
            if isMac || isPhone { Label("Drawing", systemImage: "scribble") } else { Label("Apple Pencil", systemImage: "applepencil") }
        }
    }

    @ViewBuilder
    private var gestures: some View {
        // The Pencil of the iPhone Duo has neither.
        if !isPhone {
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
        }
    }

    private var handPicker: some View {
        Picker(selection: $hand) {
            ForEach(WritingHand.allCases) { Text($0.title).tag($0.rawValue) }
        } label: {
            Label("Writing Hand", systemImage: "hand.raised")
            Text(WritingHand(rawValue: hand)?.title ?? "")
        }
        .pickerStyle(.menu)
    }
}

/// Asked once, at first launch.
struct WritingHandSheet: View {
    var done: () -> Void

    var body: some View {
        VStack(spacing: 28) {
            Image(systemName: "applepencil.and.scribble")
                .font(.system(size: 54))
                .foregroundStyle(.tint)
            VStack(spacing: 8) {
                Text("Which hand do you write with?").appFont(.title2, weight: .bold)
                Text("Menus and previews appear on the side your hand leaves free. You can change this later in the Apple Pencil menu.")
                    .appFont(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }
            HStack(spacing: 20) {
                choice(.left, symbol: "hand.raised")
                choice(.right, symbol: "hand.raised")
            }
        }
        .padding(36)
        .interactiveDismissDisabled()
    }

    private func choice(_ hand: WritingHand, symbol: String) -> some View {
        Button {
            UserDefaults.standard.set(hand.rawValue, forKey: WritingHand.key)
            done()
        } label: {
            VStack(spacing: 10) {
                Image(systemName: symbol)
                    .font(.system(size: 40))
                    .scaleEffect(x: hand == .left ? -1 : 1, y: 1)
                Text(hand.title).appFont(.headline)
            }
            .frame(width: 150, height: 130)
        }
        .buttonStyle(.bordered)
    }
}

/// How fingers write and scroll, shown over the first notebook opened on an iPhone.
struct FingerHint: View {
    @AppStorage("hint.fingers") private var wasShown = false
    @State private var visible = false

    var body: some View {
        Label("Write with one finger, scroll and zoom with two", systemImage: "hand.draw")
            .appFont(.subheadline)
            .multilineTextAlignment(.leading)
            .padding(.horizontal, 18)
            .padding(.vertical, 11)
            .barSurface(Capsule())
            .padding(.horizontal, 16)
            .opacity(visible ? 1 : 0)
            .allowsHitTesting(false)
            .task {
                guard isPhone, PencilSettings.fingerDraws, !wasShown else { return }
                withAnimation(.easeOut(duration: 0.2)) { visible = true }
                try? await Task.sleep(for: .seconds(6))
                guard !Task.isCancelled else { return }
                wasShown = true
                withAnimation(.easeOut(duration: 0.4)) { visible = false }
            }
    }
}
