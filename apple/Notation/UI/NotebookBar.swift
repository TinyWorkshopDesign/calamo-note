import SwiftUI

extension View {
    /// Floating surface of the bars: glass where the system has it, in the color of the theme.
    func barSurface(_ shape: some InsettableShape) -> some View { modifier(BarSurface(shape: shape)) }
}

private struct BarSurface<S: InsettableShape>: ViewModifier {
    @Environment(\.palette) private var palette
    var shape: S

    @ViewBuilder
    func body(content: Content) -> some View {
        // Touches between the buttons stay on the bar instead of drawing under it.
        let solid = content.background(shape.fill(Color.black.opacity(0.001)).onTapGesture {})
        let card = Color(rgb: palette.card)
        if #available(iOS 26, *) {
            solid.glassEffect(.regular.tint(card.opacity(0.75)), in: shape)
        } else {
            solid
                .background(card.opacity(0.7), in: shape)
                .background(.regularMaterial, in: shape)
                .overlay(shape.strokeBorder(.primary.opacity(0.1), lineWidth: 0.5).allowsHitTesting(false))
                .shadow(color: .black.opacity(0.12), radius: 8, y: 2)
        }
    }
}

extension View {
    /// Size of what is in a popover. On an iPhone, where it can be a sheet, all the room there is.
    @ViewBuilder
    func popoverSize(width: CGFloat, height: CGFloat) -> some View {
        if isPhone {
            frame(idealWidth: width, maxWidth: .infinity, idealHeight: height, maxHeight: .infinity)
        } else {
            frame(width: width, height: height)
        }
    }
}

extension View {
    /// The side of the display where the system has its bars: an iPhone Duo closed, or open on its side.
    @ViewBuilder
    func verticalBarEdge(_ edge: Binding<HorizontalEdge?>) -> some View {
        if #available(iOS 27.1, *) { modifier(VerticalBarEdge(edge: edge)) } else { self }
    }
}

@available(iOS 27.1, *)
private struct VerticalBarEdge: ViewModifier {
    @Binding var edge: HorizontalEdge?
    @Environment(\.toolbarVerticalEdge) private var system

    func body(content: Content) -> some View {
        content.onChange(of: system, initial: true) { edge = system }
    }
}

extension GeometryProxy {
    /// The fold that divides above and below, when an iPhone Duo stands half open like a laptop.
    var laptopFold: CGRect? {
        guard isPhone, #available(iOS 27.1, *) else { return nil }
        return reservedRegions(kind: .division).first { $0.isActive && $0.frame.width > $0.frame.height }?.frame
    }

    /// Where the fold that divides left and right begins, on an iPhone Duo that is half open.
    var foldX: CGFloat? {
        guard isPhone, #available(iOS 27.1, *) else { return nil }
        return reservedRegions(kind: .division).first { $0.isActive && $0.frame.height > $0.frame.width }?.frame.minX
    }
}

extension GeometryProxy {
    /// Room at the start of the bars, at 12 points from the side, for the buttons iPadOS puts
    /// in the corner of a window that does not fill the display.
    var windowButtons: CGFloat {
        guard !isPhone, !isMac, #available(iOS 26, *) else { return 0 }
        return max(0, containerCornerInsets.topLeading.width - 12)
    }
}

/// Measures shared by the bars and by the canvas under them.
enum BarMetrics {
    static let button: CGFloat = 44
    static let row: CGFloat = 46
    static let spacing: CGFloat = 8
    static let top: CGFloat = 4
    /// With the gap above the first page, room for the title.
    static let title: CGFloat = 20
    /// The line at the top of the notebook.
    static func header(_ size: CGSize) -> CGFloat { isShort(size) ? 44 : 52 }
    /// Narrower windows have the tools on a line of their own.
    static let compactWidth: CGFloat = 720

    static func isCompact(_ size: CGSize) -> Bool { size.width < compactWidth && !isShort(size) }

    /// An iPhone on its side, also a closed iPhone Duo: one line, with fewer buttons, leaves
    /// more of the page in sight.
    static func isShort(_ size: CGSize) -> Bool { isPhone && size.height < 500 && size.width >= 560 }

    /// Less than this for the tools of an iPhone: each of their two lines fits, or scrolls, by itself.
    static let narrowTools: CGFloat = TextOptions.width + 16

    static let search: CGFloat = 56
}

/// Button of a bar.
struct BarIcon: View {
    /// Of the system, unless there is one drawn for the app.
    var symbol = ""
    var glyph: String?
    var width = BarMetrics.button
    var height = BarMetrics.row
    var body: some View {
        Group {
            if let glyph { Image(glyph).resizable().frame(width: 23, height: 23) } else { Image(systemName: symbol).font(.system(size: 19)) }
        }
        .frame(width: width, height: height)
        .contentShape(Rectangle())
    }
}

/// How the tools are laid out, and their options beside them.
struct ToolFlow: Equatable {
    var isVertical = false
    /// Before the tools, which are at the bottom or on the right: these stay where they are.
    var optionsFirst = false
    var toolHeight = BarMetrics.row
    /// A column in an iPhone on its side, with nothing to spare.
    var isTight = false

    static let grip: CGFloat = 32
    static let columnTool: CGFloat = 42
    static let swatch: CGFloat = 32
    /// The controls of color and line, in a row.
    static let control: CGFloat = 32
    static let divider: CGFloat = 9
    var gripLength: CGFloat { isTight ? 26 : Self.grip }
    /// Of a column, at each end and around the divider.
    var end: CGFloat { isTight ? 3 : 6 }
    var gap: CGFloat { isTight ? 2 : 4 }
}

/// The tools and, below them, colors, sizes and line of the selected one.
struct ToolPanel<Extras: View>: View {
    @ObservedObject var tools: ToolState
    @ObservedObject private var pointer = PointerDevice.shared
    /// Screen points per page point at fit zoom, for the size preview.
    var scale: () -> CGFloat
    /// The keyboard goes back to the text being written.
    var resumeTyping: () -> Void = {}
    /// See `BarMetrics.narrowTools`.
    var narrow: CGFloat?
    /// How many buttons `extras` has.
    var extraCount = 0
    var flow = ToolFlow()
    /// Before the tools.
    var lead: AnyView?
    /// No when they are in the bar of the system: then only the options are here.
    var showsTools = true
    /// More buttons after the tools.
    @ViewBuilder var extras: Extras

    @Environment(\.palette) private var palette
    @State private var customizing = false
    @State private var editingColor: Int?
    @State private var editingSize: Int?

    var body: some View {
        // Scrolls sideways when the window is too narrow for every tool.
        Group {
            if flow.isVertical {
                column
            } else if let narrow {
                narrowRows.frame(width: narrow)
            } else {
                ViewThatFits(in: .horizontal) {
                    rows
                    ScrollView(.horizontal, showsIndicators: false) { rows }
                }
            }
        }
        .clipShape(shape)
        .barSurface(shape)
        .buttonStyle(.plain)
        .foregroundStyle(.theme(\.ink))
        .tint(Color(rgb: palette.ink))
        .animation(.snappy(duration: 0.2), value: tools.showsOptions)
        .sheet(isPresented: $customizing) { ToolboxEditor(tools: tools) }
    }

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: BarMetrics.row / 2, style: .continuous) }

    private var rows: some View {
        VStack(spacing: 0) {
            if tools.hasOptions, flow.optionsFirst {
                options
                Divider()
            }
            HStack(spacing: 0) { if showsTools { toolRow } }
            // Of the widest options: the tools stay where they are when changing tool.
            // (With a wider row below, SwiftUI would size the two forever.)
            .frame(minWidth: showsTools ? TextOptions.width + 16 : nil)
            if tools.hasOptions, !flow.optionsFirst {
                if showsTools { Divider() }
                options
            }
        }
        // As wide as the wider row, which the other one fills.
        .fixedSize()
    }

    private var narrowRows: some View {
        VStack(spacing: 0) {
            if tools.hasOptions, flow.optionsFirst {
                fitting(options)
                Divider()
            }
            if showsTools { toolRow }
            if tools.hasOptions, !flow.optionsFirst {
                if showsTools { Divider() }
                fitting(options)
            }
        }
    }

    /// At a side of the page. The options of a text or a table are elsewhere (`ToolDock`).
    private var column: some View {
        let opens = tools.hasOptions && !tools.hasWideOptions
        return HStack(spacing: 0) {
            if opens, flow.optionsFirst { fittingColumn(optionColumn) }
            toolColumn
                // Not a divider between the two, which would be as tall as the page.
                .overlay(alignment: flow.optionsFirst ? .leading : .trailing) {
                    if opens { Rectangle().fill(.theme(\.line)).frame(width: 0.5) }
                }
            if opens, !flow.optionsFirst { fittingColumn(optionColumn) }
        }
        .fixedSize(horizontal: true, vertical: false)
    }

    private func fittingColumn(_ column: some View) -> some View {
        ViewThatFits(in: .vertical) {
            column
            ScrollView(.vertical, showsIndicators: false) { column }
        }
    }

    private var toolColumn: some View {
        VStack(spacing: 0) {
            lead
            fittingColumn(VStack(spacing: 0) {
                if pointer.isConnected { arrowButton }
                ForEach(tools.slots) { toolButton($0) }
                rulerButton
            })
            Divider().frame(width: 26).padding(.vertical, flow.gap)
            colorControl
            lineControl
        }
        .padding(.vertical, flow.end)
        .frame(width: BarMetrics.row)
    }

    private var optionColumn: some View {
        let part = tools.shownPart
        return VStack(spacing: 0) {
            if tools.kind == .eraser { eraserMenu } else if part != .line { colors }
            if part != .colors {
                if part == .all { Divider().frame(width: 26).padding(.vertical, 4) }
                sizes
                if hasLine {
                    Divider().frame(width: 26).padding(.vertical, 4)
                    if part == .line { dashes } else { lineMenu }
                }
            }
        }
        .frame(width: BarMetrics.row)
        .padding(.vertical, 6)
    }

    private var hasLine: Bool { tools.kind == .pen || tools.kind == .highlighter }

    /// As wide as there is, scrolling sideways if it is wider than that.
    private func fitting(_ row: some View) -> some View {
        ViewThatFits(in: .horizontal) {
            row
            ScrollView(.horizontal, showsIndicators: false) { row }
        }
    }

    private var toolRow: some View {
        HStack(spacing: 0) {
            lead
            if narrow == nil { toolButtons } else { fitting(toolButtons) }
            Divider().frame(height: 22).padding(.horizontal, 4)
            colorControl
            lineControl
        }
        .padding(.horizontal, 8)
    }

    private var toolButtons: some View {
        HStack(spacing: 0) {
            if pointer.isConnected { arrowButton.frame(maxWidth: .infinity) }
            ForEach(tools.slots) { slot in
                toolButton(slot).frame(maxWidth: .infinity)
            }
            rulerButton.frame(maxWidth: .infinity)
            if extraCount > 0 {
                Divider().frame(height: 22).padding(.horizontal, 4)
                HStack(spacing: 0) { extras }.frame(maxWidth: .infinity)
            }
            // On an iPhone, only in the menu of every tool.
            if narrow == nil {
                Button { customizing = true } label: { BarIcon(glyph: "GlyphCustomize") }
                    .accessibilityLabel("Customize Toolbox")
                    .frame(maxWidth: .infinity)
            }
        }
    }

    // MARK: Color and line, closed

    private var controlWidth: CGFloat { flow.isVertical ? BarMetrics.row : narrow == nil ? 40 : ToolFlow.control }

    /// The color in use; opens the colors.
    private var colorControl: some View {
        let isOpen = tools.hasOptions && tools.shownPart == .colors, isUsed = tools.current.hasColor
        return Button { tools.toggleOptions(.colors) } label: {
            Circle()
                .fill(isUsed ? Color(rgba: tools.ink | 0xFF) : .clear)
                .overlay(Circle().strokeBorder(.primary.opacity(isUsed ? 0.3 : 0.6), lineWidth: isUsed ? 0.5 : 1.5))
                .frame(width: 22, height: 22)
                .modifier(OptionsControl(isOpen: isOpen, isUsed: isUsed, width: controlWidth, height: flow.toolHeight))
        }
        .disabled(!isUsed)
        .accessibilityLabel("Color")
        .accessibilityHint("Opens or closes the options")
        .accessibilityAddTraits(isOpen ? .isSelected : [])
    }

    /// The line in use, as thick and as broken; opens sizes and lines.
    private var lineControl: some View {
        let isOpen = tools.hasOptions && tools.shownPart == .line, isUsed = !tools.sizes.isEmpty && tools.kind != .text
        return Button { tools.toggleOptions(.line) } label: {
            wave(hasLine ? tools.current.dash : .solid, thickness: isUsed ? 1.5 + dot(tools.current.width) / 5 : 2)
                .frame(width: 24, height: 10)
                .modifier(OptionsControl(isOpen: isOpen, isUsed: isUsed, width: controlWidth, height: flow.toolHeight))
        }
        .disabled(!isUsed)
        .accessibilityLabel("Line")
        .accessibilityHint("Opens or closes the options")
        .accessibilityAddTraits(isOpen ? .isSelected : [])
    }

    private func wave(_ dash: LineDash, thickness: CGFloat = 3) -> some View {
        let pattern: [CGFloat] = switch dash {
        case .solid: []
        case .dashed: [7, 6]
        case .dotted: [0.1, 6]
        }
        return Wave().stroke(.primary, style: StrokeStyle(lineWidth: thickness, lineCap: .round, dash: pattern))
    }

    /// The types of line, one beside the other.
    private var dashes: some View {
        ForEach(LineDash.allCases) { dash in
            let selected = tools.current.dash == dash
            Button { tools.penDash = dash } label: {
                wave(dash)
                    .frame(width: 30, height: 10)
                    .frame(width: 44, height: flow.isVertical ? 36 : BarMetrics.row)
                    .background {
                        if selected { RoundedRectangle(cornerRadius: 11, style: .continuous).fill(.theme(\.selection)).frame(width: 42, height: 32) }
                    }
                    .contentShape(Rectangle())
            }
            .accessibilityLabel(Text(verbatim: dash.title))
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }

    /// Of a tool: 44 points, or a little less if they then all fit.
    private var toolWidth: CGFloat {
        if flow.isVertical { return BarMetrics.row }
        guard let narrow else { return BarMetrics.button }
        let count = tools.slots.count + 1 + extraCount + (pointer.isConnected ? 1 : 0)
        let controls = 2 * ToolFlow.control + ToolFlow.divider + (extraCount > 0 ? ToolFlow.divider : 0)
        return min(BarMetrics.button, max(33, (narrow - 16 - controls - (lead == nil ? 0 : ToolFlow.grip)) / CGFloat(count)))
    }

    /// Of a color or a size, also a little less if they then all fit with the line.
    private var swatchWidth: CGFloat {
        if flow.isVertical { return BarMetrics.row }
        guard let narrow else { return 36 }
        return min(36, max(32, (narrow - 16 - 22 - 46) / CGFloat(tools.colors.count + (palette.extraInk == nil ? 0 : 1) + tools.sizes.count)))
    }
    private var swatchHeight: CGFloat { flow.isVertical ? ToolFlow.swatch : BarMetrics.row }

    private var options: some View {
        let part = tools.shownPart
        return HStack(spacing: 0) {
            if tools.kind == .text {
                TextOptions(tools: tools, onClose: resumeTyping)
            } else if tools.kind == .table {
                TableOptions(tables: tools.tables)
            } else {
                if tools.kind == .eraser { eraserMode } else if part != .line { colors }
                if part != .colors {
                    if part == .all { Divider().padding(.horizontal, narrow == nil ? 8 : 5) }
                    sizes
                    if hasLine {
                        Divider().padding(.horizontal, narrow == nil ? 8 : 5)
                        if part == .line { dashes } else { lineMenu }
                    }
                }
            }
        }
        .padding(.horizontal, tools.hasWideOptions || narrow != nil ? 8 : 14)
        .frame(height: BarMetrics.row)
    }

    /// Tap selects; tapped again, it opens or closes the options below. Held, it opens what the
    /// tool can become (`ToolPicker`). The bar under the icon has the tool's color, to tell copies apart.
    @ViewBuilder
    private func toolButton(_ slot: ToolSlot) -> some View {
        let selected = slot.id == tools.selectedID
        Group {
            if isMac {
                // A menu rather than a context menu, which would lift the icon out of the bar.
                Menu {
                    SlotStyleItems(tools: tools, slot: slot)
                    SlotActionItems(tools: tools, slot: slot) { customizing = true }
                } label: {
                    toolIcon(slot, selected: selected)
                } primaryAction: {
                    tools.tapped(slot)
                }
            } else {
                toolIcon(slot, selected: selected)
                    .overlay { ToolTouches(picker: tools.picker, tap: { _ in tools.tapped(slot) }, open: { pick(slot, from: $0, held: $1) }) }
                    .accessibilityElement(children: .ignore)
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction { tools.tapped(slot) }
                    .modifier(PickerAction(slot: slot, picker: tools.picker) { pick(slot, from: $0, held: false) })
            }
        }
        .accessibilityLabel(slot.title)
        .accessibilityHint(selected ? "Opens or closes the options" : "")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func pick(_ slot: ToolSlot, from button: CGRect, held: Bool) {
        tools.picker.open(slot.title, ToolPicker.items(slot, tools: tools) { customizing = true }, from: button, beside: flow.isVertical, held: held)
    }

    private func toolIcon(_ slot: ToolSlot, selected: Bool) -> some View {
        BarIcon(symbol: slot.symbol, glyph: slot.glyph, width: toolWidth, height: flow.toolHeight)
            .symbolVariant(selected ? .fill : .none)
            .foregroundStyle(selected ? .theme(\.accent) : .theme(\.ink))
            .background {
                if selected {
                    RoundedRectangle(cornerRadius: 14, style: .continuous)
                        .fill(.theme(\.selection))
                        .padding(flow.isVertical ? 2 : 3)
                }
            }
            .overlay(alignment: .bottom) {
                if slot.hasColor || selected {
                    Capsule()
                        .fill(slot.hasColor ? Color(rgba: slot.color | 0xFF) : .primary)
                        .overlay(Capsule().stroke(.primary.opacity(0.5), lineWidth: 0.75))
                        .frame(width: selected ? 20 : 10, height: 3)
                        .padding(.bottom, flow.isTight ? 1 : flow.isVertical ? 3 : 5)
                }
            }
    }

    /// Selects with the mouse.
    private var arrowButton: some View {
        let selected = tools.kind == .select
        return Button { tools.select(.select) } label: {
            BarIcon(glyph: "GlyphSelect", width: toolWidth, height: flow.toolHeight)
                .foregroundStyle(selected ? .theme(\.accent) : .theme(\.ink))
                .overlay(alignment: .bottom) {
                    if selected { Capsule().fill(.primary).frame(width: 24, height: 3.5).padding(.bottom, 5) }
                }
        }
        .accessibilityLabel("Select")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// On or off beside the selected tool, not instead of it.
    private var rulerButton: some View {
        Button { tools.showsRuler.toggle() } label: {
            BarIcon(glyph: "GlyphRuler", width: toolWidth, height: flow.toolHeight)
                .foregroundStyle(tools.showsRuler ? .theme(\.accent) : .theme(\.ink))
                .background {
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .fill(.primary.opacity(tools.showsRuler ? 0.14 : 0))
                        .frame(width: 38, height: 34)
                }
        }
        .accessibilityLabel("Ruler")
        .accessibilityAddTraits(tools.showsRuler ? .isSelected : [])
    }

    @ViewBuilder
    private var colors: some View {
        swatches
        if let extra = palette.extraInk.map({ $0 << 8 | 0xFF }), tools.kind != .highlighter, tools.kind != .eraser, !tools.colors.isEmpty {
            // Of the theme: the others stay as they were chosen.
            let selected = tools.ink == extra && tools.colorIndex < 0
            Button { tools.ink = extra } label: { swatch(extra, selected: selected) }
                .accessibilityLabel("Sepia")
                .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }

    private func swatch(_ rgba: UInt32, selected: Bool) -> some View {
        Circle()
            .fill(Color(rgba: rgba | 0xFF))
            .overlay(Circle().strokeBorder(.primary.opacity(0.25), lineWidth: 0.5))
            .frame(width: 23, height: 23)
            .padding(3.5)
            .overlay(Circle().strokeBorder(.theme(\.ink), lineWidth: selected ? 2 : 0))
            .frame(width: swatchWidth, height: swatchHeight)
            .contentShape(Rectangle())
    }

    private var swatches: some View {
        ForEach(Array(tools.colors.enumerated()), id: \.offset) { i, rgba in
            let selected = tools.colorIndex == i
            Menu {
                Button { editingColor = i } label: { Label("Edit Color", systemImage: "eyedropper") }
            } label: {
                swatch(rgba, selected: selected)
            }
            primaryAction: {
                if selected { editingColor = i } else { tools.colorIndex = i }
            }
            .popover(isPresented: Binding(get: { editingColor == i }, set: { if !$0, editingColor == i { editingColor = nil } })) {
                SwatchColorPicker(initial: rgba) { tools.setColor($0, at: i) }
                    .popoverSize(width: 340, height: 520)
            }
            .accessibilityLabel("Color \(i + 1)")
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }

    private var eraserMode: some View {
        Picker("Eraser mode", selection: $tools.eraserPartial) {
            Text("Partial").tag(true)
            Text("Stroke").tag(false)
        }
        .pickerStyle(.segmented)
        .frame(width: 180)
    }

    /// The same where there is only the width of a button.
    private var eraserMenu: some View {
        Menu {
            Picker("Eraser mode", selection: $tools.eraserPartial) {
                Text("Partial").tag(true)
                Text("Whole Strokes").tag(false)
            }
        } label: {
            BarIcon(symbol: tools.eraserPartial ? "circle.lefthalf.filled" : "scribble", width: BarMetrics.row, height: 42)
        }
        .accessibilityLabel("Eraser mode")
        .accessibilityValue(tools.eraserPartial ? loc("Partial") : loc("Whole Strokes"))
    }

    /// Three sizes; the selected one, tapped again, opens a slider to change it.
    private var sizes: some View {
        ForEach(Array(tools.sizes.enumerated()), id: \.offset) { i, size in
            let selected = tools.sizeIndex == i
            Menu {
                Button {
                    tools.sizeIndex = i
                    editingSize = i
                } label: {
                    Label("Edit Size", systemImage: "lineweight")
                }
            } label: {
                Circle()
                    .fill(.primary.opacity(selected ? 0.22 : 0.08))
                    .overlay { Circle().fill(.primary).frame(width: dot(size), height: dot(size)) }
                    .overlay(Circle().strokeBorder(Color.accentColor, lineWidth: selected ? 2 : 0))
                    .frame(width: 28, height: 28)
                    .frame(width: swatchWidth, height: swatchHeight)
                    .contentShape(Rectangle())
            }
            primaryAction: {
                if selected { editingSize = i } else { tools.sizeIndex = i }
            }
            .popover(isPresented: Binding(get: { editingSize == i }, set: { if !$0, editingSize == i { editingSize = nil } })) {
                VStack(spacing: 4) {
                    SizePreview(tools: tools, scale: scale(), floating: false)
                    Slider(value: Binding(get: { tools.widthSlider }, set: { tools.resize(to: $0, at: i) }), in: 0...1)
                        .tint(.accentColor)
                        .accessibilityLabel("Size")
                        .accessibilityValue(loc("\(decimal(size)) points"))
                }
                .padding(16)
                .frame(width: 280)
                .presentationCompactAdaptation(.popover)
            }
            .help(selected ? loc("Edit Size") : loc("\(decimal(size)) points"))
            .accessibilityLabel(loc("Size \(i + 1), \(decimal(size)) points"))
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }

    /// Diameter of the dot for a size, within the range of the tool.
    private func dot(_ size: Double) -> CGFloat {
        guard let r = ToolState.widthRanges[tools.kind] else { return 8 }
        return 3 + 17 * CGFloat(log(max(size, r.lowerBound) / r.lowerBound) / log(r.upperBound / r.lowerBound))
    }

    private var lineMenu: some View {
        Menu {
            SlotStyleItems(tools: tools, slot: tools.current)
        } label: {
            wave(tools.current.dash)
                .frame(width: 34, height: 12)
                .frame(width: 46, height: flow.isVertical ? 42 : BarMetrics.row)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(tools.kind == .pen ? "Pen type and line" : "Line")
    }

}

/// Around the closed control of color or line: marked while its options are open.
private struct OptionsControl: ViewModifier {
    var isOpen: Bool
    var isUsed: Bool
    var width: CGFloat
    var height: CGFloat

    func body(content: Content) -> some View {
        content
            .opacity(isUsed ? 1 : 0.3)
            .frame(width: width, height: height)
            .background {
                if isOpen { RoundedRectangle(cornerRadius: 11, style: .continuous).fill(.theme(\.selection)).frame(width: width - 2, height: min(34, height)) }
            }
            .contentShape(Rectangle())
    }
}

/// The picker of a tool for who can not hold it, as with VoiceOver.
struct PickerAction: ViewModifier {
    var slot: ToolSlot
    var picker: ToolPicker
    var open: (CGRect) -> Void
    @State private var frame = CGRect.zero

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frame = $0 }
            .accessibilityAction(named: Text("\(slot.title) options")) { open(frame) }
    }
}

/// Page in view: appears when it changes, then goes away.
struct PageIndicator: View {
    var page: Int
    var count: Int
    var action: () -> Void
    @State private var visible = false

    var body: some View {
        Button(action: action) {
            Text("\(min(page + 1, max(count, 1))) / \(count)")
                .appFont(.subheadline, digits: true)
                .padding(.horizontal, 14)
                .padding(.vertical, 7)
                .barSurface(Capsule())
        }
        .buttonStyle(.plain)
        .opacity(visible ? 1 : 0)
        .allowsHitTesting(visible)
        .accessibilityLabel("Page \(page + 1) of \(count)")
        .task(id: [page, count]) {
            withAnimation(.easeOut(duration: 0.15)) { visible = count > 1 }
            try? await Task.sleep(for: .seconds(2))
            if !Task.isCancelled { withAnimation(.easeOut(duration: 0.4)) { visible = false } }
        }
    }
}
