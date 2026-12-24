import Combine
import SwiftUI
import UIKit

/// An open notebook: the canvas, with the bars floating over it.
struct NotebookView: View {
    @ObservedObject var session: NotebookSession
    var onClose: () -> Void

    @Environment(\.appFonts) private var fonts
    @StateObject private var tools = ToolState()
    @StateObject private var canvas = CanvasController()
    @StateObject private var search: PageSearch
    @State private var searching = false
    @State private var shownPage = 0
    @State private var scrollRequest: ScrollRequest?
    @State private var renaming = false
    @State private var newTitle = ""
    /// Where the floating tool palette is shown (canvas coordinates), if it is.
    @State private var paletteAt: CGPoint?
    @State private var squeezeStart: Date?
    @State private var showingPages = false
    @State private var importingPDF = false
    @State private var insertingPDF = false
    @State private var scanning = false
    /// Page after which PDFs being dragged would go.
    @State private var dropPage: Int?
    @State private var showingPaper = false
    @State private var exporting = false
    @State private var shareItem: ShareItem?
    /// The side where the system has its bars, on an iPhone Duo.
    @State private var barEdge: HorizontalEdge?
    @Environment(\.horizontalSizeClass) private var widthClass
    @Environment(\.verticalSizeClass) private var heightClass

    /// On an iPhone Duo what is not a tool goes in the bar of the system: at the side of the
    /// display, or beside the time, where there is room that the page can not have.
    private var usesSystemBar: Bool {
        guard isPhone, #available(iOS 27.1, *) else { return false }
        return barEdge != nil || (widthClass == .regular && heightClass == .regular)
    }

    /// Closed and upright, there is room for the tools too in the bar at the side: the page
    /// has all of the height.
    private var hasToolsAtSide: Bool { usesSystemBar && barEdge != nil && widthClass == .compact && heightClass == .regular }
    @State private var customizing = false

    init(session: NotebookSession, onClose: @escaping () -> Void) {
        self.session = session
        self.onClose = onClose
        _search = StateObject(wrappedValue: PageSearch(session: session))
    }

    private func beginSearch() {
        search.open(at: shownPage)
        searching = true
    }

    private func endSearch() {
        search.close()
        searching = false
    }

    var body: some View {
        if isPhone {
            // Always there, so that opening an iPhone Duo leaves the canvas as it is.
            NavigationStack {
                screen
                    .toolbar { if usesSystemBar { systemBar } }
                    .toolbar(usesSystemBar ? .visible : .hidden, for: .navigationBar)
                    .toolbarBackground(.hidden, for: .navigationBar)
                    .navigationBarTitleDisplayMode(.inline)
                    .verticalBarEdge($barEdge)
            }
        } else {
            screen
        }
    }

    @ToolbarContentBuilder
    private var systemBar: some ToolbarContent {
        ToolbarItem(placement: .cancellationAction) {
            Button(action: onClose) { Label("Notebooks", systemImage: "arrow.left") }
        }
        if hasToolsAtSide { sideTools } else { sideActions }
    }

    /// The tools, one under the other; what is used less is in the menu.
    @ToolbarContentBuilder
    private var sideTools: some ToolbarContent {
        ToolbarItemGroup(placement: .primaryAction) {
            ForEach(tools.slots) { slot in
                // Tapped again, it opens or closes the options, over the page.
                Toggle(isOn: Binding(get: { slot.id == tools.selectedID }, set: { _ in
                    if slot.id == tools.selectedID { tools.showsOptions.toggle() } else { tools.select(id: slot.id) }
                })) {
                    Label(slot.title, systemImage: slot.symbol)
                }
            }
        }
        ToolbarItemGroup(placement: .primaryAction) {
            Button { session.undo() } label: { Label("Undo", systemImage: "arrow.uturn.backward") }
                .disabled(!session.info.canUndo)
            Menu {
                Section {
                    Button { session.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward") }
                        .disabled(!session.info.canRedo)
                    if pages.contains(where: \.hasSearchableText) {
                        Button { searching ? endSearch() : beginSearch() } label: { Label("Search", systemImage: "magnifyingglass") }
                    }
                    Button { showingPages = true } label: { Label("All Pages", systemImage: "square.on.square") }
                    Menu { insertItems } label: { Label("Insert", systemImage: "plus.circle") }
                }
                Section {
                    Toggle(isOn: $tools.showsRuler) { Label("Ruler", systemImage: "ruler") }
                    Menu { SlotStyleItems(tools: tools, slot: tools.current) } label: { Label(tools.current.title, systemImage: tools.current.symbol) }
                    Button { customizing = true } label: { Label("Customize Toolbox", systemImage: "slider.horizontal.3") }
                }
                moreItems(withPages: false)
            } label: {
                Label("More", systemImage: "ellipsis")
            }
        }
    }

    @ToolbarContentBuilder
    private var sideActions: some ToolbarContent {
        ToolbarItemGroup(placement: .primaryAction) {
            Button { session.undo() } label: { Label("Undo", systemImage: "arrow.uturn.backward") }
                .disabled(!session.info.canUndo)
            Button { session.redo() } label: { Label("Redo", systemImage: "arrow.uturn.forward") }
                .disabled(!session.info.canRedo)
            if pages.contains(where: \.hasSearchableText) {
                Button { searching ? endSearch() : beginSearch() } label: { Label("Search", systemImage: "magnifyingglass") }
            }
            Button { showingPages = true } label: { Label("All Pages", systemImage: "square.on.square") }
            Menu { moreItems(withPages: false) } label: { Label("More", systemImage: "ellipsis") }
        }
    }

    private var screen: some View {
        GeometryReader { geo in
            // Half open like a laptop: the page above, the canvas to write on below; when a text is
            // written the keyboard goes there, and the canvas above.
            let fold = geo.laptopFold, isDesk = fold != nil && !canvas.isWriting
            let inset = (isDesk ? 0 : geo.safeAreaInsets.top) + BarMetrics.height(geo.size, searching: searching, isToolsOnly: usesSystemBar, isToolless: hasToolsAtSide)
            ZStack(alignment: .top) {
                if let fold {
                    Color(uiColor: CanvasView.deskColor).ignoresSafeArea()
                    if isDesk {
                        Overview(controller: canvas)
                            .frame(height: max(1, fold.minY))
                            .frame(maxHeight: .infinity, alignment: .top)
                    }
                }
                CanvasRepresentable(session: session, tools: tools, controller: canvas, topInset: inset, title: title,
                                    titleFont: fonts.interface.font(size: 24, weight: .heavy), showsRuler: tools.showsRuler,
                                    shownPage: $shownPage, scrollRequest: $scrollRequest,
                                    onPencilGesture: handlePencil, onFinishedErasing: finishedErasing, onTitle: rename)
                    .onDrop(of: FileDrop.pages, delegate: PageDrop(page: { canvas.canvas?.page(near: $0) }, target: $dropPage, insert: insertDropped))
                    .overlay { SelectionMenu(controller: canvas, tools: tools, top: inset) }
                    .overlay { floatingPalette }
                    .padding(.top, isDesk ? geo.safeAreaInsets.top + (fold?.maxY ?? 0) : 0)
                    .frame(maxHeight: isDesk ? nil : fold.map { geo.safeAreaInsets.top + $0.minY }, alignment: .top)
                    .frame(maxHeight: .infinity, alignment: .top)
                    .ignoresSafeArea()
                    .onChange(of: isDesk, initial: true) {
                        // After the canvas has its new size.
                        DispatchQueue.main.async { canvas.canvas?.setDesk(isDesk) }
                    }
                VStack(spacing: BarMetrics.spacing) {
                    if hasToolsAtSide {
                        if tools.hasOptions { toolsOnly(geo, isDesk: false) }
                    } else if usesSystemBar { toolsOnly(geo, isDesk: isDesk) } else { bars(geo.size) }
                    if searching {
                        SearchBar(search: search, pageNumber: { id in pages.firstIndex { $0.id == id }.map { $0 + 1 } },
                                  startsTyping: search.query.isEmpty, onClose: endSearch)
                    }
                }
                .padding(.horizontal, 12)
                .padding(.top, BarMetrics.top + (isDesk ? fold?.maxY ?? 0 : 0))
            }
            .overlay(alignment: .bottom) {
                PageIndicator(page: shownPage, count: pages.count) { showingPages = true }
                    .padding(.bottom, 8)
            }
            .overlay(alignment: .bottom) { if isPhone { FingerHint().padding(.bottom, 56) } }
        }
        // Cleared: the next search starts from the page now in view.
        .onChange(of: search.query) { if search.query.isEmpty { search.startPage = shownPage } }
        .onChange(of: pages.map(\.background)) { search.pagesChanged() }
        .onChange(of: pages.map(\.texts)) { search.pagesChanged() }
        .onChange(of: search.hits) { canvas.canvas?.showSearch(search.hits, current: search.current) }
        .onChange(of: search.current) {
            canvas.canvas?.showSearch(search.hits, current: search.current)
            if let i = search.currentIndex { canvas.canvas?.reveal(search.hits[i]) }
        }
        // Size preview next to the slider, on the side the writing hand leaves free.
        .overlayPreferenceValue(SizeSliderAnchor.self) { anchor in
            GeometryReader { geo in
                if tools.adjustingSize, let anchor {
                    let slider = geo[anchor]
                    SizePreview(tools: tools, scale: canvas.canvas?.fitScale ?? 1.3)
                        .fixedSize()
                        .alignmentGuide(.leading) { d in
                            let x = WritingHand.current == .right ? slider.minX - d.width - 8 : slider.maxX + 8
                            return -min(max(x, 8), geo.size.width - d.width - 8)
                        }
                        .alignmentGuide(.top) { _ in -(slider.maxY + 26) }
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                        .allowsHitTesting(false)
                        .transition(.opacity)
                }
            }
        }
        .animation(.easeOut(duration: 0.15), value: tools.adjustingSize)
        .background(Color(uiColor: .systemBackground))
        .onReceive(AppActions.shared.notebook, perform: run)
        // The mouse is gone, and its tool with it.
        .onReceive(PointerDevice.shared.$isConnected) { if !$0, tools.kind == .select { tools.returnToInk() } }
        .onChange(of: title, initial: true) { AppActions.shared.notebookTitle = title }
        .onDisappear { AppActions.shared.closed(tools) }
        .onAppear {
            AppActions.shared.opened(tools)
            if let found = session.found, let page = pages.firstIndex(where: { $0.id == found.pageID }) {
                session.found = nil
                scrollRequest = ScrollRequest(page: page)
                search.open(at: page, query: found.query, showing: found.hit)
                searching = true
            }
            // Debug: `-showPalette YES` opens the floating palette (the simulator cannot squeeze).
            if UserDefaults.standard.bool(forKey: "showPalette") { paletteAt = CGPoint(x: 420, y: 560) }
            // Debug: `-testTool <kind>` selects a tool, e.g. eraser.
            if let name = UserDefaults.standard.string(forKey: "testTool"), let kind = ToolKind(rawValue: name) {
                tools.select(kind)
            }
            // Debug: `-showOptions YES` opens the options of the tool.
            if UserDefaults.standard.bool(forKey: "showOptions") { tools.showsOptions = true }
            // Debug: `-showRuler <degrees>` lays the ruler on the page at that angle.
            if UserDefaults.standard.object(forKey: "showRuler") != nil { tools.showsRuler = true }
            // Debug: `-toolboxDemo YES` adds a blue copy of the pen.
            if UserDefaults.standard.bool(forKey: "toolboxDemo"), tools.slots.filter({ $0.kind == .pen }).count == 1,
               let pen = tools.slots.first(where: { $0.kind == .pen }) {
                tools.duplicate(pen.id)
                tools.colorIndex = 1
            }
            // Debug: `-selftestPages YES` adds an A5 landscape cream grid copy of page 1;
            // `-showPages YES` opens the page manager; `-exportTest YES` writes a PDF to Documents.
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.2))
                let d = UserDefaults.standard
                if d.bool(forKey: "selftestPages"), session.info.pages.count == 1, let first = session.info.pages.first {
                    session.duplicatePage(first.id)
                    if let copy = session.info.pages.last {
                        session.setPaper(PaperInfo(width: 595, height: 420, color: 0xFBF6E9FF, spacing: 0), page: copy.id)
                        session.setTemplate(.grid, page: copy.id)
                    }
                }
                // `-importTestPDF <path>`: insert that PDF after the first page (once).
                if let path = d.string(forKey: "importTestPDF"), !session.info.pages.contains(where: { $0.background != nil }) {
                    if let i = await session.insertPDF(from: URL(fileURLWithPath: path), after: session.info.pages.first?.id) {
                        // Highlight the title and underline it with the pen.
                        let id = session.info.pages[i].id
                        for (style, y) in [(InkStyle(tool: .highlighter, color: 0xFFD60A66, width: 22), 74.0),
                                           (InkStyle(tool: .pen, color: 0xD2281EFF, width: 2.5), 92.0)] {
                            _ = session.core.beginStroke(page: id, style: style)
                            session.core.addSamples((0...60).map { k in
                                InkSample(x: Float(55 + Double(k) * 4.5), y: Float(y + 2 * sin(Double(k) / 6)), pressure: 0.15,
                                          altitude: 1.1, azimuth: 0, timestamp: Double(k) / 240)
                            })
                            session.core.endStroke()
                        }
                        session.didEdit()
                        session.onExternalChange?()
                        scrollRequest = ScrollRequest(page: i)
                    }
                }
                // `-testPage <n>` goes to a page (from 1), `-testZoom <x>` zooms relative to fit-to-width.
                if d.integer(forKey: "testPage") > 0 { scrollRequest = ScrollRequest(page: d.integer(forKey: "testPage") - 1) }
                if d.double(forKey: "testZoom") > 0 {
                    try? await Task.sleep(for: .seconds(1))
                    canvas.canvas?.setZoom(relative: d.double(forKey: "testZoom"))
                }
                if d.object(forKey: "showRuler") != nil { canvas.canvas?.turnRuler(toDegrees: d.double(forKey: "showRuler")) }
                // `-testRulerInk YES` draws along the ruler.
                if d.bool(forKey: "testRulerInk") {
                    try? await Task.sleep(for: .seconds(1))
                    canvas.canvas?.simulateRulerStrokes()
                }
                // `-testTurn <n>` turns the page in view by n quarter turns.
                if d.integer(forKey: "testTurn") != 0 {
                    try? await Task.sleep(for: .seconds(1))
                    if let page = currentPage { session.rotatePage(page.id, by: d.integer(forKey: "testTurn")) }
                }
                // `-testTwist <degrees>` turns it as two fingers would, held for `-testHold <s>`;
                // `-testClick YES` opens the right click menu.
                if d.double(forKey: "testTwist") != 0 {
                    try? await Task.sleep(for: .seconds(1))
                    await canvas.canvas?.simulateTurn(degrees: d.double(forKey: "testTwist"), hold: d.double(forKey: "testHold"))
                }
                if d.bool(forKey: "testClick") { canvas.canvas?.simulateSecondaryClick() }
                // `-testText YES` adds text boxes in several styles (once); `-testWrite <n>`
                // opens the editor on the n-th of the page (0: a new one).
                if d.bool(forKey: "testText") { canvas.canvas?.addSampleTexts() }
                // `-testSpeed YES` writes how long the canvas takes to follow the mouse in
                // speed.txt, in the caches folder.
                if d.bool(forKey: "testSpeed") {
                    try? await Task.sleep(for: .seconds(1))
                    let file = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("speed.txt")
                    try? canvas.canvas?.measureInput().write(to: file, atomically: true, encoding: .utf8)
                }
                // `-testSmooth YES` scrolls, zooms and writes, and says in smooth.txt how smoothly.
                if d.bool(forKey: "testSmooth"), let canvas = canvas.canvas {
                    try? await Task.sleep(for: .seconds(2))
                    await SmoothTest().canvas(canvas)
                }
                // `-testClicks YES` clicks with the arrow on the first two text boxes, with
                // Shift on the second, then starts an area.
                if d.bool(forKey: "testClicks") {
                    tools.select(.select)
                    canvas.canvas?.simulateClicks()
                }
                // `-testLasso drag|done` takes all of the page with the lasso and turns it,
                // the last touch still down or lifted.
                if let how = d.string(forKey: "testLasso") {
                    if tools.kind != .select { tools.select(.lasso) }
                    canvas.canvas?.simulateLasso(lifts: how == "done")
                }
                if d.object(forKey: "testWrite") != nil {
                    tools.select(.text)
                    try? await Task.sleep(for: .seconds(1))
                    canvas.canvas?.simulateWriting(d.integer(forKey: "testWrite"))
                }
                // `-testFormat YES` writes and formats a text box, `selected` also as a whole; what went wrong is in
                // format.txt, in the caches folder. `-testTextMenu <n>` opens the right click
                // menu of the n-th text box.
                if let how = d.string(forKey: "testFormat") {
                    tools.select(.text)
                    try? await Task.sleep(for: .seconds(1))
                    let file = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("format.txt")
                    try? await canvas.canvas?.simulateFormatting(selects: how == "selected").write(to: file, atomically: true, encoding: .utf8)
                }
                if d.integer(forKey: "testTextMenu") > 0 { canvas.canvas?.simulateTextMenu(d.integer(forKey: "testTextMenu")) }
                // `-testSearch <text>` searches the documents and the text boxes.
                if let q = d.string(forKey: "testSearch") {
                    try? await Task.sleep(for: .seconds(1))
                    beginSearch()
                    search.query = q
                }
                if d.bool(forKey: "showPages") { showingPages = true }
                // `-testInsert <paths>` adds PDFs as if dropped on the first page, separated by commas.
                if let paths = d.string(forKey: "testInsert") {
                    insertDropped(paths.split(separator: ",").compactMap { NSItemProvider(contentsOf: URL(fileURLWithPath: String($0))) }, after: 0)
                }
                if d.bool(forKey: "exportTest"), let url = Exporter.export(session: session, kind: .pdf, page: 0) {
                    let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
                    let dest = docs.appendingPathComponent("export-test.pdf")
                    try? FileManager.default.removeItem(at: dest)
                    try? FileManager.default.copyItem(at: url, to: dest)
                }
            }
            // Debug: `-sizePreview YES` shows the size preview.
            if UserDefaults.standard.bool(forKey: "sizePreview") { tools.adjustingSize = true }
        }
        .fileImporter(isPresented: $importingPDF, allowedContentTypes: [.pdf]) { result in
            switch result {
            case .success(let url):
                let after = currentPage?.id
                insertingPDF = true
                Task {
                    let i = await session.insertPDF(from: url, after: after)
                    insertingPDF = false
                    if let i { scrollRequest = ScrollRequest(page: i) }
                }
            case .failure(let error):
                session.lastError = error.localizedDescription
            }
        }
        .documentCamera(isPresented: $scanning, busy: $insertingPDF, onError: { session.lastError = $0 }) { pdf in
            if let i = await session.insertPDF(from: pdf, after: currentPage?.id) { scrollRequest = ScrollRequest(page: i) }
        }
        .sheet(isPresented: $showingPages) {
            PageManagerView(session: session, current: shownPage) { index in
                showingPages = false
                scrollRequest = ScrollRequest(page: index)
            }
        }
        .sheet(isPresented: $showingPaper) {
            if let page = currentPage {
                PaperSettingsView(session: session, pageID: page.id)
            }
        }
        .sheet(isPresented: $customizing) { ToolboxEditor(tools: tools) }
        .sheet(item: $shareItem) { item in
            ShareSheet(items: [item.url])
        }
        .overlay {
            if let dropPage {
                Label("Insert after Page \(dropPage + 1)", systemImage: "doc.badge.plus")
                    .appFont(.headline)
                    .padding(.horizontal, 20)
                    .padding(.vertical, 12)
                    .background(.regularMaterial, in: Capsule())
                    .allowsHitTesting(false)
            }
            if exporting || insertingPDF {
                ProgressView(exporting ? "Exporting…" : "Importing…")
                    .padding(24)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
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

    /// PDFs dropped on the canvas, one after the other.
    private func insertDropped(_ providers: [NSItemProvider], after index: Int?) {
        guard !insertingPDF else { return }
        insertingPDF = true
        var after = index.flatMap { pages.indices.contains($0) ? pages[$0].id : nil } ?? currentPage?.id
        FileDrop.load(providers) { loaded in
            Task {
                var first: Int?
                session.lastError = loaded.error
                for file in loaded.files {
                    guard file.pathExtension.lowercased() == "pdf" else {
                        session.lastError = loc("Only PDFs can be added to a notebook.")
                        continue
                    }
                    let count = pages.count
                    guard let i = await session.insertPDF(from: file, after: after) else { continue }
                    first = first ?? i
                    after = pages[min(i + pages.count - count, pages.count) - 1].id
                }
                loaded.discard()
                insertingPDF = false
                if let first { scrollRequest = ScrollRequest(page: first) }
            }
        }
    }

    /// Something chosen in the menu bar or with the keys.
    private func run(_ action: AppActions.Notebook) {
        switch action {
        case .undo: session.undo()
        case .redo: session.redo()
        case .close: onClose()
        case .find: if !searching, pages.contains(where: \.hasSearchableText) { beginSearch() }
        case .addPage: addPage()
        case .allPages: showingPages = true
        case .importPDF: importingPDF = true
        case .exportPDF: export(.pdf)
        case .zoomIn: canvas.canvas?.zoom(by: 1.25)
        case .zoomOut: canvas.canvas?.zoom(by: 0.8)
        case .fitWidth: canvas.canvas?.setZoom(relative: 1)
        case .ruler: tools.showsRuler.toggle()
        }
    }

    private var title: String { session.info.title.isEmpty ? loc("Untitled") : session.info.title }

    private func rename() {
        newTitle = session.info.title
        renaming = true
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
                let y = p.y < 0 ? size.height / 2 : min(max(p.y - 70, 60), size.height - 40)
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

    /// The tools alone, when the rest is in the bar of the system. Half open, they stay on one
    /// side of the fold.
    private func toolsOnly(_ geo: GeometryProxy, isDesk: Bool) -> some View {
        let room = geo.size.width - 24, half = geo.foldX.map { $0 - 12 }
        let width = half ?? room
        return HStack(alignment: .top, spacing: BarMetrics.spacing) {
            ToolPanel(tools: tools, scale: { canvas.canvas?.fitScale ?? 1.3 }, resumeTyping: { canvas.canvas?.resumeTyping() },
                      narrow: width < BarMetrics.narrowTools ? width : nil, showsTools: !hasToolsAtSide) { insertMenu }
            // Near the hand: the bar of the system is on the other half.
            if isDesk { undoButtons.padding(.horizontal, 6).barSurface(Capsule()) }
        }
            .buttonStyle(.plain)
            .foregroundStyle(.primary)
            .tint(.primary)
            .frame(maxWidth: .infinity, alignment: half == nil ? .center : .leading)
    }

    private func bars(_ size: CGSize) -> some View {
        let canSearch = pages.contains(where: \.hasSearchableText), isShort = BarMetrics.isShort(size)
        let narrow = BarMetrics.narrowTools(size, buttons: isShort ? 3 : canSearch ? 6 : 5)
        // Beside the tools when they have no line of their own.
        let searchesInTools = canSearch && (narrow == nil || isShort)
        return BarLayout(compact: BarMetrics.isCompact(size)) {
            Button(action: onClose) {
                BarIcon(symbol: "arrow.left").frame(width: BarMetrics.row)
            }
            .accessibilityLabel("Notebooks")
            .barSurface(Circle())

            ToolPanel(tools: tools, scale: { canvas.canvas?.fitScale ?? 1.3 }, resumeTyping: { canvas.canvas?.resumeTyping() }, narrow: narrow, extraCount: searchesInTools ? 2 : 1) {
                insertMenu
                if searchesInTools { searchButton }
            }

            HStack(spacing: 0) {
                if canSearch, !searchesInTools { searchButton }
                undoButtons
                moreMenu(withPages: isShort)
                if !isShort {
                    Button(action: addPage) { BarIcon(symbol: "doc.badge.plus") }
                        .accessibilityLabel("Add Page After")
                    Button { showingPages = true } label: { BarIcon(symbol: "square.on.square") }
                        .accessibilityLabel("All Pages")
                }
            }
            .padding(.horizontal, 6)
            .barSurface(Capsule())
        }
        .buttonStyle(.plain)
        .foregroundStyle(.primary)
        .tint(.primary)
    }

    private var undoButtons: some View {
        HStack(spacing: 0) {
            Button { session.undo() } label: { BarIcon(symbol: "arrow.uturn.backward").opacity(session.info.canUndo ? 1 : 0.3) }
                .disabled(!session.info.canUndo)
                .accessibilityLabel("Undo")
            Button { session.redo() } label: { BarIcon(symbol: "arrow.uturn.forward").opacity(session.info.canRedo ? 1 : 0.3) }
                .disabled(!session.info.canRedo)
                .accessibilityLabel("Redo")
        }
    }

    private var searchButton: some View {
        Button { searching ? endSearch() : beginSearch() } label: { BarIcon(symbol: "magnifyingglass") }
            .accessibilityLabel("Search")
    }

    private func addPage() {
        if let i = session.insertPage(after: currentPage?.id) { scrollRequest = ScrollRequest(page: i) }
    }

    private var insertMenu: some View {
        Menu { insertItems } label: { BarIcon(symbol: "plus.circle") }
            .accessibilityLabel("Insert")
    }

    @ViewBuilder
    private var insertItems: some View {
        Button(action: addPage) {
            Label("Add Page After", systemImage: "doc.badge.plus")
        }
        Button {
            importingPDF = true
        } label: {
            Label("Insert PDF…", systemImage: "doc.richtext")
        }
        if DocumentCamera.isSupported {
            Button {
                scanning = true
            } label: {
                Label("Scan Pages…", systemImage: "doc.viewfinder")
            }
        }
    }

    @ViewBuilder
    private var exportItems: some View {
        Button {
            export(.pdf)
        } label: {
            Label("Export PDF (All Pages)", systemImage: "square.and.arrow.up")
        }
        Button {
            export(.png)
        } label: {
            Label("Export Page \(shownPage + 1) as Image", systemImage: "photo")
        }
    }

    private func export(_ kind: Exporter.Kind) {
        canvas.canvas?.finishText()
        exporting = true
        Task { @MainActor in
            await Task.yield()
            let url = Exporter.export(session: session, kind: kind, page: shownPage)
            exporting = false
            if let url { shareItem = ShareItem(url: url) } else { session.lastError = loc("Export failed") }
        }
    }

    /// `withPages`: also the pages, that have no button of their own.
    private func moreMenu(withPages: Bool) -> some View {
        Menu { moreItems(withPages: withPages) } label: { BarIcon(symbol: "ellipsis.circle") }
            .accessibilityLabel("More")
    }

    @ViewBuilder
    private func moreItems(withPages: Bool) -> some View {
        if withPages {
            Button { showingPages = true } label: { Label("All Pages", systemImage: "square.on.square") }
        }
        if let page = currentPage {
            Section("Page \(shownPage + 1) of \(pages.count)") {
                Picker(selection: Binding(get: { page.template }, set: { session.setTemplate($0, page: page.id) })) {
                    ForEach(PageTemplate.allCases) { Label($0.title, systemImage: $0.symbol).tag($0) }
                } label: {
                    Label("Template", systemImage: "squareshape.split.3x3")
                }
                .pickerStyle(.menu)
                Button {
                    showingPaper = true
                } label: {
                    Label("Paper…", systemImage: "doc.badge.gearshape")
                }
                if page.background != nil {
                    Menu {
                        RotateMenuItems(session: session, page: page)
                    } label: {
                        Label("Rotate", systemImage: "rotate.right")
                    }
                }
                Button {
                    if let i = session.duplicatePage(page.id) { scrollRequest = ScrollRequest(page: i) }
                } label: {
                    Label("Duplicate Page", systemImage: "plus.square.on.square")
                }
                if pages.count > 1 {
                    Button(role: .destructive) {
                        session.deletePage(page.id)
                    } label: {
                        Label("Delete Page", systemImage: "trash")
                    }
                }
            }
        }
        Section("Notebook") {
            Button(action: rename) { Label("Rename…", systemImage: "character.cursor.ibeam") }
            exportItems
        }
        Section { PencilSettingsMenu() }
    }
}

/// Tools, colors and sizes on one line: the floating palette.
struct ToolPalette: View {
    @ObservedObject var tools: ToolState
    /// Called after a choice (the floating palette closes).
    var onPick: () -> Void = {}
    @State private var editingColor: SwatchEdit?

    @State private var customizing = false

    var body: some View {
        HStack(spacing: 8) {
            ForEach(tools.slots) { slot in
                slotButton(slot)
            }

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
                    // Long press: pick any color for this swatch.
                    Menu {
                        Button {
                            editingColor = SwatchEdit(index: i, rgba: rgba)
                        } label: {
                            Label("Edit Color", systemImage: "eyedropper")
                        }
                    } label: {
                        Circle()
                            .fill(Color(rgba: tools.kind == .highlighter ? (rgba | 0xFF) & 0xFFFFFFB0 : rgba))
                            .frame(width: 22, height: 22)
                            .overlay(Circle().stroke(Color.accentColor, lineWidth: tools.colorIndex == i ? 2.5 : 0).padding(-4))
                    }
                    primaryAction: {
                        tools.colorIndex = i
                        onPick()
                    }
                    .accessibilityLabel("Color \(i + 1)")
                }
            }
            if tools.kind != .lasso, tools.kind != .select {
                SizeSlider(tools: tools)
            }
        }
        .popover(item: $editingColor) { edit in
            SwatchColorPicker(initial: edit.rgba) { tools.setColor($0, at: edit.index) }
                .popoverSize(width: 340, height: 520)
        }
        .sheet(isPresented: $customizing) {
            ToolboxEditor(tools: tools)
        }
    }

    /// A tool of the toolbox: tap selects it; tapped again while selected, it
    /// opens its options (a small arrow shows the menu is there). A colored
    /// bar tells tools of the same kind apart.
    @ViewBuilder
    private func slotButton(_ slot: ToolSlot) -> some View {
        let selected = slot.id == tools.selectedID
        let icon = Image(systemName: slot.symbol)
            .frame(width: 36, height: 32)
            .background(RoundedRectangle(cornerRadius: 8).fill(selected ? Color.accentColor.opacity(0.2) : .clear))
            .overlay(alignment: .bottom) {
                if slot.hasColor {
                    Capsule().fill(Color(rgba: slot.color | 0xFF)).frame(width: 14, height: 3).offset(y: 2)
                }
            }
        if selected {
            Menu {
                SlotStyleItems(tools: tools, slot: slot)
                SlotActionItems(tools: tools, slot: slot) { customizing = true }
            } label: {
                icon.overlay(alignment: .bottomTrailing) {
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8, weight: .bold))
                        .offset(x: -1, y: -1)
                }
            }
            .accessibilityLabel("\(slot.title) options")
        } else {
            Button {
                tools.select(id: slot.id)
                onPick()
            } label: {
                icon
            }
            .accessibilityLabel(slot.title)
        }
    }
}

/// Menu items: type, line and pressure of a tool.
struct SlotStyleItems: View {
    @ObservedObject var tools: ToolState
    var slot: ToolSlot

    /// Of this tool, which may not be the selected one.
    private func value<T>(_ key: WritableKeyPath<ToolSlot, T>) -> Binding<T> {
        Binding(get: { (tools.slots.first { $0.id == slot.id } ?? slot)[keyPath: key] },
                set: { new in
                    guard var changed = tools.slots.first(where: { $0.id == slot.id }) else { return }
                    changed[keyPath: key] = new
                    tools.current = changed
                })
    }

    var body: some View {
        switch slot.kind {
        case .pen:
            Picker("Pen type", selection: value(\.penType)) {
                ForEach(ToolState.penTypes) { Label($0.title, systemImage: $0.symbol).tag($0) }
            }
            Picker("Line", selection: value(\.dash)) {
                ForEach(LineDash.allCases) { Label($0.title, systemImage: $0.symbol).tag($0) }
            }
            .pickerStyle(.menu)
        case .highlighter:
            Picker("Line", selection: value(\.dash)) {
                ForEach(LineDash.allCases) { Label($0.title, systemImage: $0.symbol).tag($0) }
            }
            Toggle(isOn: value(\.pressure)) {
                Label("Pressure Sensitive", systemImage: "hand.point.up.left")
            }
        case .eraser:
            Picker("Eraser", selection: value(\.eraserPartial)) {
                Text("Partial").tag(true)
                Text("Whole Strokes").tag(false)
            }
        case .text:
            // The tool in use: also the text being written.
            let look = slot.id == tools.selectedID ? tools.shownLook : TextLook(style: slot.textStyle)
            TextFormatItems(items: TextFormatMenu.items(look)) { format in
                if slot.id == tools.selectedID { tools.format(format) } else { tools.format(format, on: look.turnsOn(format), slot: slot) }
            }
        case .pencil, .lasso, .select:
            EmptyView()
        }
    }
}

/// Menu items: the tool in the toolbox.
struct SlotActionItems: View {
    @ObservedObject var tools: ToolState
    var slot: ToolSlot
    var customize: () -> Void

    var body: some View {
        Section {
            Button {
                tools.duplicate(slot.id)
            } label: {
                Label("Duplicate", systemImage: "plus.square.on.square")
            }
            Button {
                tools.move(slot.id, by: -1)
            } label: {
                Label("Move Left", systemImage: "arrow.left")
            }
            Button {
                tools.move(slot.id, by: 1)
            } label: {
                Label("Move Right", systemImage: "arrow.right")
            }
            if tools.slots.count > 1 {
                Button(role: .destructive) {
                    tools.remove(slot.id)
                } label: {
                    Label("Remove", systemImage: "minus.circle")
                }
            }
        }
        Button {
            customize()
        } label: {
            Label("Customize Toolbox…", systemImage: "slider.horizontal.3")
        }
    }
}

/// Reorder (drag), remove (swipe) and add tools.
struct ToolboxEditor: View {
    @ObservedObject var tools: ToolState
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(tools.slots) { slot in
                        HStack(spacing: 12) {
                            Image(systemName: slot.symbol)
                                .frame(width: 28)
                                .foregroundStyle(.tint)
                            Text(slot.title)
                            Spacer()
                            if slot.hasColor {
                                Circle().fill(Color(rgba: slot.color | 0xFF)).frame(width: 16, height: 16)
                            }
                            if slot.kind != .lasso {
                                Text(verbatim: "\(decimal(slot.width)) pt")
                                    .appFont(.caption1, digits: true)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                    .onMove { tools.move(fromOffsets: $0, toOffset: $1) }
                    .onDelete { tools.remove(atOffsets: $0) }
                } footer: {
                    Text("Drag to reorder, swipe to remove. Touch and hold a tool in the bar to duplicate it, and keep several pens or highlighters with different colors and sizes.")
                }
            }
            .environment(\.editMode, .constant(.active))
            .navigationTitle("Toolbox")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Menu {
                        Button("Pen") { tools.add(.pen) }
                        Button("Pencil") { tools.add(.pencil) }
                        Button("Highlighter") { tools.add(.highlighter) }
                        Button("Eraser") { tools.add(.eraser) }
                        Button("Lasso") { tools.add(.lasso) }
                        Button("Text") { tools.add(.text) }
                        Divider()
                        Button("Reset to Default", role: .destructive) { tools.resetToolbox() }
                    } label: {
                        Label("Add Tool", systemImage: "plus")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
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
    /// Height covered by the bars.
    var topInset: CGFloat
    var title: String
    var titleFont: UIFont
    var showsRuler: Bool
    @Binding var shownPage: Int
    @Binding var scrollRequest: ScrollRequest?
    var onPencilGesture: (PencilGesture, CGPoint?) -> Bool
    var onFinishedErasing: () -> Void
    var onTitle: () -> Void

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

        func canvasViewDidTapTitle(_ canvas: CanvasView) { parent.onTitle() }

        func canvasViewWasTouched(_ canvas: CanvasView) {
            if parent.tools.showsOptions, !canvas.isWritingText { parent.tools.showsOptions = false }
        }

        func canvasViewDidHideRuler(_ canvas: CanvasView) { parent.tools.showsRuler = false }

        /// The options are about that text.
        func canvasView(_ canvas: CanvasView, textLookChanged look: TextLook?) {
            if parent.tools.textLook != look { parent.tools.textLook = look }
        }

        func canvasViewDidBeginText(_ canvas: CanvasView) {
            if parent.tools.kind == .text { parent.tools.showsOptions = true }
            parent.controller.isWriting = true
        }

        func canvasViewWillSelectWithArrow(_ canvas: CanvasView) { parent.tools.select(.select) }

        func canvasViewDidEndText(_ canvas: CanvasView) {
            parent.controller.isWriting = false
            parent.tools.showsOptions = false
            guard selectsAfterText else { return }
            selectsAfterText = false
            // Unless it ended because another tool was chosen.
            DispatchQueue.main.async { [tools = parent.tools] in if tools.kind == .text { tools.select(.select) } }
        }

        /// A text box was opened with the arrow, which comes back afterwards.
        private var selectsAfterText = false

        func canvasViewWillWriteWithArrow(_ canvas: CanvasView) {
            parent.tools.select(.text)
            selectsAfterText = parent.tools.kind == .text
        }

        func canvasViewDidFinishErasing(_ canvas: CanvasView) {
            parent.onFinishedErasing()
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> CanvasView {
        let canvas = CanvasView(frame: .zero)
        canvas.delegate = context.coordinator
        canvas.topInset = topInset
        canvas.titleFont = titleFont
        canvas.title = title
        canvas.showsRuler = showsRuler
        let tools = self.tools
        canvas.currentTool = { tools.selection }
        canvas.attach(session)
        controller.canvas = canvas
        // Leaving the lasso drops the selection.
        context.coordinator.toolWatch = tools.$kind.sink { [weak canvas, weak controller] kind in
            if kind != .lasso, kind != .select {
                canvas?.clearSelection()
                controller?.pasteOffer = nil
            }
            if kind != .text { canvas?.finishText() }
            canvas?.setNeedsRender()
            // Published before it changes.
            DispatchQueue.main.async { canvas?.settingsChanged() }
        }
        tools.onFormat = { [weak canvas] in canvas?.format($0) ?? true }
        session.onExternalChange = { [weak canvas] in canvas?.documentChanged() }
        if UserDefaults.standard.bool(forKey: "selftest") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak canvas] in canvas?.drawSelfTest() }
        }
        return canvas
    }

    func updateUIView(_ canvas: CanvasView, context: Context) {
        context.coordinator.parent = self
        canvas.topInset = topInset
        canvas.titleFont = titleFont
        canvas.title = title
        canvas.showsRuler = showsRuler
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
    /// A text box is being written.
    @Published var isWriting = false
}

/// Floating actions above a lasso selection, or a Paste button after a tap.
struct SelectionMenu: View {
    @ObservedObject var controller: CanvasController
    @ObservedObject var tools: ToolState
    /// Height covered by the bars.
    var top: CGFloat
    /// Half of the bar, that stays inside the window.
    private var halfWidth: CGFloat { isPhone ? 190 : 230 }

    var body: some View {
        GeometryReader { geo in
            if let f = controller.selectionFrame {
                bar
                    .position(x: min(max(f.midX, halfWidth), max(halfWidth, geo.size.width - halfWidth)),
                              y: f.minY > top + 90 ? f.minY - 60 : min(max(f.maxY + 40, top + 30), geo.size.height - 30))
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
                .position(x: p.x, y: max(p.y - 40, top + 24))
            }
        }
        .buttonStyle(.borderless)
    }

    private var bar: some View {
        HStack(spacing: isPhone ? 13 : 16) {
            action(loc("Cut"), "scissors") { controller.canvas?.cutSelection() }
            action(loc("Copy"), "doc.on.doc") { controller.canvas?.copySelection() }
            action(loc("Duplicate"), "plus.square.on.square") { controller.canvas?.duplicateSelection() }
            action(loc("Delete"), "trash") { controller.canvas?.deleteSelection() }
            Divider().frame(height: 20)
            ForEach(ToolState.defaultPenColors, id: \.self) { rgba in
                Button {
                    controller.canvas?.recolorSelection(rgba)
                } label: {
                    Circle().fill(Color(rgba: rgba)).frame(width: 20, height: 20)
                }
                .accessibilityLabel("Recolor")
            }
            // Text boxes are selected.
            if let look = tools.textLook {
                Divider().frame(height: 20)
                Menu {
                    TextFormatItems(items: TextFormatMenu.items(look), run: tools.format)
                } label: {
                    Image(systemName: "textformat")
                }
                .accessibilityLabel("Text Format")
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

struct SwatchEdit: Identifiable {
    var index: Int
    var rgba: UInt32
    var id: Int { index }
}

/// The system color picker (wheel, grid, sliders, hex, eyedropper, saved colors).
struct SwatchColorPicker: UIViewControllerRepresentable {
    var initial: UInt32
    var onChange: (UInt32) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onChange: onChange) }

    func makeUIViewController(context: Context) -> UIColorPickerViewController {
        let vc = UIColorPickerViewController()
        vc.supportsAlpha = false
        vc.selectedColor = UIColor(Color(rgba: initial | 0xFF))
        vc.delegate = context.coordinator
        return vc
    }

    func updateUIViewController(_ vc: UIColorPickerViewController, context: Context) {}

    final class Coordinator: NSObject, UIColorPickerViewControllerDelegate {
        let onChange: (UInt32) -> Void
        init(onChange: @escaping (UInt32) -> Void) { self.onChange = onChange }

        func colorPickerViewController(_ vc: UIColorPickerViewController, didSelect color: UIColor, continuously: Bool) {
            var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            color.getRed(&r, green: &g, blue: &b, alpha: &a)
            let c = { (v: CGFloat) in UInt32(max(0, min(255, (v * 255).rounded()))) }
            onChange(c(r) << 24 | c(g) << 16 | c(b) << 8 | 0xFF)
        }
    }
}

/// Size of the current tool: a preview dot and a slider.
struct SizeSlider: View {
    @ObservedObject var tools: ToolState

    var body: some View {
        let width = tools.width(tools.kind)
        // Eraser values are radii; the dot shows the diameter, capped to fit.
        let diameter = tools.kind == .eraser ? width * 2 : width
        HStack(spacing: 6) {
            ZStack {
                if tools.kind == .text {
                    Text("A").font(.system(size: min(max(width, 9), 26)))
                } else if tools.kind == .eraser {
                    Circle().stroke(Color.primary.opacity(0.7), lineWidth: 1.2)
                        .frame(width: min(diameter, 26), height: min(diameter, 26))
                } else {
                    Circle().fill(Color(rgba: tools.colors.indices.contains(tools.colorIndex) ? tools.colors[tools.colorIndex] | 0xFF : 0x333333FF))
                        .frame(width: min(max(diameter, 2), 26), height: min(max(diameter, 2), 26))
                }
            }
            .frame(width: 26, height: 28)
            Slider(value: Binding(get: { tools.widthSlider }, set: { tools.widthSlider = $0 }), in: 0...1) { editing in
                tools.adjustingSize = editing
            }
            .anchorPreference(key: SizeSliderAnchor.self, value: .bounds) { $0 }
                .frame(width: 104)
                .accessibilityLabel("Size")
                .accessibilityValue(loc("\(decimal(width)) points"))
        }
    }
}

/// Shown while dragging the size slider: a sample stroke at the size and color
/// it will have on screen at fit zoom (the eraser shows its outline).
struct SizePreview: View {
    @ObservedObject var tools: ToolState
    /// Screen points per page point at fit zoom.
    var scale: CGFloat
    /// On a surface of its own.
    var floating = true

    var body: some View {
        if floating {
            sample
                .padding(12)
                .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
                .shadow(color: .black.opacity(0.15), radius: 10, y: 3)
        } else {
            sample
        }
    }

    private var sampleFont: UIFont {
        var style = tools.current.textStyle
        style.size *= scale
        return style.uiFont
    }

    private var sample: some View {
        let width = tools.width(tools.kind)
        return VStack(spacing: 6) {
            ZStack {
                if tools.kind == .text {
                    Text("Aa").font(Font(sampleFont)).foregroundStyle(.primary).fixedSize()
                } else if tools.kind == .eraser {
                    Circle()
                        .stroke(Color.primary.opacity(0.7), lineWidth: 1.5)
                        .frame(width: width * 2, height: width * 2)
                } else {
                    let rgba = tools.colors.indices.contains(tools.colorIndex) ? tools.colors[tools.colorIndex] : 0x333333FF
                    let opacity = tools.kind == .pencil ? 0.8 : 1.0
                    Wave()
                        .stroke(Color(rgba: rgba).opacity(opacity),
                                style: StrokeStyle(lineWidth: width * scale, lineCap: tools.kind == .highlighter ? .butt : .round, lineJoin: .round))
                        .frame(width: 180, height: 50)
                }
            }
            .frame(width: 220, height: max(70, tools.kind == .eraser ? width * 2 + 16 : width * scale + 40))
            Text(verbatim: "\(decimal(width)) pt")
                .appFont(.caption1, digits: true)
                .foregroundStyle(.secondary)
        }
    }
}

struct Wave: Shape {
    func path(in r: CGRect) -> Path {
        var p = Path()
        p.move(to: CGPoint(x: r.minX, y: r.midY))
        p.addCurve(to: CGPoint(x: r.maxX, y: r.midY),
                   control1: CGPoint(x: r.minX + r.width * 0.35, y: r.minY),
                   control2: CGPoint(x: r.minX + r.width * 0.65, y: r.maxY))
        return p
    }
}

/// Where the size slider is, for placing its preview.
struct SizeSliderAnchor: PreferenceKey {
    static var defaultValue: Anchor<CGRect>?
    static func reduce(value: inout Anchor<CGRect>?, nextValue: () -> Anchor<CGRect>?) {
        value = value ?? nextValue()
    }
}
