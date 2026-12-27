import SwiftUI

extension View {
    /// Floating surface of the bars: glass where the system has it.
    @ViewBuilder
    func barSurface(_ shape: some InsettableShape) -> some View {
        // Touches between the buttons stay on the bar instead of drawing under it.
        let solid = background(shape.fill(Color.black.opacity(0.001)).onTapGesture {})
        if #available(iOS 26, *) {
            solid.glassEffect(.regular, in: shape)
        } else {
            solid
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
    /// Narrower windows have the tools on a line of their own.
    static let compactWidth: CGFloat = 720

    static func isCompact(_ size: CGSize) -> Bool { size.width < compactWidth && !isShort(size) }

    /// An iPhone on its side, also a closed iPhone Duo: one line, with fewer buttons, leaves
    /// more of the page in sight.
    static func isShort(_ size: CGSize) -> Bool { isPhone && size.height < 500 && size.width >= 560 }

    /// Less than this for the tools of an iPhone: each of their two lines fits, or scrolls, by itself.
    static let narrowTools: CGFloat = TextOptions.width + 16

    /// Width for the tools when they have to be narrow, nil when there is room.
    static func narrowTools(_ size: CGSize, buttons: Int) -> CGFloat? {
        guard isPhone else { return nil }
        // At the sides of the bars, 12 points; beside the tools, back and the other buttons.
        let room = size.width - 24 - (isCompact(size) ? 0 : row + CGFloat(buttons) * button + 12 + 2 * spacing)
        return room < narrowTools ? room : nil
    }

    /// Room for the bars. The options open over the page, which does not move.
    static func height(_ size: CGSize, searching: Bool, isToolsOnly: Bool = false, isToolless: Bool = false) -> CGFloat {
        top + (isToolless ? 0 : row) + title + (isCompact(size) && !isToolsOnly ? row + spacing : 0) + (searching ? 56 : 0)
    }
}

/// Left and right parts at the edges; the middle one centered in the window, or
/// moved aside as much as needed.
struct BarLayout: Layout {
    var compact: Bool
    /// Left free before the first part.
    var start: CGFloat = 0

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? 1000, s = sizes(width, subviews)
        let edges = max(s[0].height, s[2].height)
        return CGSize(width: width, height: compact ? edges + BarMetrics.spacing + s[1].height : max(edges, s[1].height))
    }

    func placeSubviews(in b: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let s = sizes(b.width, subviews), gap = BarMetrics.spacing
        subviews[0].place(at: CGPoint(x: b.minX + start, y: b.minY), proposal: ProposedViewSize(s[0]))
        subviews[2].place(at: CGPoint(x: b.maxX - s[2].width, y: b.minY), proposal: ProposedViewSize(s[2]))
        var x = b.midX - s[1].width / 2, y = b.minY
        if compact {
            y += max(s[0].height, s[2].height) + gap
        } else {
            x = max(min(x, b.maxX - s[2].width - gap - s[1].width), b.minX + start + s[0].width + gap)
        }
        subviews[1].place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(s[1]))
    }

    private func sizes(_ width: CGFloat, _ subviews: Subviews) -> [CGSize] {
        let left = subviews[0].sizeThatFits(.unspecified), right = subviews[2].sizeThatFits(.unspecified)
        let room = compact ? width : max(0, width - start - left.width - right.width - 2 * BarMetrics.spacing)
        return [left, subviews[1].sizeThatFits(ProposedViewSize(width: room, height: nil)), right]
    }
}

/// Button of a bar.
struct BarIcon: View {
    var symbol: String
    var width = BarMetrics.button
    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 19))
            .frame(width: width, height: BarMetrics.row)
            .contentShape(Rectangle())
    }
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
    var extraCount = 1
    /// No when they are in the bar of the system: then only the options are here.
    var showsTools = true
    /// More buttons after the tools.
    @ViewBuilder var extras: Extras

    @State private var customizing = false
    @State private var editingColor: Int?
    @State private var editingSize: Int?

    var body: some View {
        // Scrolls sideways when the window is too narrow for every tool.
        Group {
            if let narrow {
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
        .foregroundStyle(.primary)
        .tint(.primary)
        .animation(.snappy(duration: 0.2), value: tools.showsOptions)
        .sheet(isPresented: $customizing) { ToolboxEditor(tools: tools) }
    }

    private var shape: RoundedRectangle { RoundedRectangle(cornerRadius: BarMetrics.row / 2, style: .continuous) }

    private var rows: some View {
        VStack(spacing: 0) {
            toolRow
            // Of the widest options: the tools stay where they are when changing tool.
            // (With a wider row below, SwiftUI would size the two forever.)
            .frame(minWidth: TextOptions.width + 16)
            if tools.hasOptions {
                Divider()
                options
            }
        }
        // As wide as the wider row, which the other one fills.
        .fixedSize()
    }

    private var narrowRows: some View {
        VStack(spacing: 0) {
            if showsTools { fitting(toolRow) }
            if tools.hasOptions {
                if showsTools { Divider() }
                fitting(options)
            }
        }
    }

    /// As wide as there is, scrolling sideways if it is wider than that.
    private func fitting(_ row: some View) -> some View {
        ViewThatFits(in: .horizontal) {
            row
            ScrollView(.horizontal, showsIndicators: false) { row }
        }
    }

    private var toolRow: some View {
        HStack(spacing: 0) {
            if pointer.isConnected { arrowButton.frame(maxWidth: .infinity) }
            ForEach(tools.slots) { slot in
                toolButton(slot).frame(maxWidth: .infinity)
            }
            rulerButton.frame(maxWidth: .infinity)
            Divider().frame(height: 22).padding(.horizontal, 4)
            HStack(spacing: 0) { extras }.frame(maxWidth: .infinity)
            // On an iPhone, only in the menu of every tool.
            if narrow == nil {
                Button { customizing = true } label: { BarIcon(symbol: "slider.horizontal.3") }
                    .accessibilityLabel("Customize Toolbox")
                    .frame(maxWidth: .infinity)
            }
        }
        .padding(.horizontal, 8)
    }

    /// Of a tool: 44 points, or a little less if they then all fit.
    private var toolWidth: CGFloat {
        guard let narrow else { return BarMetrics.button }
        let count = tools.slots.count + 1 + extraCount + (pointer.isConnected ? 1 : 0)
        return min(BarMetrics.button, max(38, (narrow - 25) / CGFloat(count)))
    }

    /// Of a color or a size, also a little less if they then all fit with the line.
    private var swatchWidth: CGFloat {
        guard let narrow else { return 36 }
        return min(36, max(32, (narrow - 16 - 22 - 46) / CGFloat(tools.colors.count + tools.sizes.count)))
    }

    private var options: some View {
        HStack(spacing: 0) {
            if tools.kind == .text {
                TextOptions(tools: tools, onClose: resumeTyping)
            } else {
                if tools.kind == .eraser { eraserMode } else { colors }
                Divider().padding(.horizontal, narrow == nil ? 8 : 5)
                sizes
                if tools.kind == .pen || tools.kind == .highlighter {
                    Divider().padding(.horizontal, narrow == nil ? 8 : 5)
                    lineMenu
                }
            }
        }
        .padding(.horizontal, tools.kind == .text || narrow != nil ? 8 : 14)
        .frame(height: BarMetrics.row)
    }

    /// Tap selects; tapped again, it opens or closes the options below. The bar
    /// under the icon has the tool's color, to tell copies apart.
    private func toolButton(_ slot: ToolSlot) -> some View {
        let selected = slot.id == tools.selectedID
        // A menu rather than a context menu, which would lift the icon out of the bar.
        return Menu {
            SlotStyleItems(tools: tools, slot: slot)
            SlotActionItems(tools: tools, slot: slot) { customizing = true }
        } label: {
            BarIcon(symbol: slot.symbol, width: toolWidth)
                .symbolVariant(selected ? .fill : .none)
                .opacity(selected ? 1 : 0.7)
                .background {
                    if selected {
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.accentColor.opacity(0.16))
                            .padding(3)
                    }
                }
                .overlay(alignment: .bottom) {
                    if slot.hasColor || selected {
                        Capsule()
                            .fill(slot.hasColor ? Color(rgba: slot.color | 0xFF) : .primary)
                            .overlay(Capsule().stroke(.primary.opacity(0.5), lineWidth: 0.75))
                            .frame(width: selected ? 24 : 10, height: 3.5)
                            .padding(.bottom, 5)
                    }
                }
        }
        primaryAction: {
            tools.tapped(slot)
        }
        .accessibilityLabel(slot.title)
        .accessibilityHint(selected ? "Opens or closes the options" : "")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    /// Selects with the mouse.
    private var arrowButton: some View {
        let selected = tools.kind == .select
        return Button { tools.select(.select) } label: {
            BarIcon(symbol: "cursorarrow", width: toolWidth)
                .symbolVariant(selected ? .fill : .none)
                .opacity(selected ? 1 : 0.6)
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
            BarIcon(symbol: "ruler", width: toolWidth)
                .opacity(tools.showsRuler ? 1 : 0.6)
                .background {
                    RoundedRectangle(cornerRadius: 11, style: .continuous)
                        .fill(.primary.opacity(tools.showsRuler ? 0.14 : 0))
                        .frame(width: 38, height: 34)
                }
        }
        .accessibilityLabel("Ruler")
        .accessibilityAddTraits(tools.showsRuler ? .isSelected : [])
    }

    private var colors: some View {
        ForEach(Array(tools.colors.enumerated()), id: \.offset) { i, rgba in
            let selected = tools.colorIndex == i
            Menu {
                Button { editingColor = i } label: { Label("Edit Color", systemImage: "eyedropper") }
            } label: {
                Circle()
                    .fill(Color(rgba: rgba | 0xFF))
                    .overlay(Circle().strokeBorder(.primary.opacity(0.25), lineWidth: 0.5))
                    .frame(width: 23, height: 23)
                    .padding(3.5)
                    .overlay(Circle().strokeBorder(.primary, lineWidth: selected ? 2 : 0))
                    .frame(width: swatchWidth, height: BarMetrics.row)
                    .contentShape(Rectangle())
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
                    .frame(width: swatchWidth, height: BarMetrics.row)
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
            Wave()
                .stroke(.primary, style: StrokeStyle(lineWidth: 3, lineCap: .round, dash: dash))
                .frame(width: 34, height: 12)
                .frame(width: 46, height: BarMetrics.row)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(tools.kind == .pen ? "Pen type and line" : "Line")
    }

    private var dash: [CGFloat] {
        switch tools.current.dash {
        case .solid: return []
        case .dashed: return [7, 6]
        case .dotted: return [0.1, 6]
        }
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
