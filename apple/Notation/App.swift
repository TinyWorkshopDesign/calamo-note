import SwiftUI

@main
enum Program {
    static func main() {
        #if targetEnvironment(macCatalyst)
        // As the service was before it was a program of its own: the app replaces it.
        if CommandLine.arguments.contains("-service") { exit(0) }
        #endif
        NotationApp.main()
    }
}

struct NotationApp: App {
    @StateObject private var store = NotebookStore.shared
    #if targetEnvironment(macCatalyst)
    @UIApplicationDelegateAdaptor private var window: MacWindow
    #endif

    var body: some Scene {
        WindowGroup {
            OnlyWindow()
                .modifier(AppFontsRoot())
                .modifier(ThemeRoot())
                .environmentObject(store)
                .onAppear {
                    store.onProtected = { id in
                        LastPages.forget(id)
                        Task { await PagePictures.shared.forget() }
                    }
                    #if PENCIL_DIAGNOSTICS
                    NotebookSession.preparePencilCounts()
                    #endif
                    store.start()
                    // What would hold up the first notebook, or a screen that asks for it.
                    Task.detached(priority: .utility) {
                        Renderer.prepare()
                        BiometricKey.refreshName()
                    }
                    #if targetEnvironment(macCatalyst)
                    SearchService.shared.appStarted()
                    AssistantServer.shared.update()
                    #endif
                    UpdateChecker.shared.checkIfNeeded()
                }
                .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
                    Task.detached(priority: .utility) { BiometricKey.refreshName() }
                    UpdateChecker.shared.checkIfNeeded()
                }
        }
        .commands { AppCommands(actions: .shared) }
    }
}

/// The app in its window. On the Mac the system could make a second one: it stays empty
/// until it is gone (`MacWindow`).
private struct OnlyWindow: View {
    #if targetEnvironment(macCatalyst)
    @StateObject private var claim = MacWindow.Claim()

    var body: some View {
        if claim.isMain {
            // Files opened from Finder come to the window there is.
            RootView().handlesExternalEvents(preferring: ["*"], allowing: ["*"])
        }
    }
    #else
    var body: some View { RootView() }
    #endif
}

extension NotebookSession: Identifiable {}

/// Launch arguments (also settable in the Xcode scheme):
///   -openFirst YES    open the most recent notebook (creates one if there is none)
///   -testLibrary <name>  use a library of its own, in the caches folder
///   -copyLibrary <path>  on the Mac: keep the notebooks also in that folder
///   -chooseLibrary <path>  choose that folder for the notebooks and move them there; "own": go back
///   -testDrop <paths>  add files as if dropped on the list, separated by commas; -testDropInto <folder>
///   -testInsert <paths>  add PDFs as if dropped on the first page of the open notebook
///   -importNotebook <path>  make a notebook from that PDF and open it
///   -importPhoto <path>  the same from a photo, as if scanned with the camera
///   -fileFirst <name>  move the most recent notebook outside folders into that folder
///   -showFolder <path>  open that folder in the list, e.g. School/Physics
///   -showPlace <place>  open recents, favorites, secure or deleted
///   -securePassword <password>  choose it for the secure notes, or unlock them with it
///   -protectFirst <n>  then make the first notebooks of the list secure; -openSecure YES opens the first one
///   -newPassword <password>  then change it; -unprotectFirst YES takes the protection of the first one away
///   -testKey YES      then keep the key for Face ID or Touch ID, and say whether it could
///   -testService YES  start the service with the test library, say how it goes and stop it
///   -testPort <n>     answer the AI apps on that port (the service, NotationSearch, has it too)
///   -lockAfter <n>    then lock after n seconds; -closeAfter <n> closes the open notebook, -leaveAfter <n> shows the main list
///   -notation.sidebar NO  hide the sidebar
///   -findText <text>  search the library; -openFound <n> opens the last place found after n seconds
///   -selectFirst <n>  select the first notebooks of the list
///   -selectFolders <n>  select its first folders too
///   -moveSelected <folder>  then move what is selected there
///   -deleteSelected ask|now  or delete the folders selected
///   -showNew YES      open the sheet for a new notebook
///   -folderDemo YES   make some folders with colors and symbols
///   -coverDemo YES    make a folder with a notebook for every cover design
///   -showSettings <screen>  open the settings: main, library, secure, assistants, theme, interfaceFont, folderFont, icon or updates
///   -notation.theme <theme>  e.g. leonardo, gruvbox or tokyoNight
///   -font.interface <font>, -font.folders <font>  e.g. rounded, serif, "Avenir Next"
///   -showIcons YES   open the choice of the app icon
///   -testIcon <asset>  take that icon
///   -testSize <w>x<h>,…  on the simulator of an iPad: the window of an iPhone, one size after the other
///   -selftest YES     draw synthetic strokes into the opened notebook
///   -fingerDraws YES  fingers draw too (simulator has no Pencil); scrolling then needs two fingers
struct RootView: View {
    @EnvironmentObject private var store: NotebookStore
    /// At first the one left by a window that was closed before all of it could be saved.
    @State private var session = NotebookStore.shared.openSession
    @State private var openError: String?
    #if DEBUG
    @State private var autoOpened = false
    #endif
    /// Given by the system to open, until it can be done.
    @State private var toOpen: [OpenedFile] = []
    /// A secure notebook to open once it is unlocked, and where.
    @State private var toUnlock: NotebookSummary?
    @State private var foundLocked: FoundText?
    /// A notebook that is somewhere else, to be added or not.
    @State private var outside: OutsideNotebook?
    /// What is beside the sidebar: any place but a folder, and the folders shown over it.
    @State private var root = ListRoute.main
    @State private var path: [ListRoute] = []
    @AppStorage("notation.sidebar") private var showsSidebar = true
    /// In a narrow window, one at a time.
    @State private var compactColumn = NavigationSplitViewColumn.detail
    /// First launch: ask for the writing hand (skipped by the debug auto-open). The mouse has none,
    /// and on an iPhone fingers write: there it is only in the menu.
    @State private var askHand = {
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "openFirst") { return false }
        #endif
        return !isMac && !isPhone && !WritingHand.isChosen
    }()

    // In two parts: the compiler gives up on all of it at once.
    var body: some View {
        browser
        .alert("Notebooks", isPresented: Binding(get: { store.lastError != nil }, set: { if !$0 { store.lastError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.lastError ?? "")
        }
        .sheet(isPresented: $askHand) {
            WritingHandSheet { askHand = false }
        }
        .fullScreenCover(item: $session) { s in
            NotebookView(session: s) {
                guard s.close() else { return }
                session = nil
                // Locked again as soon as the note is closed, but not among the others in
                // their list: the password would be asked for each.
                if s.isSecure, root != .secure { store.lock() } else { store.refresh() }
            }
        }
        .onChange(of: session?.url, initial: true) { store.openSession = session }
        .onReceive(store.$asksToOpen) { url in
            guard let url else { return }
            Task {
                // Taken: another window is not to open it again.
                store.asksToOpen = nil
                if session?.url == url { return }
                guard await clearScreen() else { return }
                open(url)
            }
        }
        .onOpenURL { if $0.isFileURL { toOpen.append(OpenedFile($0)) } }
        .task(id: canOpen ? toOpen.count : 0) {
            guard canOpen, !toOpen.isEmpty else { return }
            let files = toOpen
            toOpen = []
            // Not stopped by the next one.
            Task { await openFiles(files) }
        }
        .alert("Add “\(outside?.title ?? "")” to Your Notebooks?", isPresented: Binding(get: { outside != nil }, set: { if !$0 { outside = nil } }), presenting: outside) { nb in
            Button("Add and Open") { Task { if let url = await store.add([nb.file.url], to: nil).first { open(url) } } }
            Button("Cancel", role: .cancel) {}
        } message: { nb in
            Text(nb.isKnown ? "You have this notebook already: what is only in the other copy is added to it. The other copy is not changed."
                 : "It is not in your notebooks folder. A copy is added; the original is not changed.")
        }
        .alert("Could not open notebook", isPresented: Binding(get: { openError != nil }, set: { if !$0 { openError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(openError ?? "")
        }
        #if DEBUG
        .task { await testSizes() }
        .task {
            #if targetEnvironment(macCatalyst)
            if UserDefaults.standard.bool(forKey: "testService") { await testService() }
            #endif
            if let name = UserDefaults.standard.string(forKey: "showPlace"),
               let place = ["recents": ListRoute.recents, "favorites": .favorites, "secure": .secure, "deleted": .deleted][name] {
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
            #if targetEnvironment(macCatalyst)
            if let path = UserDefaults.standard.string(forKey: "copyLibrary") {
                autoOpened = true
                Task { await LibraryCopy.shared.use(URL(fileURLWithPath: path, isDirectory: true)) }
                return
            }
            #endif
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
            if let password = UserDefaults.standard.string(forKey: "securePassword") {
                autoOpened = true
                Task { await testSecure(password, list) }
                return
            }
            if UserDefaults.standard.integer(forKey: "protectFirst") > 0 {
                autoOpened = true
                // Without the password: with the one there is.
                Task { await store.protect(Array(list.prefix(UserDefaults.standard.integer(forKey: "protectFirst")))) }
                return
            }
            if UserDefaults.standard.bool(forKey: "openSecure") {
                autoOpened = true
                // The published lists are set after this call.
                Task { if let first = store.locked.first { open(first.url) } }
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
        #endif
    }

    #if DEBUG
    #if targetEnvironment(macCatalyst)
    /// The service has no launch arguments of ours: it finds the test library in the preferences.
    private func testService() async {
        let d = UserDefaults.standard, service = SearchService.shared
        guard let library = testLibraryName, !service.isOn else { return NSLog("The service is on, or there is no test library") }
        let domain = Bundle.main.bundleIdentifier ?? ""
        var kept = d.persistentDomain(forName: domain) ?? [:]
        kept["testLibrary"] = library
        d.setPersistentDomain(kept, forName: domain)
        service.set(true)
        for _ in 0..<10 {
            try? await Task.sleep(for: .seconds(1))
            service.look()
            NSLog("Service on: %d, to be allowed: %d, %@, %@", service.isOn, service.needsApproval, service.error ?? "no error", service.report.map { "\($0)" } ?? "silent")
            if service.report != nil { break }
        }
        service.set(false)
        d.removeObject(forKey: "testLibrary")
        NSLog("Service on: %d, test library forgotten: %d", service.isOn, d.persistentDomain(forName: domain)?["testLibrary"] == nil)
    }
    #endif

    /// The window takes the sizes given, as when an iPhone Duo is opened and closed.
    private func testSizes() async {
        // `-testLandscape YES` turns the simulator of an iPhone on its side.
        if UserDefaults.standard.bool(forKey: "testLandscape") {
            UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first?
                .requestGeometryUpdate(.iOS(interfaceOrientations: .landscapeRight))
        }
        // After the first notebook is open.
        try? await Task.sleep(for: .seconds(1.5))
        guard !isMac, let sizes = UserDefaults.standard.string(forKey: "testSize"),
              let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.windows.first }).first,
              let screen = window.windowScene?.screen.bounds else { return }
        for (i, size) in sizes.split(separator: ",").enumerated() {
            let s = size.split(separator: "x").compactMap { Double($0) }
            guard s.count == 2 else { return }
            if i > 0 { try? await Task.sleep(for: .seconds(8)) }
            // The size classes Apple gives for the two displays.
            let isOpen = min(s[0], s[1]) >= 600
            window.traitOverrides.userInterfaceIdiom = .phone
            window.traitOverrides.horizontalSizeClass = isOpen ? .regular : .compact
            window.traitOverrides.verticalSizeClass = isOpen || s[1] > s[0] ? .regular : .compact
            window.frame = CGRect(x: (screen.width - s[0]) / 2, y: 0, width: s[0], height: s[1])
            // `-testEdge <n>`: taken on the right, as by the bars of the system on an iPhone Duo.
            let edge = UIEdgeInsets(top: 0, left: 0, bottom: 0, right: UserDefaults.standard.double(forKey: "testEdge"))
            window.rootViewController?.additionalSafeAreaInsets = edge
            window.rootViewController?.presentedViewController?.additionalSafeAreaInsets = edge
        }
    }
    #endif

    private var browser: some View {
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
        .onChange(of: root == .secure ? store.secureState == .unlocked : root != .deleted && root != .favorites, initial: true) { _, canAdd in
            AppActions.shared.canAdd = canAdd
        }
        .onChange(of: session.map(\.isSecure) ?? (root == .secure), initial: true) { _, shows in
            store.showsSecure = shows
            if session == nil { store.lockIfNotShown() }
        }
        .onReceive(store.locking) {
            guard let open = session, open.isSecure else { return }
            guard open.close(locking: true) else { return }
            if open.core.hasPending { store.lastError = open.lastError }
            // Nothing of it is seen going away.
            var still = Transaction()
            still.disablesAnimations = true
            withTransaction(still) { session = nil }
        }
        .unlocking($toUnlock) { open($0.url, at: foundLocked) }
        .onChange(of: path) { _, path in
            if case .folder(let shown) = path.last { store.noteUsed(folder: shown) }
        }
        .onChange(of: store.folders.map(\.path)) { _, folders in
            // One that is no longer there, deleted here or elsewhere.
            if let gone = path.firstIndex(where: { if case .folder(let f) = $0 { !folders.contains(f) } else { false } }) {
                path.removeSubrange(gone...)
            }
        }
    }

    @ViewBuilder
    private func screen(_ place: ListRoute) -> some View {
        if place == .deleted {
            RecentlyDeletedView()
        } else if place == .secure {
            SecureNotesView(open: open)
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

    #if DEBUG
    /// See the launch arguments.
    private func testSecure(_ password: String, _ list: [NotebookSummary]) async {
        let d = UserDefaults.standard
        do {
            if store.secureState == .locked {
                if try await !store.unlock(password: password) { openError = "Wrong password" }
            } else {
                try await store.setUpVault(password: password, biometric: false)
            }
        } catch {
            openError = error.localizedDescription
        }
        if d.integer(forKey: "protectFirst") > 0 { await store.protect(Array(list.prefix(d.integer(forKey: "protectFirst")))) }
        try? await Task.sleep(for: .seconds(2))
        do {
            if let new = d.string(forKey: "newPassword") { try await store.changePassword(from: password, to: new) }
            if d.bool(forKey: "testKey"), let vault = store.vault {
                try BiometricKey.save(vault: vault)
                openError = "Key kept for \(BiometricKey.name ?? "nothing")"
                NSLog("%@", openError ?? "")
            }
        } catch {
            NSLog("%@", error.localizedDescription)
            openError = error.localizedDescription
        }
        if d.bool(forKey: "unprotectFirst"), let first = store.secure.first { await store.protect([first], false) }
        if d.bool(forKey: "openSecure"), let first = store.secure.first { open(first.url) }
        if d.integer(forKey: "closeAfter") > 0 {
            try? await Task.sleep(for: .seconds(d.integer(forKey: "closeAfter")))
            AppActions.shared.notebook.send(.close)
        }
        if d.integer(forKey: "leaveAfter") > 0 {
            try? await Task.sleep(for: .seconds(d.integer(forKey: "leaveAfter")))
            show(.main)
        }
        if d.integer(forKey: "lockAfter") > 0 {
            try? await Task.sleep(for: .seconds(d.integer(forKey: "lockAfter")))
            store.lock()
        }
    }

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
    #endif

    // MARK: - Files opened from Finder, Files and other apps

    private struct OutsideNotebook {
        var file: OpenedFile
        var title: String
        var isKnown: Bool
    }

    private var canOpen: Bool { !askHand && store.moving == nil && !store.isAdding && (store.isLoaded || store.missingFolder != nil) }

    /// Notebooks of the library are opened, others can be added; PDFs become notebooks.
    private func openFiles(_ files: [OpenedFile]) async {
        if files.count == 1, let own = store.own(files[0].url), own == session?.url { return }
        guard await clearScreen() else { return }
        guard store.missingFolder == nil else {
            openError = loc("The folder of your notebooks is not available now.")
            return
        }
        var ready: [URL] = []
        for file in files {
            if file.url.pathExtension.lowercased() != Core.packageExtension {
                ready += await store.add([file.url], to: nil)
            } else if let own = store.own(file.url) {
                store.recover(store.deleted.filter { $0.url == own })
                ready.append(own)
            } else if let (title, isKnown) = await store.outside(file.url) {
                outside = OutsideNotebook(file: file, title: title, isKnown: isKnown)
            } else {
                openError = loc("“\(file.url.lastPathComponent)” is not a readable notebook.")
            }
        }
        // Several are left in the list.
        if ready.count == 1, outside == nil { open(ready[0]) }
    }

    /// Closes the open notebook and what is over the list, and waits until it is gone.
    private func clearScreen() async -> Bool {
        if let open = session {
            guard open.close() else { return false }
            session = nil
            if open.isSecure { store.lock() } else { store.refresh() }
        }
        AppActions.shared.library.send(.closeSheets)
        let windows = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }
        let deadline = ContinuousClock.now + .seconds(3)
        repeat {
            do { try await Task.sleep(for: .milliseconds(100)) } catch { return false }
            // Another request may have opened a notebook during dismissal.
            guard session == nil else { return false }
            if !windows.contains(where: { $0.rootViewController?.presentedViewController != nil }) { return true }
        } while ContinuousClock.now < deadline
        openError = loc("The notebook could not be opened.")
        return false
    }

    private func open(_ url: URL) { open(url, at: nil) }

    private func open(_ url: URL, at found: FoundText?) {
        // An asynchronous import must never replace a newer editing session.
        guard session == nil else { return }
        // Asked for over the folder it is in.
        if let closed = store.locked.first(where: { $0.url == url }), !store.isOpen(closed) {
            (foundLocked, toUnlock) = (found, closed)
            return
        }
        do {
            let opened = try NotebookSession.open(url: url)
            opened.found = found
            session = opened
            if !opened.isSecure { store.noteOpened(url) }
        } catch {
            openError = error.localizedDescription
            store.lockIfNotShown()
        }
    }
}
