import SwiftUI
import UIKit

/// An open notebook: tool bar and canvas.
struct NotebookView: View {
    @ObservedObject var session: NotebookSession
    var onClose: () -> Void

    @StateObject private var tools = ToolState()
    @State private var shownPage = 0
    @State private var scrollRequest: ScrollRequest?
    @State private var renaming = false
    @State private var newTitle = ""

    var body: some View {
        VStack(spacing: 0) {
            toolbar
            Divider()
            CanvasRepresentable(session: session, tools: tools, shownPage: $shownPage, scrollRequest: $scrollRequest)
                .ignoresSafeArea(edges: .bottom)
        }
        .background(Color(uiColor: .systemBackground))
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
    private var currentPage: PageInfo? { pages.indices.contains(shownPage) ? pages[shownPage] : pages.last }

    private var toolbar: some View {
        HStack(spacing: 14) {
            Button {
                onClose()
            } label: {
                Label("Notebooks", systemImage: "chevron.left")
                    .labelStyle(.titleAndIcon)
                    .fixedSize()
            }
            Button {
                newTitle = session.info.title
                renaming = true
            } label: {
                Text(session.info.title.isEmpty ? "Untitled" : session.info.title)
                    .font(.headline)
                    .lineLimit(1)
                    .foregroundStyle(.primary)
            }
            .frame(maxWidth: 220, alignment: .leading)

            Spacer(minLength: 8)

            toolButton(.pen, symbol: "pencil.tip", label: "Pen")
            toolButton(.highlighter, symbol: "highlighter", label: "Highlighter")
            toolButton(.eraser, symbol: "eraser", label: "Eraser")

            Divider().frame(height: 24)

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
                    } label: {
                        Circle()
                            .fill(Color(rgba: tools.kind == .highlighter ? (rgba | 0xFF) & 0xFFFFFFB0 : rgba))
                            .frame(width: 22, height: 22)
                            .overlay(Circle().stroke(Color.accentColor, lineWidth: tools.colorIndex == i ? 2.5 : 0).padding(-4))
                    }
                    .accessibilityLabel("Color \(i + 1)")
                }
            }
            ForEach(0..<3, id: \.self) { i in
                Button {
                    tools.widthIndex = i
                } label: {
                    Circle()
                        .fill(Color.primary.opacity(0.8))
                        .frame(width: 5 + CGFloat(i) * 4, height: 5 + CGFloat(i) * 4)
                        .frame(width: 26, height: 26)
                        .background(RoundedRectangle(cornerRadius: 6).fill(tools.widthIndex == i ? Color.accentColor.opacity(0.2) : .clear))
                }
                .accessibilityLabel("Size \(i + 1)")
            }

            Spacer(minLength: 8)

            Button { session.undo() } label: { Image(systemName: "arrow.uturn.backward") }
                .disabled(!session.info.canUndo)
                .accessibilityLabel("Undo")
            Button { session.redo() } label: { Image(systemName: "arrow.uturn.forward") }
                .disabled(!session.info.canRedo)
                .accessibilityLabel("Redo")

            pageMenu
        }
        .font(.title3)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .background(.bar)
    }

    private func toolButton(_ kind: ToolKind, symbol: String, label: String) -> some View {
        Button {
            tools.select(kind)
        } label: {
            Image(systemName: symbol)
                .frame(width: 36, height: 32)
                .background(RoundedRectangle(cornerRadius: 8).fill(tools.kind == kind ? Color.accentColor.opacity(0.2) : .clear))
        }
        .accessibilityLabel(label)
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
        }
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
    @Binding var shownPage: Int
    @Binding var scrollRequest: ScrollRequest?

    @MainActor final class Coordinator: NSObject, CanvasViewDelegate {
        var parent: CanvasRepresentable
        var lastScroll: ScrollRequest?
        init(_ parent: CanvasRepresentable) { self.parent = parent }

        func canvasView(_ canvas: CanvasView, didShowPage index: Int) {
            DispatchQueue.main.async { self.parent.shownPage = index }
        }

        func canvasViewPencilDoubleTapped(_ canvas: CanvasView) {
            parent.tools.toggleEraser()
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> CanvasView {
        let canvas = CanvasView(frame: .zero)
        canvas.delegate = context.coordinator
        let tools = self.tools
        canvas.currentTool = { tools.selection }
        canvas.attach(session)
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
