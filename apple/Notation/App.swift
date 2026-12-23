import SwiftUI

@main
struct NotationApp: App {
    @StateObject private var store = NotebookStore()

    var body: some Scene {
        WindowGroup {
            RootView()
                .modifier(AppFontsRoot())
                .environmentObject(store)
                .onAppear { store.start() }
        }
        .commands { AppCommands(actions: .shared) }
    }
}

extension NotebookSession: Identifiable {}

/// Launch arguments (also settable in the Xcode scheme):
///   -openFirst YES    open the most recent notebook (creates one if there is none)
///   -testLibrary <name>  use a library of its own, in the caches folder
///   -chooseLibrary <path>  choose that folder for the notebooks and move them there; "own": go back
///   -importNotebook <path>  make a notebook from that PDF and open it
///   -importPhoto <path>  the same from a photo, as if scanned with the camera
///   -fileFirst <name>  move the most recent notebook outside folders into that folder
///   -showFolder <path>  open that folder in the list, e.g. School/Physics
///   -showPlace <place>  open recents, favorites or deleted
///   -notation.sidebar NO  hide the sidebar
///   -findText <text>  search the library; -openFound <n> opens the last place found after n seconds
///   -selectFirst <n>  select the first notebooks of the list
///   -showNew YES      open the sheet for a new notebook
///   -folderDemo YES   make some folders with colors and symbols
///   -coverDemo YES    make a folder with a notebook for every cover design
///   -showSettings <screen>  open the settings: main, library, interfaceFont, folderFont or icon
///   -font.interface <font>, -font.folders <font>  e.g. rounded, serif, "Avenir Next"
///   -showIcons YES   open the choice of the app icon
///   -testIcon <asset>  take that icon
///   -selftest YES     draw synthetic strokes into the opened notebook
///   -fingerDraws YES  fingers draw too (simulator has no Pencil); scrolling then needs two fingers
struct RootView: View {
    @EnvironmentObject private var store: NotebookStore
    @State private var session: NotebookSession?
    @State private var openError: String?
    @State private var autoOpened = false
    /// What is beside the sidebar: any place but a folder, and the folders shown over it.
    @State private var root = ListRoute.main
    @State private var path: [ListRoute] = []
    @AppStorage("notation.sidebar") private var showsSidebar = true
    /// In a narrow window, one at a time.
    @State private var compactColumn = NavigationSplitViewColumn.detail
    /// First launch: ask for the writing hand (skipped by the debug auto-open). The mouse has none.
    @State private var askHand = !isMac && !WritingHand.isChosen && !UserDefaults.standard.bool(forKey: "openFirst")

    var body: some View {
        NavigationSplitView(columnVisibility: Binding(get: { showsSidebar ? .all : .detailOnly }, set: { showsSidebar = $0 != .detailOnly }),
                            preferredCompactColumn: $compactColumn) {
            LibrarySidebar(current: path.last ?? root, go: show)
                .navigationSplitViewColumnWidth(min: 240, ideal: 280, max: 340)
        } detail: {
            NavigationStack(path: $path) {
                screen(root)
                    // Another place, not the same one changed: it starts from the top.
                    .id(root)
                    .navigationDestination(for: ListRoute.self, destination: screen)
            }
        }
        .navigationSplitViewStyle(.balanced)
        .onReceive(store.foldersMoved) { moved in
            path = path.map { if case .folder(let old) = $0, let new = moved[old] { .folder(new) } else { $0 } }
        }
        .onChange(of: root, initial: true) { AppActions.shared.canAdd = root != .deleted && root != .favorites }
        .onChange(of: path) { _, path in
            if case .folder(let shown) = path.last { store.noteUsed(folder: shown) }
        }
        .onChange(of: store.folders.map(\.path)) { _, folders in
            // One that is no longer there, deleted here or elsewhere.
            if let gone = path.firstIndex(where: { if case .folder(let f) = $0 { !folders.contains(f) } else { false } }) {
                path.removeSubrange(gone...)
            }
        }
        .alert("Storage error", isPresented: Binding(get: { store.lastError != nil }, set: { if !$0 { store.lastError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.lastError ?? "")
        }
        .sheet(isPresented: $askHand) {
            WritingHandSheet { askHand = false }
        }
        .fullScreenCover(item: $session) { s in
            NotebookView(session: s) {
                s.close()
                session = nil
                store.refresh()
            }
        }
        .alert("Could not open notebook", isPresented: Binding(get: { openError != nil }, set: { if !$0 { openError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(openError ?? "")
        }
        .task {
            if let name = UserDefaults.standard.string(forKey: "showPlace"),
               let place = ["recents": ListRoute.recents, "favorites": .favorites, "deleted": .deleted][name] {
                show(place)
            }
            if let icon = UserDefaults.standard.string(forKey: "testIcon").flatMap(AppIconChoice.init) {
                try? await Task.sleep(for: .seconds(1))
                do { try await icon.apply() } catch { openError = error.localizedDescription }
            }
        }
        .onReceive(store.$notebooks.dropFirst()) { list in
            guard !autoOpened else { return }
            if let name = UserDefaults.standard.string(forKey: "fileFirst"), let first = list.first(where: { $0.info.folder.isEmpty }) {
                autoOpened = true
                // The published list is set after this call.
                Task { store.move([first], to: name) }
                return
            }
            if let path = UserDefaults.standard.string(forKey: "chooseLibrary") {
                autoOpened = true
                Task {
                    if path == "own" { return await store.useOwnFolder(takes: true) }
                    if let choice = await store.choice(URL(fileURLWithPath: path, isDirectory: true)) { await store.use(choice, takes: true) }
                }
                return
            }
            if UserDefaults.standard.bool(forKey: "folderDemo") {
                Task { makeFolderDemo() }
            }
            if UserDefaults.standard.bool(forKey: "coverDemo") {
                autoOpened = true
                Task { makeCoverDemo() }
                return
            }
            if let name = UserDefaults.standard.string(forKey: "showFolder") {
                autoOpened = true
                show(name)
                return
            }
            if let path = UserDefaults.standard.string(forKey: "importNotebook") {
                autoOpened = true
                Task { if let url = await store.importPDF(URL(fileURLWithPath: path)) { open(url) } }
                return
            }
            if let path = UserDefaults.standard.string(forKey: "importPhoto") {
                autoOpened = true
                Task {
                    do {
                        let pdf = try await Task.detached { try ScanDocument.makePDF(pages: 1) { _ in UIImage(contentsOfFile: path) } }.value
                        if let url = await store.importPDF(pdf) { open(url) }
                        try? FileManager.default.removeItem(at: pdf.deletingLastPathComponent())
                    } catch {
                        store.lastError = error.localizedDescription
                    }
                }
                return
            }
            guard UserDefaults.standard.bool(forKey: "openFirst") else { return }
            autoOpened = true
            if let first = list.first {
                open(first.url)
            } else if let url = store.create(title: "Sample", template: .lined) {
                open(url)
            }
        }
    }

    @ViewBuilder
    private func screen(_ place: ListRoute) -> some View {
        if place == .deleted {
            RecentlyDeletedView()
        } else {
            NotebookListView(place: place, open: open, openFound: { open($0, at: $1) }, go: show)
        }
    }

    /// Shows a place at once; a folder with those it is in to go back to.
    private func show(_ place: ListRoute) {
        var still = Transaction()
        still.disablesAnimations = true
        withTransaction(still) {
            if case .folder(let folder) = place {
                root = .main
                path = NotebookFolder.chain(folder).map(ListRoute.folder)
            } else {
                root = place
                path = []
            }
        }
        compactColumn = .detail
    }

    /// Shows a folder ("" = the main list).
    private func show(_ folder: String) { show(folder.isEmpty ? .main : .folder(folder)) }

    /// Folders with colors and symbols, one inside another, for screenshots.
    private func makeFolderDemo() {
        for (name, parent, color, symbol) in [("School", "", "#4a55c0", "school"), ("Physics", "School", "#c0392b", "science"),
                                              ("Calculus", "School", "#2f8f5b", "math"), ("Travel", "", "#d9772b", "travel"),
                                              ("Recipes", "", "#d0608f", "food"), ("Work", "", "", "work"), ("Old Things", "", "#66707a", "")] {
            if let path = store.addFolder(name, in: parent, color: color, symbol: symbol), path == "School/Physics",
               !store.notebooks.contains(where: { $0.info.folder == path }) {
                _ = store.create(title: "Optics", folder: path)
            }
        }
    }

    /// A folder with a notebook for every cover design, labels and title lengths mixed.
    private func makeCoverDemo() {
        let folder = "Cover Demo"
        let titles = ["Diary", "Physics", "Notes on Thermodynamics", "旅の記録", "Internationalization", "Recipes",
                      "A rather long title that needs several lines to be read in full"]
        for (i, d) in Covers.catalog.enumerated() {
            let label = i % 3 == 2 ? d.label + ((CoverLabel(rawValue: d.label)?.hasCorners == true) ? CoverLabel.round : "") : ""
            let cover = CoverInfo(design: d.id, color: d.variants[i % d.variants.count].color, label: label)
            _ = store.create(title: titles[i % titles.count], template: PageTemplate.allCases[i % PageTemplate.allCases.count],
                             cover: CoverDraft(cover: cover), folder: folder)
        }
        show(folder)
    }

    private func open(_ url: URL) { open(url, at: nil) }

    private func open(_ url: URL, at found: FoundText?) {
        do {
            let opened = try NotebookSession.open(url: url)
            opened.found = found
            session = opened
            store.noteOpened(url)
        } catch {
            openError = error.localizedDescription
        }
    }
}
