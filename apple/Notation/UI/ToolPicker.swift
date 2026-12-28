import SwiftUI
import UIKit

/// What a tool can become and what can be done with it, chosen in one movement: hold the tool,
/// slide without lifting, let go. Lifted on the tool itself it stays open, for a tap. It is drawn
/// over the whole notebook, which so gets none of these touches. (On the Mac a menu does this.)
@MainActor
final class ToolPicker: ObservableObject {
    struct Item {
        var title: String
        var symbol = ""
        var glyph: String?
        var isOn = false
        var startsGroup = false
        var isDestructive = false
        /// Left out where there is no height for it: it is also elsewhere.
        var isSpare = false
        var action: () -> Void
    }

    struct Panel {
        var title: String
        var items: [Item]
        /// In the window, as the touches are.
        var frame: CGRect
        var rows: [CGRect]

        func item(at p: CGPoint) -> Int? { frame.contains(p) ? rows.firstIndex { $0.contains(p) } : nil }
    }

    @Published private(set) var panel: Panel?
    @Published private(set) var highlighted: Int?
    /// Where it can be, in the window.
    var bounds = CGRect.zero

    /// The touch that opened it is still down.
    private(set) var isHeld = false
    private var button = CGRect.zero
    private var hasEntered = false

    static let width: CGFloat = 260
    private static let padding: CGFloat = 6, gap: CGFloat = 9, tallRow: CGFloat = 44, lowRow: CGFloat = 32

    /// `beside`: of a column of tools, not of a row.
    func open(_ title: String, _ items: [Item], from button: CGRect, beside: Bool, held: Bool) {
        self.button = button
        (isHeld, hasEntered, highlighted) = (held, false, nil)
        panel = Self.place(title, items, from: button, beside: beside, in: bounds.insetBy(dx: 8, dy: 8))
    }

    func close() {
        (panel, highlighted, isHeld) = (nil, nil, false)
    }

    func moved(to p: CGPoint) {
        let item = panel?.item(at: p)
        if item != nil { hasEntered = true }
        if highlighted != item { highlighted = item }
    }

    /// Chooses what is under the touch; anywhere else nothing changes.
    func lifted(at p: CGPoint) {
        guard let panel else { return }
        if let item = panel.item(at: p) { return choose(item) }
        // Not moved yet: it waits for a tap.
        if isHeld, !hasEntered, button.insetBy(dx: -8, dy: -8).contains(p) { isHeld = false } else { close() }
    }

    func choose(_ i: Int) {
        guard let panel, panel.items.indices.contains(i) else { return }
        close()
        panel.items[i].action()
    }

    private static func place(_ title: String, _ all: [Item], from button: CGRect, beside: Bool, in area: CGRect) -> Panel {
        let isAbove = button.midY > area.midY
        let room = isAbove ? button.minY - 8 - area.minY : area.maxY - button.maxY - 8
        func row(_ items: [Item], _ height: CGFloat) -> CGFloat {
            min(tallRow, (height - 2 * padding - gap * CGFloat(items.filter(\.startsGroup).count)) / CGFloat(max(items.count, 1)))
        }
        var items = all, beside = beside
        if row(items, beside ? area.height : room) < lowRow { items.removeAll(where: \.isSpare) }
        // Too low above or under the tool.
        if !beside, row(items, room) < lowRow { beside = true }
        let height = row(items, beside ? area.height : room)

        var y = padding, rows: [CGRect] = []
        for item in items {
            if item.startsGroup { y += gap }
            rows.append(CGRect(x: 0, y: y, width: width, height: height))
            y += height
        }
        let size = CGSize(width: width, height: y + padding)
        var origin = CGPoint(x: button.midX - width / 2, y: isAbove ? button.minY - 8 - size.height : button.maxY + 8)
        if beside {
            origin = CGPoint(x: button.midX < area.midX ? button.maxX + 8 : button.minX - 8 - width, y: button.midY - size.height / 2)
        }
        origin.x = max(area.minX, min(origin.x, area.maxX - width))
        origin.y = max(area.minY, min(origin.y, area.maxY - size.height))
        return Panel(title: title, items: items, frame: CGRect(origin: origin, size: size), rows: rows.map { $0.offsetBy(dx: origin.x, dy: origin.y) })
    }

    /// Of a tool of the toolbox. A type or a line also selects it.
    static func items(_ slot: ToolSlot, tools: ToolState, customize: @escaping () -> Void) -> [Item] {
        func set<T>(_ key: WritableKeyPath<ToolSlot, T>, _ value: T) -> () -> Void {
            {
                guard var changed = tools.slots.first(where: { $0.id == slot.id }) else { return }
                changed[keyPath: key] = value
                tools.current = changed
                tools.select(id: slot.id)
            }
        }
        var items: [Item] = []
        switch slot.kind {
        case .pen:
            items += ToolState.penTypes.map { Item(title: $0.title, symbol: $0.symbol, glyph: $0.glyph, isOn: slot.penType == $0, action: set(\.penType, $0)) }
        case .eraser:
            items.append(Item(title: loc("Partial"), symbol: "circle.lefthalf.filled", isOn: slot.eraserPartial, action: set(\.eraserPartial, true)))
            items.append(Item(title: loc("Whole Strokes"), symbol: "scribble", isOn: !slot.eraserPartial, action: set(\.eraserPartial, false)))
        case .highlighter:
            items.append(Item(title: loc("Pressure Sensitive"), symbol: "hand.point.up.left", isOn: slot.pressure, action: set(\.pressure, !slot.pressure)))
        case .pencil, .lasso, .select, .text, .table:
            break
        }
        if slot.kind == .pen || slot.kind == .highlighter {
            for (i, dash) in LineDash.allCases.enumerated() {
                items.append(Item(title: dash.title, symbol: dash.symbol, isOn: slot.dash == dash, startsGroup: i == 0, isSpare: true, action: set(\.dash, dash)))
            }
        }
        items.append(Item(title: loc("Duplicate"), symbol: "plus.square.on.square", startsGroup: !items.isEmpty) { tools.duplicate(slot.id) })
        items.append(Item(title: loc("Move Left"), symbol: "arrow.left") { tools.move(slot.id, by: -1) })
        items.append(Item(title: loc("Move Right"), symbol: "arrow.right") { tools.move(slot.id, by: 1) })
        if tools.slots.count > 1 {
            items.append(Item(title: loc("Remove"), symbol: "minus.circle", isDestructive: true) { tools.remove(slot.id) })
        }
        items.append(Item(title: loc("Customize Toolbox…"), symbol: "slider.horizontal.3", action: customize))
        return items
    }
}

/// The open picker, over everything in the notebook.
struct ToolPickerOverlay: View {
    @ObservedObject var picker: ToolPicker
    @Environment(\.palette) private var palette

    var body: some View {
        GeometryReader { geo in
            let area = geo.frame(in: .global)
            ZStack(alignment: .topLeading) {
                if let panel = picker.panel {
                    // Takes every other touch while it is open.
                    Color.black.opacity(0.001).ignoresSafeArea()
                        .accessibilityHidden(true)
                    content(panel)
                        .offset(x: panel.frame.minX - area.minX, y: panel.frame.minY - area.minY)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .global)
                .onChanged { if !picker.isHeld { picker.moved(to: $0.location) } }
                .onEnded { if !picker.isHeld { picker.lifted(at: $0.location) } })
            .onContinuousHover(coordinateSpace: .global) { phase in
                if case .active(let p) = phase, !picker.isHeld { picker.moved(to: p) }
            }
            .allowsHitTesting(picker.panel != nil)
            .onChange(of: area, initial: true) {
                picker.bounds = area
                // The window changed under it.
                picker.close()
            }
        }
        .sensoryFeedback(.selection, trigger: picker.highlighted) { $1 != nil }
    }

    private func content(_ panel: ToolPicker.Panel) -> some View {
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        return ZStack(alignment: .topLeading) {
            ForEach(Array(panel.items.enumerated()), id: \.offset) { i, item in
                let row = panel.rows[i].offsetBy(dx: -panel.frame.minX, dy: -panel.frame.minY), isUnder = picker.highlighted == i
                if item.startsGroup {
                    Rectangle().fill(.theme(\.line)).frame(width: row.width - 28, height: 0.5).offset(x: 14, y: row.minY - 5)
                }
                HStack(spacing: 10) {
                    BarIcon(symbol: item.symbol, glyph: item.glyph, width: 30, height: row.height)
                    Text(verbatim: item.title).appFont(.body).lineLimit(1).minimumScaleFactor(0.7)
                    Spacer(minLength: 4)
                    if item.isOn { Image(systemName: "checkmark").font(.system(size: 15, weight: .semibold)) }
                }
                .padding(.horizontal, 10)
                .foregroundStyle(isUnder ? AnyShapeStyle(Color(rgb: palette.card)) : item.isDestructive ? AnyShapeStyle(.red) : AnyShapeStyle(.theme(\.ink)))
                .frame(width: row.width - 12, height: row.height)
                .background { if isUnder { RoundedRectangle(cornerRadius: 12, style: .continuous).fill(.theme(\.accent)) } }
                .offset(x: 6, y: row.minY)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: item.title))
                .accessibilityAddTraits(item.isOn ? [.isButton, .isSelected] : .isButton)
                .accessibilityAction { picker.choose(i) }
            }
        }
        .frame(width: panel.frame.width, height: panel.frame.height, alignment: .topLeading)
        .background(Color(rgb: palette.card), in: shape)
        .overlay(shape.strokeBorder(.theme(\.line), lineWidth: 0.5))
        .shadow(color: .black.opacity(0.22), radius: 16, y: 5)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(verbatim: panel.title))
        .accessibilityAddTraits(.isModal)
        .accessibilityAction(.escape) { picker.close() }
    }
}

/// A tool in the bar the system has at the side of a closed iPhone Duo. A view and not a control of
/// the system, which would keep the touch: held, it opens the picker as in the bar of the app.
struct SideTool: View {
    @ObservedObject var tools: ToolState
    var slot: ToolSlot
    var customize: () -> Void
    @Environment(\.palette) private var palette
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        let selected = slot.id == tools.selectedID
        // As high as the buttons of the system: higher, Undo would have no room.
        BarIcon(symbol: slot.symbol, glyph: slot.glyph, width: 38, height: 38)
            .foregroundStyle(selected ? AnyShapeStyle(Color(rgb: palette.card)) : AnyShapeStyle(.theme(\.accent)))
            .background { if selected { Circle().fill(.theme(\.accent)) } }
            .opacity(isEnabled ? 1 : 0.3)
            .overlay { ToolTouches(picker: tools.picker, tap: { _ in tap() }, open: { open(from: $0, held: $1) }) }
            .allowsHitTesting(isEnabled)
            .accessibilityElement(children: .ignore)
            .accessibilityAction { tap() }
            .modifier(PickerAction(slot: slot, picker: tools.picker) { open(from: $0, held: false) })
            .accessibilityLabel(slot.title)
            .accessibilityHint(selected ? "Opens or closes the options" : "")
            .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }

    /// The bar of the system is over the picker: a tap there closes it, as anywhere else outside.
    private func tap() {
        if tools.picker.panel != nil { tools.picker.close() } else { tools.tapped(slot) }
    }

    private func open(from button: CGRect, held: Bool) {
        tools.picker.open(slot.title, ToolPicker.items(slot, tools: tools, customize: customize), from: button, beside: true, held: held)
    }
}

/// The touches of a tool, of the Pencil, of fingers and of a mouse: a tap, or a hold that goes on
/// into the picker. One recognizer follows the touch from the hold to when it is lifted.
struct ToolTouches: UIViewRepresentable {
    var picker: ToolPicker
    /// With the frame of the tool in the window.
    var tap: (CGRect) -> Void
    /// Opens the picker; whether the touch is still down.
    var open: (CGRect, Bool) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> UIView {
        let view = UIView(), to = context.coordinator
        view.isAccessibilityElement = false
        let hold = UILongPressGestureRecognizer(target: to, action: #selector(Coordinator.held))
        hold.minimumPressDuration = 0.3
        // The tip of a Pencil is never quite still.
        hold.allowableMovement = 14
        let tap = UITapGestureRecognizer(target: to, action: #selector(Coordinator.tapped))
        let secondary = UITapGestureRecognizer(target: to, action: #selector(Coordinator.clicked))
        secondary.buttonMaskRequired = .secondary
        secondary.allowedTouchTypes = [UITouch.TouchType.indirectPointer.rawValue as NSNumber]
        for gesture in [hold, tap, secondary] { view.addGestureRecognizer(gesture) }
        return view
    }

    func updateUIView(_ view: UIView, context: Context) { context.coordinator.parent = self }

    @MainActor final class Coordinator: NSObject {
        var parent: ToolTouches
        init(_ parent: ToolTouches) { self.parent = parent }

        private func frame(_ g: UIGestureRecognizer) -> CGRect { g.view.map { $0.convert($0.bounds, to: nil) } ?? .zero }

        /// Asked of the window itself: without one it would be of the display, which does not turn with it.
        private func place(_ g: UIGestureRecognizer) -> CGPoint { g.location(in: g.view?.window) }

        @objc func tapped(_ g: UITapGestureRecognizer) { parent.tap(frame(g)) }
        @objc func clicked(_ g: UITapGestureRecognizer) { parent.open(frame(g), false) }

        @objc func held(_ g: UILongPressGestureRecognizer) {
            switch g.state {
            case .began: parent.open(frame(g), true)
            case .changed: parent.picker.moved(to: place(g))
            case .ended: parent.picker.lifted(at: place(g))
            case .cancelled, .failed: parent.picker.close()
            default: break
            }
        }
    }
}
