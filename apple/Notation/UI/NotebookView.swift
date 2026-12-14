import Combine
import SwiftUI
import UIKit

/// An open notebook: tool bar and canvas.
struct NotebookView: View {
    @ObservedObject var session: NotebookSession
    var onClose: () -> Void

    @StateObject private var tools = ToolState()
    @StateObject private var canvas = CanvasController()
    @State private var shownPage = 0
    @State private var scrollRequest: ScrollRequest?
    @State private var renaming = false
    @State private var newTitle = ""
    /// Where the floating tool palette is shown (canvas coordinates), if it is.
    @State private var paletteAt: CGPoint?
    @State private var squeezeStart: Date?

    var body: some View {
        VStack(spacing: 0) {
            toolbar
            Divider()
            CanvasRepresentable(session: session, tools: tools, controller: canvas, shownPage: $shownPage,
                                scrollRequest: $scrollRequest,
                                onPencilGesture: handlePencil, onFinishedErasing: finishedErasing)
                .ignoresSafeArea(edges: .bottom)
                .overlay { SelectionMenu(controller: canvas) }
                .overlay { floatingPalette }
        }
        .background(Color(uiColor: .systemBackground))
        .onAppear {
            // Debug: `-showPalette YES` opens the floating palette (the simulator cannot squeeze).
            if UserDefaults.standard.bool(forKey: "showPalette") { paletteAt = CGPoint(x: 420, y: 560) }
        }
        .alert("Rename Notebook", isPresented: $renaming) {
            TextField("Title", text: $newTitle)
            Button("Cancel", role: .cancel) {}
            Button("Rename") { session.setTitle(newTitle.trimmingCharacters(in: .whitespaces)) }
        }
        .alert("Storage error", isPresented: Binding(get: { session.lastError != nil }, set: { if !$0 { session.lastError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(session.lastError ?? "")
        }
    }

    private var pages: [PageInfo] { session.info.pages }

    /// Runs the action configured for a Pencil double tap or squeeze.
    /// Returns true if something changed.
    private func handlePencil(_ gesture: PencilGesture, at location: CGPoint?) -> Bool {
        let action = PencilSettings.action(for: gesture)
        if action == .holdEraser {
            // Hold: eraser while squeezing. Quick squeeze: eraser on / off.
            switch gesture {
            case .squeezeBegan:
                squeezeStart = Date()
                if tools.kind == .eraser { return false }
                tools.beginHeldEraser()
                return true
            case .squeeze:
                let quick = Date().timeIntervalSince(squeezeStart ?? .distantPast) < PencilSettings.quickSqueeze
                if tools.isHoldingEraser {
                    if quick { tools.keepHeldEraser() } else { tools.endHeldEraser() }
                    return !quick
                }
                if quick && tools.kind == .eraser {
                    tools.returnToInk()
                    return true
                }
                return false
            default:
                tools.endHeldEraser()
                return true
            }
        }
        // Other actions run once: on double tap, or when the squeeze is released.
        guard gesture == .doubleTap || gesture == .squeeze else { return false }
        switch action {
        case .toggleEraser: tools.toggleEraser()
        case .previousTool: tools.switchToPrevious()
        case .undo: session.undo()
        case .showPalette:
            paletteAt = paletteAt == nil ? (location ?? CGPoint(x: -1, y: -1)) : nil
        case .system, .nothing, .holdEraser: return false
        }
        return true
    }

    /// After erasing, optionally go back to the last ink tool.
    private func finishedErasing() {
        guard UserDefaults.standard.bool(forKey: PencilSettings.autoDeselectEraserKey),
              tools.kind == .eraser, !tools.isHoldingEraser else { return }
        tools.returnToInk()
    }

    @ViewBuilder
    private var floatingPalette: some View {
        if let p = paletteAt {
            GeometryReader { geo in
                let size = geo.size
                // Above the Pencil tip, kept on screen; centered if the tip is unknown.
                let x = p.x < 0 ? size.width / 2 : min(max(p.x, 280), size.width - 280)
                let y = p.y < 0 ? size.height / 2 : min(max(p.y - 70, 40), size.height - 40)
                ZStack {
                    Color.black.opacity(0.001)
                        .onTapGesture { paletteAt = nil }
                    ToolPalette(tools: tools) { paletteAt = nil }
                        .font(.title3)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                        .background(.regularMaterial, in: Capsule())
                        .shadow(color: .black.opacity(0.2), radius: 10, y: 3)
                        .fixedSize()
                        .position(x: x, y: y)
                }
            }
        }
    }
    private var currentPage: PageInfo? { pages.indices.contains(shownPage) ? pages[shownPage] : pages.last }

    private var toolbar: some View {
        HStack(spacing: 12) {
            Button {
                onClose()
            } label: {
                Image(systemName: "chevron.left")
                    .frame(width: 28, height: 32)
            }
            .accessibilityLabel("Notebooks")
            Button {
                newTitle = session.info.title
                renaming = true
            } label: {
                Text(session.info.title.isEmpty ? "Untitled" : session.info.title)
                    .font(.headline)
                    .lineLimit(1)
                    .foregroundStyle(.primary)
            }
            .frame(minWidth: 60, maxWidth: 220, alignment: .leading)
            .layoutPriority(1)

            Spacer(minLength: 8)

            ToolPalette(tools: tools)

            Spacer(minLength: 8)

            Button { session.undo() } label: { Image(systemName: "arrow.uturn.backward") }
                .disabled(!session.info.canUndo)
                .accessibilityLabel("Undo")
            Button { session.redo() } label: { Image(systemName: "arrow.uturn.forward") }
                .disabled(!session.info.canRedo)
                .accessibilityLabel("Redo")

            PencilSettingsMenu()
            pageMenu
        }
        .font(.title3)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private var pageMenu: some View {
        Menu {
            if let page = currentPage {
                Section("Page \(shownPage + 1) template") {
                    ForEach(PageTemplate.allCases) { t in
                        Button {
                            session.setTemplate(t, page: page.id)
                        } label: {
                            Label(t.title, systemImage: page.template == t ? "checkmark" : t.symbol)
                        }
                    }
                }
            }
            Section {
                Button {
                    session.addPage(template: currentPage?.template ?? .lined)
                    scrollRequest = ScrollRequest(page: session.info.pages.count - 1)
                } label: {
                    Label("Add Page", systemImage: "plus.rectangle.portrait")
                }
                if let page = currentPage, pages.count > 1 {
                    Button(role: .destructive) {
                        session.deletePage(page.id)
                    } label: {
                        Label("Delete Page", systemImage: "trash")
                    }
                }
            }
        } label: {
            HStack(spacing: 4) {
                Image(systemName: "doc.on.doc")
                Text("\(min(shownPage + 1, max(pages.count, 1))) / \(pages.count)")
                    .font(.subheadline.monospacedDigit())
            }
            .fixedSize()
        }
    }
}

/// Tools, colors and sizes; used in the tool bar and as the floating palette.
struct ToolPalette: View {
    @ObservedObject var tools: ToolState
    /// Called after a choice (the floating palette closes).
    var onPick: () -> Void = {}

    var body: some View {
        HStack(spacing: 10) {
            toolButton(.pen, symbol: tools.penType.symbol, label: "Pen")
            toolButton(.pencil, symbol: "pencil", label: "Pencil")
            toolButton(.highlighter, symbol: "highlighter", label: "Highlighter")
            toolButton(.eraser, symbol: "eraser", label: "Eraser")
            toolButton(.lasso, symbol: "lasso", label: "Lasso")

            Divider().frame(height: 24)

            if tools.kind == .pen {
                Menu {
                    Picker("Pen type", selection: $tools.penType) {
                        ForEach(ToolState.penTypes) { Label($0.title, systemImage: $0.symbol).tag($0) }
                    }
                } label: {
                    Image(systemName: "chevron.down.circle")
                        .font(.body)
                }
                .accessibilityLabel("Pen type: \(tools.penType.title)")
            }

            if tools.kind == .eraser {
                Picker("Eraser mode", selection: $tools.eraserPartial) {
                    Text("Partial").tag(true)
                    Text("Stroke").tag(false)
                }
                .pickerStyle(.segmented)
                .frame(width: 150)
            } else {
                ForEach(Array(tools.colors.enumerated()), id: \.offset) { i, rgba in
                    Button {
                        tools.colorIndex = i
                        onPick()
                    } label: {
                        Circle()
                            .fill(Color(rgba: tools.kind == .highlighter ? (rgba | 0xFF) & 0xFFFFFFB0 : rgba))
                            .frame(width: 22, height: 22)
                            .overlay(Circle().stroke(Color.accentColor, lineWidth: tools.colorIndex == i ? 2.5 : 0).padding(-4))
                    }
                    .accessibilityLabel("Color \(i + 1)")
                }
            }
            ForEach(tools.kind == .lasso ? 0..<0 : 0..<3, id: \.self) { i in
                Button {
                    tools.widthIndex = i
                    onPick()
                } label: {
                    Circle()
                        .fill(Color.primary.opacity(0.8))
                        .frame(width: 5 + CGFloat(i) * 4, height: 5 + CGFloat(i) * 4)
                        .frame(width: 26, height: 26)
                        .background(RoundedRectangle(cornerRadius: 6).fill(tools.widthIndex == i ? Color.accentColor.opacity(0.2) : .clear))
                }
                .accessibilityLabel("Size \(i + 1)")
            }

        }
    }

    private func toolButton(_ kind: ToolKind, symbol: String, label: String) -> some View {
        Button {
            tools.select(kind)
            onPick()
        } label: {
            Image(systemName: symbol)
                .frame(width: 36, height: 32)
                .background(RoundedRectangle(cornerRadius: 8).fill(tools.kind == kind ? Color.accentColor.opacity(0.2) : .clear))
        }
        .accessibilityLabel(label)
    }

}

struct ScrollRequest: Equatable {
    var page: Int
    var token = UUID()
}

/// Hosts the UIKit/Metal canvas.
struct CanvasRepresentable: UIViewRepresentable {
    let session: NotebookSession
    let tools: ToolState
    let controller: CanvasController
    @Binding var shownPage: Int
    @Binding var scrollRequest: ScrollRequest?
    var onPencilGesture: (PencilGesture, CGPoint?) -> Bool
    var onFinishedErasing: () -> Void

    @MainActor final class Coordinator: NSObject, CanvasViewDelegate {
        var parent: CanvasRepresentable
        var lastScroll: ScrollRequest?
        var toolWatch: AnyCancellable?
        init(_ parent: CanvasRepresentable) { self.parent = parent }

        func canvasView(_ canvas: CanvasView, selectionFrameChanged frame: CGRect?) {
            if parent.controller.selectionFrame != frame { parent.controller.selectionFrame = frame }
        }

        func canvasView(_ canvas: CanvasView, offerPasteAt point: CGPoint?) {
            parent.controller.pasteOffer = point
        }

        func canvasView(_ canvas: CanvasView, didShowPage index: Int) {
            DispatchQueue.main.async { self.parent.shownPage = index }
        }

        func canvasView(_ canvas: CanvasView, didReceive gesture: PencilGesture, at location: CGPoint?) -> Bool {
            parent.onPencilGesture(gesture, location)
        }

        func canvasViewDidFinishErasing(_ canvas: CanvasView) {
            parent.onFinishedErasing()
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> CanvasView {
        let canvas = CanvasView(frame: .zero)
        canvas.delegate = context.coordinator
        let tools = self.tools
        canvas.currentTool = { tools.selection }
        canvas.attach(session)
        controller.canvas = canvas
        // Leaving the lasso drops the selection.
        context.coordinator.toolWatch = tools.$kind.sink { [weak canvas, weak controller] kind in
            if kind != .lasso {
                canvas?.clearSelection()
                controller?.pasteOffer = nil
            }
        }
        session.onExternalChange = { [weak canvas] in canvas?.documentChanged() }
        if UserDefaults.standard.bool(forKey: "selftest") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak canvas] in canvas?.drawSelfTest() }
        }
        return canvas
    }

    func updateUIView(_ canvas: CanvasView, context: Context) {
        context.coordinator.parent = self
        if let r = scrollRequest, r != context.coordinator.lastScroll {
            context.coordinator.lastScroll = r
            DispatchQueue.main.async { canvas.scrollToPage(r.page, animated: true) }
        }
    }
}

/// Bridge from SwiftUI to the canvas for selection commands.
@MainActor
final class CanvasController: ObservableObject {
    weak var canvas: CanvasView?
    /// Selection frame in canvas coordinates (nil: no selection or dragging).
    @Published var selectionFrame: CGRect?
    /// Where to offer Paste (canvas coordinates).
    @Published var pasteOffer: CGPoint?
}

/// Floating actions above a lasso selection, or a Paste button after a tap.
struct SelectionMenu: View {
    @ObservedObject var controller: CanvasController

    var body: some View {
        GeometryReader { geo in
            if let f = controller.selectionFrame {
                bar
                    .position(x: min(max(f.midX, 230), geo.size.width - 230),
                              y: f.minY > 90 ? f.minY - 60 : min(f.maxY + 40, geo.size.height - 30))
            } else if let p = controller.pasteOffer {
                Button {
                    controller.canvas?.paste(at: p)
                    controller.pasteOffer = nil
                } label: {
                    Label("Paste", systemImage: "doc.on.clipboard")
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                }
                .background(.regularMaterial, in: Capsule())
                .shadow(color: .black.opacity(0.2), radius: 6, y: 2)
                .position(x: p.x, y: max(p.y - 40, 24))
            }
        }
    }

    private var bar: some View {
        HStack(spacing: 16) {
            action("Cut", "scissors") { controller.canvas?.cutSelection() }
            action("Copy", "doc.on.doc") { controller.canvas?.copySelection() }
            action("Duplicate", "plus.square.on.square") { controller.canvas?.duplicateSelection() }
            action("Delete", "trash") { controller.canvas?.deleteSelection() }
            Divider().frame(height: 20)
            ForEach(ToolState.penColors, id: \.self) { rgba in
                Button {
                    controller.canvas?.recolorSelection(rgba)
                } label: {
                    Circle().fill(Color(rgba: rgba)).frame(width: 20, height: 20)
                }
                .accessibilityLabel("Recolor")
            }
        }
        .font(.body)
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: Capsule())
        .shadow(color: .black.opacity(0.2), radius: 8, y: 2)
        .fixedSize()
    }

    private func action(_ title: String, _ symbol: String, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { Image(systemName: symbol) }
            .accessibilityLabel(title)
    }
}
