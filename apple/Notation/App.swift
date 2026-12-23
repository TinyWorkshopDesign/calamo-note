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
///   -selftest YES     draw synthetic strokes into the opened notebook
///   -fingerDraws YES  fingers draw too (simulator has no Pencil); scrolling then needs two fingers
struct RootView: View {
    @EnvironmentObject private var store: NotebookStore
    @State private var session: NotebookSession?
    @State private var openError: String?
    @State private var autoOpened = false
    /// First launch: ask for the writing hand (skipped by the debug auto-open).
    @State private var askHand = !WritingHand.isChosen && !UserDefaults.standard.bool(forKey: "openFirst")

    var body: some View {
        NavigationStack {
            NotebookListView(open: open)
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
        .onReceive(store.$notebooks.dropFirst()) { list in
            guard !autoOpened else { return }
            if let path = UserDefaults.standard.string(forKey: "importNotebook") {
                autoOpened = true
                Task { if let url = await store.importPDF(URL(fileURLWithPath: path)) { open(url) } }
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

    private func open(_ url: URL) {
        do {
            session = try NotebookSession.open(url: url)
        } catch {
            openError = error.localizedDescription
        }
    }
}
