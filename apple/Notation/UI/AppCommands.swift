import Combine
import SwiftUI

/// Carries what is chosen in the menu bar, or with the keys, to the screen shown.
@MainActor
final class AppActions: ObservableObject {
    enum Library { case newNotebook, importPDF, newFolder, find, settings, updates, closeSheets }
    enum Notebook: Equatable {
        case undo, redo, close, find, addPage, allPages, pagesRail, cover, importPDF, exportPDF, zoomIn, zoomOut, fitWidth, ruler, dock(DockEdge)
    }

    static let shared = AppActions()

    let library = PassthroughSubject<Library, Never>()
    let notebook = PassthroughSubject<Notebook, Never>()

    /// Tools of the open notebook, if one is.
    @Published fileprivate(set) var tools: ToolState?
    /// Its title, for the title bar of the Mac.
    @Published var notebookTitle: String?
    /// The list shown takes new notebooks.
    @Published var canAdd = true
    /// On the Mac the app stays when its window is closed (`MacWindow`).
    @Published var hasWindow = true

    func windowClosed() { (hasWindow, tools, notebookTitle) = (false, nil, nil) }

    func opened(_ tools: ToolState) { self.tools = tools }
    func closed(_ tools: ToolState) { if self.tools === tools { (self.tools, notebookTitle) = (nil, nil) } }

    /// In a text field being edited, else in the notebook, which also has what is typed in a cell.
    func undo() {
        if let field = UIResponder.edited, !(field is CellField) { field.undoManager?.undo() } else { notebook.send(.undo) }
    }

    func redo() {
        if let field = UIResponder.edited, !(field is CellField) { field.undoManager?.redo() } else { notebook.send(.redo) }
    }
}

extension UIResponder {
    private static weak var found: UIResponder?

    /// The text field with the cursor, if there is one.
    static var edited: UIResponder? {
        found = nil
        UIApplication.shared.sendAction(#selector(noteFirstResponder), to: nil, from: nil, for: nil)
        return found is UITextInput ? found : nil
    }

    @objc func noteFirstResponder() { UIResponder.found = self }
}

/// The menu bar of the Mac; on the iPad, the shortcuts of a keyboard.
struct AppCommands: Commands {
    @ObservedObject var actions: AppActions
    @AppStorage("notation.sidebar") private var showsSidebar = true

    private var inNotebook: Bool { actions.tools != nil }

    var body: some Commands {
        CommandGroup(replacing: .appSettings) {
            Button("Settings…") { actions.library.send(.settings) }
                .keyboardShortcut(",")
                .disabled(inNotebook || !actions.hasWindow)
            Button("Check for Updates…") { actions.library.send(.updates) }
                .disabled(inNotebook || !actions.hasWindow)
        }
        CommandGroup(replacing: .newItem) {
            Button("New Notebook") { actions.library.send(.newNotebook) }
                .keyboardShortcut("n")
                .disabled(inNotebook || !actions.canAdd || !actions.hasWindow)
            Button("New Folder") { actions.library.send(.newFolder) }
                .keyboardShortcut("n", modifiers: [.command, .shift])
                .disabled(inNotebook || !actions.canAdd || !actions.hasWindow)
            Divider()
            Button(inNotebook ? "Insert PDF…" : "Import PDF…") {
                if inNotebook { actions.notebook.send(.importPDF) } else { actions.library.send(.importPDF) }
            }
            .keyboardShortcut("o")
            .disabled(!inNotebook && !(actions.canAdd && actions.hasWindow))
            Button("Export as PDF…") { actions.notebook.send(.exportPDF) }
                .keyboardShortcut("e")
                .disabled(!inNotebook)
            Divider()
            Button("Back to Library") { actions.notebook.send(.close) }
                .keyboardShortcut("[")
                .disabled(!inNotebook)
        }
        CommandGroup(replacing: .undoRedo) {
            Button("Undo") { actions.undo() }.keyboardShortcut("z")
            Button("Redo") { actions.redo() }.keyboardShortcut("z", modifiers: [.command, .shift])
        }
        CommandGroup(after: .pasteboard) {
            Divider()
            Button("Find…") {
                if inNotebook { actions.notebook.send(.find) } else { actions.library.send(.find) }
            }
            .keyboardShortcut("f")
            .disabled(!actions.hasWindow)
        }
        CommandGroup(replacing: .sidebar) {
            Button(showsSidebar ? "Hide Sidebar" : "Show Sidebar") { showsSidebar.toggle() }
                .keyboardShortcut("s", modifiers: [.command, .control])
                .disabled(inNotebook || !actions.hasWindow)
            Divider()
            Button("Zoom In") { actions.notebook.send(.zoomIn) }.keyboardShortcut("+").disabled(!inNotebook)
            Button("Zoom Out") { actions.notebook.send(.zoomOut) }.keyboardShortcut("-").disabled(!inNotebook)
            Button("Fit Width") { actions.notebook.send(.fitWidth) }.keyboardShortcut("0").disabled(!inNotebook)
            Divider()
            Button("All Pages") { actions.notebook.send(.allPages) }
                .keyboardShortcut("p", modifiers: [.command, .shift])
                .disabled(!inNotebook)
            Button("Show or Hide Pages") { actions.notebook.send(.pagesRail) }
                .keyboardShortcut("s", modifiers: [.command, .option])
                .disabled(!inNotebook)
            Button("Cover…") { actions.notebook.send(.cover) }.disabled(!inNotebook)
            Menu("Move Tools") {
                ForEach(DockEdge.allCases) { edge in Button(edge.name) { actions.notebook.send(.dock(edge)) } }
            }
            .disabled(!inNotebook)
        }
        CommandMenu("Format") { TextCommands(tools: actions.tools) }
        CommandMenu("Tools") {
            if let tools = actions.tools {
                ToolCommands(tools: tools)
                Divider()
            }
            Button("Ruler") { actions.notebook.send(.ruler) }.keyboardShortcut("r").disabled(!inNotebook)
            Button("Add Page After") { actions.notebook.send(.addPage) }.keyboardShortcut(.return).disabled(!inNotebook)
        }
    }
}

/// Format, for the text being written or selected, or for the text tool.
private struct TextCommands: View {
    var tools: ToolState?

    var body: some View {
        if let tools { Items(tools: tools) } else { TextFormatItems(items: TextFormatMenu.items(TextLook(style: TextStyle())), run: { _ in }).disabled(true) }
    }

    private struct Items: View {
        @ObservedObject var tools: ToolState
        var body: some View {
            TextFormatItems(items: TextFormatMenu.items(tools.shownLook), hasKeys: true, run: tools.format)
                .disabled(tools.textLook == nil && tools.kind != .text)
        }
    }
}

/// The toolbox, in its order.
private struct ToolCommands: View {
    @ObservedObject var tools: ToolState

    @ObservedObject private var pointer = PointerDevice.shared

    var body: some View {
        if pointer.isConnected {
            Toggle("Select", isOn: Binding(get: { tools.kind == .select }, set: { _ in tools.select(.select) }))
                .keyboardShortcut("s", modifiers: [.command, .shift])
        }
        ForEach(Array(tools.slots.prefix(9).enumerated()), id: \.element.id) { i, slot in
            Toggle(slot.title, isOn: Binding(get: { tools.selectedID == slot.id }, set: { _ in tools.select(id: slot.id) }))
                .keyboardShortcut(KeyEquivalent(Character("\(i + 1)")))
        }
    }
}
