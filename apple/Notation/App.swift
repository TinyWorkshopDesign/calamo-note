import SwiftUI

@main
struct NotationApp: App {
    @StateObject private var store = NotebookStore()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(store)
                .onAppear { store.start() }
        }
    }
}

extension NotebookSession: Identifiable {}

/// Launch arguments (also settable in the Xcode scheme):
///   -openFirst YES    open the most recent notebook (creates one if there is none)
///   -importNotebook <path>  make a notebook from that PDF and open it
///   -importPhoto <path>  the same from a photo, as if scanned with the camera
///   -fileFirst <name>  move the most recent notebook outside folders into that folder
///   -showFolder <name>  open that folder in the list
///   -showNew YES      open the sheet for a new notebook
///   -coverDemo YES    make a folder with a notebook for every cover design
///   -showIcons YES   open the choice of the app icon
///   -testIcon <asset>  take that icon
///   -selftest YES     draw synthetic strokes into the opened notebook
///   -fingerDraws YES  fingers draw too (simulator has no Pencil); scrolling then needs two fingers
struct RootView: View {
    @EnvironmentObject private var store: NotebookStore
    @State private var session: NotebookSession?
    @State private var openError: String?
    @State private var autoOpened = false
    /// Folder shown over the main list, if any.
    @State private var path: [FolderRoute] = []
    /// First launch: ask for the writing hand (skipped by the debug auto-open).
    @State private var askHand = !WritingHand.isChosen && !UserDefaults.standard.bool(forKey: "openFirst")

    var body: some View {
        NavigationStack(path: $path) {
            NotebookListView(open: open)
                .navigationDestination(for: FolderRoute.self) { NotebookListView(folder: $0.name, open: open) }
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
            if UserDefaults.standard.bool(forKey: "coverDemo") {
                autoOpened = true
                Task { makeCoverDemo() }
                return
            }
            if let name = UserDefaults.standard.string(forKey: "showFolder") {
                autoOpened = true
                path = [FolderRoute(name: name)]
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
        path = [FolderRoute(name: folder)]
    }

    private func open(_ url: URL) {
        do {
            session = try NotebookSession.open(url: url)
        } catch {
            openError = error.localizedDescription
        }
    }
}
