import SwiftUI

/// The edge of the page where the tools are.
enum DockEdge: String, CaseIterable, Identifiable {
    case bottom, top, left, right
    var id: String { rawValue }

    /// Each kind of window remembers its own.
    enum Room: String { case regular, compact, short }
    static func key(_ room: Room) -> String { "notation.dock.\(room.rawValue)" }
    static func usual(_ room: Room) -> DockEdge { room != .short ? .bottom : WritingHand.current == .right ? .right : .left }

    var name: String {
        switch self {
        case .bottom: return loc("At the Bottom")
        case .top: return loc("At the Top")
        case .left: return loc("Left")
        case .right: return loc("Right")
        }
    }

    var symbol: String {
        switch self {
        case .bottom: return "rectangle.bottomthird.inset.filled"
        case .top: return "rectangle.topthird.inset.filled"
        case .left: return "rectangle.leftthird.inset.filled"
        case .right: return "rectangle.rightthird.inset.filled"
        }
    }

    var isVertical: Bool { self == .left || self == .right }

    var alignment: Alignment {
        switch self {
        case .bottom: return .bottom
        case .top: return .top
        case .left: return .leading
        case .right: return .trailing
        }
    }

    /// The nearest to a point.
    static func nearest(_ p: CGPoint, in size: CGSize) -> DockEdge {
        let distances: [(DockEdge, CGFloat)] = [(.bottom, size.height - p.y), (.top, p.y), (.left, p.x), (.right, size.width - p.x)]
        return distances.min { $0.1 < $1.1 }!.0
    }

    /// Room the tools take from the page, inside the safe area. The options open over it.
    static let thickness: CGFloat = BarMetrics.row + 16
    var insets: UIEdgeInsets {
        UIEdgeInsets(top: self == .top ? Self.thickness : 0, left: self == .left ? Self.thickness : 0,
                     bottom: self == .bottom ? Self.thickness : 0, right: self == .right ? Self.thickness : 0)
    }
}

/// The tools on an edge of the page. The grip takes them to another one; a tap on it, or a key,
/// asks for the edge instead.
struct ToolDock: View {
    @ObservedObject var tools: ToolState
    @Binding var edge: DockEdge
    var scale: () -> CGFloat
    var resumeTyping: () -> Void

    @State private var drag: CGSize?
    @State private var target: DockEdge?
    @State private var choosing = false
    /// Size of what the edges are of.
    @State private var space = CGSize(width: 1, height: 1)
    @FocusState private var gripFocused: Bool
    @ObservedObject private var pointer = PointerDevice.shared
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.palette) private var palette

    private static let spaceName = "dock"

    var body: some View {
        GeometryReader { geo in
            let room = CGSize(width: geo.size.width - 16, height: geo.size.height - 16)
            ZStack {
                if drag != nil { places }
                ToolPanel(tools: tools, scale: scale, resumeTyping: resumeTyping, narrow: narrow(room), flow: flow(room), lead: AnyView(grip)) { EmptyView() }
                    .shadow(color: .black.opacity(drag == nil ? 0 : 0.25), radius: 14, y: 4)
                    .offset(drag ?? .zero)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: edge.alignment)
                if edge.isVertical, tools.kind == .text, tools.hasOptions {
                    // Too wide to go beside them.
                    ToolPanel(tools: tools, scale: scale, resumeTyping: resumeTyping,
                              narrow: room.width < TextOptions.width + 16 ? room.width : nil, showsTools: false) { EmptyView() }
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                }
            }
            .padding(8)
            .coordinateSpace(.named(Self.spaceName))
            .onChange(of: geo.size, initial: true) { space = geo.size }
        }
    }

    private func narrow(_ room: CGSize) -> CGFloat? {
        isPhone && !edge.isVertical && room.width < BarMetrics.narrowTools ? room.width : nil
    }

    private func flow(_ room: CGSize) -> ToolFlow {
        let count = CGFloat(tools.slots.count + 1 + (pointer.isConnected ? 1 : 0)), extra: CGFloat = palette.extraInk == nil ? 0 : 1
        if edge.isVertical {
            let free = room.height - ToolFlow.grip - ToolFlow.ends
            let isInline = free >= count * ToolFlow.columnTool + ToolFlow.columnOptions + extra * ToolFlow.swatch
            let height = min(ToolFlow.columnTool, max(36, free / count))
            return ToolFlow(isVertical: true, isInline: isInline, optionsFirst: edge == .right, toolHeight: height)
        }
        // With the button to customize them.
        let isInline = room.width >= ToolFlow.grip + (count + 1) * BarMetrics.button + ToolFlow.ends + ToolFlow.rowOptions + extra * 36
        return ToolFlow(isInline: isInline, optionsFirst: edge == .bottom)
    }

    /// Where they would go.
    private var places: some View {
        ForEach(DockEdge.allCases) { place in
            let isTarget = place == target
            Capsule()
                .fill(isTarget ? AnyShapeStyle(.theme(\.accent).opacity(0.35)) : AnyShapeStyle(.theme(\.ink).opacity(0.1)))
                .frame(maxWidth: place.isVertical ? 12 : 220, maxHeight: place.isVertical ? 220 : 12)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: place.alignment)
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private var grip: some View {
        let isVertical = edge.isVertical
        return Image("GlyphGrip")
            .resizable()
            .frame(width: 20, height: 20)
            .rotationEffect(.degrees(isVertical ? 90 : 0))
            .foregroundStyle(.theme(\.secondary))
            .frame(width: isVertical ? BarMetrics.row : ToolFlow.grip, height: isVertical ? ToolFlow.grip : BarMetrics.row)
            .background { if gripFocused { RoundedRectangle(cornerRadius: 10).strokeBorder(.theme(\.accent), lineWidth: 2) } }
            .contentShape(Rectangle())
            .hoverEffect(.highlight)
            .gesture(DragGesture(minimumDistance: 4, coordinateSpace: .named(Self.spaceName)).onChanged { g in
                drag = g.translation
                let now = DockEdge.nearest(g.location, in: space)
                if now != target { withAnimation(.easeOut(duration: 0.12)) { target = now } }
            }.onEnded { g in
                let to = DockEdge.nearest(g.location, in: space)
                withAnimation(reduceMotion ? nil : .snappy(duration: 0.28)) { (drag, target, edge) = (nil, nil, to) }
            })
            .onTapGesture { choosing = true }
            .focusable()
            .focused($gripFocused)
            .focusEffectDisabled()
            .onKeyPress(keys: [.return, .space]) { _ in
                choosing = true
                return .handled
            }
            .popover(isPresented: $choosing) {
                DockEdgeChoice(edge: edge) { place in
                    choosing = false
                    move(to: place)
                }
            }
            .help(loc("Move Tools"))
            .accessibilityElement()
            .accessibilityLabel("Move Tools")
            .accessibilityValue(edge.name)
            .accessibilityHint("Drag to an edge, or activate to choose one")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { choosing = true }
            .accessibilityActions {
                ForEach(DockEdge.allCases.filter { $0 != edge }) { place in Button(place.name) { move(to: place) } }
            }
    }

    private func move(to place: DockEdge) {
        withAnimation(reduceMotion ? nil : .snappy(duration: 0.28)) { edge = place }
    }
}

private struct DockEdgeChoice: View {
    var edge: DockEdge
    var choose: (DockEdge) -> Void
    @FocusState private var focused: DockEdge?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Move Tools").appFont(.subheadline, weight: .semibold).foregroundStyle(.secondary).padding(.horizontal, 16).padding(.vertical, 8)
            ForEach(DockEdge.allCases) { place in
                Button { choose(place) } label: {
                    HStack(spacing: 12) {
                        Image(systemName: place.symbol).frame(width: 24)
                        Text(place.name).appFont(.body)
                        Spacer(minLength: 24)
                        if place == edge { Image(systemName: "checkmark").foregroundStyle(.theme(\.accent)) }
                    }
                    .padding(.horizontal, 16)
                    .frame(minHeight: 44)
                    .background { if focused == place { RoundedRectangle(cornerRadius: 10).fill(.theme(\.selection)).padding(.horizontal, 6) } }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .focusable()
                .focused($focused, equals: place)
                .onKeyPress(keys: [.return, .space]) { _ in
                    choose(place)
                    return .handled
                }
                .accessibilityAddTraits(place == edge ? .isSelected : [])
            }
        }
        .onKeyPress(keys: [.upArrow, .downArrow]) { press in
            let all = DockEdge.allCases, i = focused.flatMap(all.firstIndex) ?? 0
            focused = all[min(max(i + (press.key == .downArrow ? 1 : -1), 0), all.count - 1)]
            return .handled
        }
        .onAppear { focused = edge }
        .padding(.vertical, 8)
        .frame(minWidth: 220)
        .presentationCompactAdaptation(.popover)
    }
}
