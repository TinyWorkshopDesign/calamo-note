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
///   -selftest YES     draw synthetic strokes into the opened notebook
///   -fingerDraws YES  fingers draw too (simulator has no Pencil); scrolling then needs two fingers
struct RootView: View {
    @EnvironmentObject private var store: NotebookStore
    @State private var session: NotebookSession?
    @State private var openError: String?
    @State private var autoOpened = false

    var body: some View {
        NavigationStack {
            NotebookListView(open: open)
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
            guard !autoOpened, UserDefaults.standard.bool(forKey: "openFirst") else { return }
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
