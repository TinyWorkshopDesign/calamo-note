import SwiftUI

/// Order of the notebooks in the list (folders are always by name).
enum NotebookSort: String, CaseIterable, Identifiable {
    case modified, created, title
    var id: String { rawValue }

    var name: String {
        switch self {
        case .modified: return loc("Last Modified")
        case .created: return loc("Date Created")
        case .title: return loc("Title")
        }
    }

    func sorted(_ list: [NotebookSummary]) -> [NotebookSummary] {
        switch self {
        case .modified: return list.sorted { $0.info.modified > $1.info.modified }
        case .created: return list.sorted { $0.info.created > $1.info.created }
        case .title: return list.sorted { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        }
    }
}

/// A screen of the library. Those of the folders are pushed over `main`.
enum ListRoute: Hashable {
    /// The folders last used and the notebooks in none.
    case main
    case recents
    case favorites
    /// A folder, by its path.
    case folder(String)
    case secure
    case deleted
}

/// The folders and notebooks in one place of the library.
struct NotebookListView: View {
    @EnvironmentObject private var store: NotebookStore
    var place = ListRoute.main
    var open: (URL) -> Void
    /// Opens a notebook where a text was found.
    var openFound: (URL, FoundText) -> Void = { _, _ in }
    /// Shows another folder ("" = the main list).
    var go: (String) -> Void = { _ in }

    @Environment(\.horizontalSizeClass) private var sizeClass
    @AppStorage("notation.sort") private var sort = NotebookSort.modified
    /// Folder being made or changed.
    @State private var folderEdit: FolderEdit?
    @State private var deletedFolders: FolderDeletion?
    #if DEBUG
    @State private var creating = UserDefaults.standard.bool(forKey: "showNew")
    #else
    @State private var creating = false
    #endif
    @State private var importing = false
    @State private var scanning = false
    /// A PDF is being imported.
    @State private var busy = false
    /// Files from another app are over the list.
    @State private var filesOver = false
    @State private var renameTarget: NotebookSummary?
    @State private var renameText = ""
    @State private var coverTarget: NotebookSummary?
    /// About to be made secure.
    @State private var toProtect: [NotebookSummary] = []
    @State private var unprotecting: NotebookSummary?
    @State private var choosingLibrary = false
    #if DEBUG
    @State private var showingSettings = UserDefaults.standard.bool(forKey: "showIcons") || UserDefaults.standard.string(forKey: "showSettings") != nil
    @State private var settingsRoute: SettingsSheet.Screen? = NotebookListView.settingsScreen
    #else
    @State private var showingSettings = false
    @State private var settingsRoute: SettingsSheet.Screen?
    #endif

    @StateObject private var search = LibrarySearch()
    @ObservedObject private var actions = AppActions.shared
    @ObservedObject private var updates = UpdateChecker.shared
    /// Not under another screen of the navigation.
    @State private var isShown = false
    #if DEBUG
    @State private var testedLibrary = false
    @State private var testedSelection = false
    #endif
    @State private var searchShown = false
    /// Notebooks and folders selected, as they are dragged (see `ListDrag`); nil when not selecting.
    @State private var selection: Set<String>?

    /// Path of the folder, if it is one.
    private var folder: String? { if case .folder(let path) = place { path } else { nil } }
    /// Notebooks from any folder.
    private var isMixed: Bool { place == .recents || place == .favorites }
    private var folders: [NotebookFolder] {
        if place == .main { return store.recentFolders }
        return isMixed ? [] : store.subfolders(of: folder ?? "")
    }
    private var canAddFolder: Bool { NotebookFolder.depth(folder ?? "") < NotebookFolder.maxDepth }
    private var notebooks: [NotebookSummary] {
        switch place {
        case .recents: return store.recents
        case .favorites: return sort.sorted(store.listed.filter(\.info.favorite))
        default: return sort.sorted(store.listed.filter { $0.info.folder == folder ?? "" })
        }
    }

    private var selected: [NotebookSummary] { notebooks.filter { selection?.contains($0.info.id) == true } }
    private var selectedFolders: [NotebookFolder] { store.folders(in: Array(selection ?? [])) }
    /// Everything here that can be selected.
    private var selectable: Set<String> { Set(notebooks.map(\.info.id) + folders.map { ListDrag.folder($0.path) }) }

    private var title: String {
        // The title bar stays in sight over an open notebook.
        if isMac, let open = actions.notebookTitle { return open }
        if let selection { return selection.isEmpty ? loc("Select Items") : selection.count == 1 ? loc("1 Selected") : loc("\(selection.count) Selected") }
        // The search field closes to a button and hides its text.
        if search.isActive { return "\"\(search.text)\"" }
        switch place {
        case .recents: return loc("Recents")
        case .favorites: return loc("Favorites")
        default: return folder.map(NotebookFolder.name) ?? loc("Notebooks")
        }
    }

    var body: some View {
        Group {
            if search.isActive { results } else { content }
        }
        .themedScreen()
        // They would not be seen among the favorites.
        .listDrop(isTargeted: $filesOver, files: place == .favorites ? nil : { store.take($0, into: folder ?? "") })
        .searchable(text: $search.query, isPresented: $searchShown, prompt: "Titles and contents")
        .onChange(of: search.query) {
            if search.isActive { selection = nil }
            search.start(in: store.notebooks)
        }
        .onAppear {
            isShown = true
            search.resume(in: store.notebooks)
        }
        .onDisappear {
            isShown = false
            search.pause()
        }
        .onReceive(actions.library) { action in
            guard isShown else { return }
            switch action {
            case .newNotebook: creating = true
            case .importPDF: importing = true
            case .newFolder: if canAddFolder { askFolder() }
            case .find: searchShown = true
            case .settings:
                settingsRoute = nil
                showingSettings = true
            case .updates:
                settingsRoute = .updates
                showingSettings = true
                UpdateChecker.shared.check(manual: true)
            case .closeSheets:
                (creating, importing, scanning, showingSettings, choosingLibrary) = (false, false, false, false, false)
                (renameTarget, coverTarget, folderEdit, deletedFolders, toProtect, unprotecting) = (nil, nil, nil, nil, [], nil)
            }
        }
        .onChange(of: selectable) { _, items in
            // Those that left, dragged away or changed elsewhere.
            guard let old = selection, !old.isEmpty else { return }
            let still = old.intersection(items)
            selection = still.isEmpty ? nil : still
        }
        .navigationTitle(title)
        .barTitleFont(folder == nil || search.isActive ? .interface : .folders)
        .navigationBarTitleDisplayMode(isPhone ? .inline : .automatic)
        .navigationBarBackButtonHidden(selection != nil)
        .toolbar {
            if selection == nil { tools } else { selectionTools }
        }
        .safeAreaInset(edge: .bottom) { if selection != nil { selectionBar } }
        #if DEBUG
        .onReceive(store.$notebooks) { list in
            // Launch argument for screenshots: the cover of the notebook with that title.
            if place == .main, coverTarget == nil, let title = UserDefaults.standard.string(forKey: "showCover") {
                coverTarget = list.first { $0.title == title }
            }
            // `-findText <text>` searches the library.
            guard place == .main, !list.isEmpty, !testedLibrary else { return }
            testedLibrary = true
            let d = UserDefaults.standard
            Task {
                // The published list is set after this call.
                if let text = d.string(forKey: "findText") { search.query = text }
                // `-testDrop <paths>` adds files as if dropped, separated by commas; `-testDropInto <folder>`.
                if let paths = d.string(forKey: "testDrop") {
                    let providers = paths.split(separator: ",").compactMap { NSItemProvider(contentsOf: URL(fileURLWithPath: String($0))) }
                    _ = store.take(providers,
                                   into: d.string(forKey: "testDropInto") ?? "")
                }
                // `-openFound <n>` opens the last place found after n seconds.
                if d.integer(forKey: "openFound") > 0 {
                    try? await Task.sleep(for: .seconds(d.integer(forKey: "openFound")))
                    if let f = search.found.last, let m = f.matches.last { openFound(f.url, FoundText(query: search.text, pageID: m.pageID, hit: m.id)) }
                }
            }
        }
        .onReceive(store.$notebooks) { list in
            // `-selectFirst <n>` and `-selectFolders <n>` select in the list shown (see `-showFolder`).
            let d = UserDefaults.standard
            guard place == .main || folder != nil, (folder ?? "") == d.string(forKey: "showFolder") ?? "", !list.isEmpty, !testedSelection else { return }
            testedSelection = true
            Task {
                let (books, places) = (d.integer(forKey: "selectFirst"), d.integer(forKey: "selectFolders"))
                guard books + places > 0 else { return }
                selection = Set(notebooks.prefix(books).map(\.info.id) + folders.prefix(places).map { ListDrag.folder($0.path) })
                // `-moveSelected <folder>`, and `-deleteSelected ask` or `now`.
                try? await Task.sleep(for: .seconds(1))
                if let path = d.string(forKey: "moveSelected") { moveSelected(to: path) }
                if d.string(forKey: "deleteSelected") == "ask" { deleteSelected() }
                if d.string(forKey: "deleteSelected") == "now" { store.deleteFolders(selectedFolders) }
            }
        }
        #endif
        .refreshable { store.refresh() }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.pdf]) { result in
            switch result {
            case .success(let url):
                busy = true
                Task {
                    let nb = await store.importPDF(url, folder: folder ?? "")
                    busy = false
                    if let nb { open(nb) }
                }
            case .failure(let error):
                store.lastError = error.localizedDescription
            }
        }
        .documentCamera(isPresented: $scanning, busy: $busy, onError: { store.lastError = $0 }) { pdf in
            if let nb = await store.importPDF(pdf, folder: folder ?? "") { open(nb) }
        }
        .disabled(busy || store.isAdding || store.securing)
        .overlay {
            if filesOver {
                RoundedRectangle(cornerRadius: 12).strokeBorder(Color.accentColor, lineWidth: 3).padding(4).allowsHitTesting(false)
            }
            if busy || store.isAdding || store.securing {
                ProgressView(store.securing ? "Working…" : "Importing…")
                    .padding(24)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
        }
        .sheet(isPresented: $showingSettings) { SettingsSheet(screen: settingsRoute) }
        .sheet(isPresented: $choosingLibrary) { SettingsSheet(screen: .library) }
        .sheet(isPresented: $creating) {
            NewNotebookSheet { title, template, cover in
                if let url = store.create(title: title, template: template, cover: cover, folder: folder ?? "") { open(url) }
            }
        }
        .sheet(item: $coverTarget) { nb in
            CoverSheet(notebook: nb) { store.setCover($0, of: nb) }
        }
        .folderEditing($folderEdit, deleting: $deletedFolders)
        .protecting($toProtect)
        .unprotecting($unprotecting)
        .alert("Rename Notebook", isPresented: Binding(get: { renameTarget != nil }, set: { if !$0 { renameTarget = nil } })) {
            TextField("Title", text: $renameText)
            Button("Cancel", role: .cancel) {}
            Button("Rename") {
                if let t = renameTarget { store.rename(t, to: renameText.trimmingCharacters(in: .whitespaces)) }
            }
        }
    }

    @ViewBuilder
    private var content: some View {
        let folders = folders, notebooks = notebooks
        ScrollView {
            if place == .main, let location = store.location {
                Label(location.title, systemImage: location.symbol)
                    .appFont(.subheadline)
                    .foregroundStyle(.theme(\.secondary))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 28)
                    .padding(.vertical, 4)
            }
            if place == .main, selection == nil, let release = updates.bannerAvailable {
                UpdateBanner(release: release) { updates.dismissBanner() }
                    .padding(.horizontal, isPhone ? 20 : 28)
                    .padding(.top, 4)
            }
            if place == .main, selection == nil, let last = store.recents.first(where: { !$0.isSecure && !$0.info.pages.isEmpty }) {
                ResumeCard(notebook: last) { openFound(last.url, FoundText(query: "", pageID: $0, hit: "")) }
                    .contextMenu { notebookMenu(last) }
                    .padding(.horizontal, isPhone ? 20 : 28)
                    .padding(.top, 4)
            }
            if let folder {
                FolderBreadcrumb(path: folder, go: go)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 20)
                    .padding(.top, 4)
            }
            if let name = store.missingFolder {
                ContentUnavailableView {
                    Label("Folder Not Available", systemImage: "folder.badge.questionmark")
                } description: {
                    Text("The notebooks are in “\(name)”, which can not be reached now. They appear here as soon as it is back.")
                } actions: {
                    Button("Notebooks Folder…") { choosingLibrary = true }.buttonStyle(.borderedProminent)
                }
                .padding(.top, 120)
            }
            if store.location != nil && notebooks.isEmpty && folders.isEmpty {
                if isMixed {
                    ContentUnavailableView(place == .recents ? "No Recent Notebooks" : "No Favorites",
                                           systemImage: place == .recents ? "clock" : "star",
                                           description: Text(place == .recents ? "Notebooks you open or change are listed here."
                                                             : "Choose Add to Favorites in the menu of a notebook, or drag it onto Favorites in the sidebar."))
                    .padding(.top, 120)
                } else {
                    ContentUnavailableView {
                        Label(folder == nil ? "No Notebooks" : "Empty Folder", systemImage: folder == nil ? "book.closed" : "folder")
                    } description: {
                        Text("Create a notebook to start writing, or import a PDF to write on.")
                    } actions: {
                        Button("New Notebook") { creating = true }
                            .buttonStyle(.borderedProminent)
                        Button("Import PDF…") { importing = true }
                        if DocumentCamera.isSupported { Button("Scan Document…") { scanning = true } }
                    }
                    .padding(.top, 120)
                }
            }
            if !folders.isEmpty {
                if place == .main {
                    sectionTitle("Recent Folders")
                }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 220, maximum: isPhone ? 440 : 320), spacing: 16)], alignment: .leading, spacing: 16) {
                    ForEach(folders) { folderCard($0) }
                }
                .padding(.horizontal, 28)
                .padding(.top, place == .main ? 2 : 16)
            }
            if place == .main, notebooks.isEmpty, selection == nil, store.missingFolder == nil, !store.listed.isEmpty {
                // Shortcuts only. Selection and sorting still act on the current folder.
                sectionTitle("Recents")
                ScrollView(.horizontal) {
                    LazyHStack(alignment: .top, spacing: 22) {
                        ForEach(store.recents) { nb in
                            Button { open(nb.url) } label: {
                                NotebookCard(notebook: nb, detail: nb.info.folder)
                                    .frame(width: isPhone ? 126 : 148)
                                    .fixedSize(horizontal: false, vertical: true)
                            }
                            .buttonStyle(.plain)
                            .contextMenu { notebookMenu(nb) }
                        }
                    }
                    .padding(.vertical, 10)
                    .scrollTargetLayout()
                }
                .scrollTargetBehavior(.viewAligned)
                .contentMargins(.horizontal, 28, for: .scrollContent)
                .padding(.bottom, 24)
            } else {
                if place == .main, !notebooks.isEmpty {
                    HStack(alignment: .firstTextBaseline) {
                        Text("Notebooks").themeTitle(.title3).accessibilityAddTraits(.isHeader)
                        Spacer()
                        Text("\(notebooks.count) in total").appFont(.subheadline, digits: true).foregroundStyle(.theme(\.secondary))
                    }
                    .padding(.horizontal, 28)
                    .padding(.top, 26)
                }
                grid(notebooks).padding(.horizontal, 28).padding(.top, place == .main ? 14 : 28).padding(.bottom, 28)
            }
        }
    }

    private func sectionTitle(_ title: LocalizedStringKey) -> some View {
        Text(title)
            .themeTitle(.title3)
            .accessibilityAddTraits(.isHeader)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 28)
            .padding(.top, 18)
    }

    private func grid(_ list: [NotebookSummary], isMixed: Bool = false) -> some View {
        LazyVGrid(columns: NotebookCard.columns, alignment: .leading, spacing: 32) {
            ForEach(list) { nb in
                let isSelected = selection.map { $0.contains(nb.info.id) }
                // A selected one takes the others with it.
                let dragged = isSelected == true ? selected : [nb], places = isSelected == true ? selectedFolders : []
                Button {
                    if selection != nil { toggle(nb.info.id) } else { open(nb.url) }
                } label: {
                    NotebookCard(notebook: nb, detail: detail(nb, isMixed: isMixed || self.isMixed), showsCreated: sort == .created, isSelected: isSelected)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(isSelected == true ? .isSelected : [])
                .draggable(isSelected == true ? selectedItem : nb.info.id) { DraggedNotebooks(notebooks: dragged, folders: places) }
                .contextMenu { if selection == nil { notebookMenu(nb) } }
            }
        }
    }

    /// Everything found for the text in the search field, in any place.
    private var results: some View {
        let folders = store.folders.filter { search.matches($0.name) }
        let titles = store.listed.filter { search.matches($0.title) }
        let count = folders.count + titles.count + search.found.reduce(0) { $0 + $1.matches.count }
        return ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if count > 0 {
                    Text(count == 1 ? loc("1 result") : loc("\(count) results")).themeTitle(.title3).accessibilityAddTraits(.isHeader)
                }
                if !folders.isEmpty {
                    resultsTitle(loc("Folders"))
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 220, maximum: isPhone ? 440 : 320), spacing: 16)], alignment: .leading, spacing: 16) {
                        ForEach(folders) { folderCard($0) }
                    }
                    .padding(.bottom, 14)
                }
                if !titles.isEmpty {
                    resultsTitle(loc("Titles"))
                    grid(titles, isMixed: true).padding(.bottom, 14)
                }
                if !search.found.isEmpty {
                    resultsTitle(loc("In Notebooks"))
                    DocumentResults(search: search, open: openFound)
                }
                if search.isSearching {
                    HStack(spacing: 10) {
                        ProgressView()
                        Text(search.scanning.map { "Reading pages \($0.done + 1) of \($0.total)…" } ?? "Searching notebooks…")
                            .appFont(.subheadline, digits: true)
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 16)
                } else if folders.isEmpty, titles.isEmpty, search.found.isEmpty {
                    ContentUnavailableView("No Results for \"\(search.text)\"", systemImage: "magnifyingglass",
                                           description: Text("Titles, handwriting, text boxes, PDFs and scans are searched."))
                        .padding(.top, 100)
                }
            }
            .padding(28)
        }
    }

    private func resultsTitle(_ title: String) -> some View {
        Text(title).appFont(.subheadline, weight: .semibold).foregroundStyle(.secondary)
    }

    private func toggle(_ item: String) {
        if selection?.remove(item) == nil { selection?.insert(item) }
    }

    /// All that is selected, to be dragged.
    private var selectedItem: String { (selection ?? []).sorted().joined(separator: "\n") }

    private func moveSelected(to path: String) {
        _ = store.drop([selectedItem], into: path)
        selection = nil
    }

    private func deleteSelected() {
        let folders = selectedFolders
        // Without asking: notebooks can be recovered as they were.
        if folders.isEmpty { actOnSelected(store.delete) } else { deletedFolders = FolderDeletion(folders: folders, notebooks: selected) }
    }

    /// Does something to the notebooks selected and ends the selection.
    private func actOnSelected(_ action: ([NotebookSummary]) -> Void) {
        action(selected)
        selection = nil
    }

    @ToolbarContentBuilder
    private var selectionTools: some ToolbarContent {
        let all = selectable
        ToolbarItem(placement: .topBarLeading) {
            Button(selection == all ? "Deselect All" : "Select All") { selection = selection == all ? [] : all }
        }
        ToolbarItem(placement: .confirmationAction) {
            Button("Done") { selection = nil }
        }
    }

    /// What can be done to what is selected, over the bottom of the list.
    private var selectionBar: some View {
        let items = selected, folders = selectedFolders
        let areFavorites = !items.isEmpty && items.allSatisfy(\.info.favorite)
        return HStack(spacing: 0) {
            Menu {
                FolderMenuItems(store: store, current: folder ?? "", isAllowed: { store.canMove(folders, items, into: $0) }, choose: moveSelected)
                if store.canMove(folders, items, into: "") {
                    Button {
                        moveSelected(to: "")
                    } label: {
                        Label("No Folder", systemImage: "tray")
                    }
                }
                if store.canGather(folders) {
                    Button {
                        askFolder(for: [selectedItem], staysAtTop: !folders.isEmpty)
                    } label: {
                        Label("New Folder…", systemImage: "folder.badge.plus")
                    }
                }
            } label: {
                barItem(loc("Move"), icon: "folder")
            }
            Button {
                actOnSelected { store.setFavorite($0, !areFavorites) }
            } label: {
                barItem(areFavorites ? loc("Unfavorite") : loc("Favorite"), icon: areFavorites ? "star.slash" : "star")
            }
            .notForFolders(folders)
            Button {
                actOnSelected { toProtect = $0.filter { !$0.isSecure } }
            } label: {
                barItem(loc("Secure"), icon: "lock")
            }
            .notForFolders(folders)
            .disabled(items.allSatisfy(\.isSecure))
            Button(role: .destructive, action: deleteSelected) {
                barItem(loc("Delete"), icon: "trash").foregroundStyle(.red)
            }
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 8)
        .barSurface(Capsule())
        .disabled(items.isEmpty && folders.isEmpty)
        .opacity(items.isEmpty && folders.isEmpty ? 0.5 : 1)
        .padding(.bottom, 12)
    }

    @ViewBuilder
    private func barItem(_ name: String, icon: String) -> some View {
        if isPhone, sizeClass == .compact {
            VStack(spacing: 3) {
                Image(systemName: icon).font(.system(size: 18)).frame(height: 22)
                Text(name).appFont(.caption1).lineLimit(1).minimumScaleFactor(0.7)
            }
            .frame(width: 78, height: 54)
            .contentShape(Rectangle())
        } else {
            Label(name, systemImage: icon)
                .appFont(.body)
                .lineLimit(1)
                .fixedSize()
                .padding(.horizontal, 14)
                .frame(minHeight: 50)
                .contentShape(Rectangle())
        }
    }

    @ToolbarContentBuilder
    private var tools: some ToolbarContent {
        if isPhone, sizeClass == .compact {
            // One button for all of them leaves room for the title.
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    selectButton
                    if place != .recents { sortMenu }
                    if place == .main { settingsButton }
                } label: {
                    Label("More", systemImage: "ellipsis")
                }
            }
        } else {
            if place == .main { ToolbarItem(placement: .primaryAction) { settingsButton } }
            ToolbarItem(placement: .primaryAction) { selectButton }
            if place != .recents { ToolbarItem(placement: .primaryAction) { sortMenu } }
        }
        if !isMixed {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button {
                        creating = true
                    } label: {
                        Label("New Notebook", systemImage: "book.closed")
                    }
                    Button {
                        importing = true
                    } label: {
                        Label("Import PDF…", systemImage: "doc.richtext")
                    }
                    if DocumentCamera.isSupported {
                        Button {
                            scanning = true
                        } label: {
                            Label("Scan Document…", systemImage: "doc.viewfinder")
                        }
                    }
                    if canAddFolder {
                        Button {
                            askFolder()
                        } label: {
                            Label("New Folder…", systemImage: "folder.badge.plus")
                        }
                    }
                } label: {
                    Label("Add", systemImage: "plus")
                }
                .disabled(store.location == nil)
            }
        }
    }

    private var settingsButton: some View {
        Button {
            settingsRoute = nil
            showingSettings = true
        } label: { Label("Settings", systemImage: "gearshape") }
    }

    private var selectButton: some View {
        Button { selection = [] } label: { Label("Select", systemImage: "checkmark.circle") }
            .disabled(search.isActive || notebooks.isEmpty && folders.isEmpty)
    }

    private var sortMenu: some View {
        Menu {
            Picker("Sort By", selection: $sort) {
                ForEach(NotebookSort.allCases) { Text($0.name).tag($0) }
            }
        } label: {
            Label("Sort", systemImage: "arrow.up.arrow.down")
        }
    }

    /// Launch arguments for screenshots.
    private static var settingsScreen: SettingsSheet.Screen? {
        #if DEBUG
        let d = UserDefaults.standard
        return d.bool(forKey: "showIcons") ? .icon : d.string(forKey: "showSettings").flatMap(SettingsSheet.Screen.init)
        #else
        return nil
        #endif
    }

    /// Where it is, among notebooks from any folder.
    private func detail(_ nb: NotebookSummary, isMixed: Bool) -> String? {
        guard isMixed, !nb.info.folder.isEmpty else { return nil }
        return "\(nb.info.folder) · \((sort == .created && place != .recents ? nb.info.createdDate : nb.info.modifiedDate).formatted(date: .abbreviated, time: .omitted))"
    }

    private func askFolder(for items: [String] = [], staysAtTop: Bool = false) {
        folderEdit = FolderEdit(parent: staysAtTop ? "" : canAddFolder ? folder ?? "" : NotebookFolder.parent(folder ?? ""), items: items, staysAtTop: staysAtTop)
    }

    private func folderCard(_ f: NotebookFolder) -> some View {
        let item = ListDrag.folder(f.path), isSelected = selection.map { $0.contains(item) }
        return FolderCard(folder: f, showsParent: place == .main, isSelected: isSelected) { toggle(item) }
            .draggable(isSelected == true ? selectedItem : item) {
                DraggedNotebooks(notebooks: isSelected == true ? selected : [], folders: isSelected == true ? selectedFolders : [f])
            }
            .contextMenu {
                if selection == nil { FolderMenu(store: store, folder: f) { folderEdit = $0 } delete: { deletedFolders = FolderDeletion(folders: [$0]) } }
            }
    }

    @ViewBuilder
    private func notebookMenu(_ nb: NotebookSummary) -> some View {
        Button {
            renameText = nb.title
            renameTarget = nb
        } label: {
            Label("Rename", systemImage: "pencil")
        }
        // Its pictures can not be read or written while it is locked.
        if !nb.isLocked {
            Button {
                coverTarget = nb
            } label: {
                Label("Cover…", systemImage: "book.closed")
            }
        }
        Button {
            store.setFavorite([nb], !nb.info.favorite)
        } label: {
            Label(nb.info.favorite ? "Remove from Favorites" : "Add to Favorites", systemImage: nb.info.favorite ? "star.slash" : "star")
        }
        Menu {
            FolderMenuItems(store: store, current: nb.info.folder) { store.move([nb], to: $0) }
            if !nb.info.folder.isEmpty {
                Button {
                    store.move([nb], to: "")
                } label: {
                    Label("No Folder", systemImage: "tray")
                }
            }
            Button {
                askFolder(for: [nb.info.id])
            } label: {
                Label("New Folder…", systemImage: "folder.badge.plus")
            }
        } label: {
            Label("Move to Folder", systemImage: "folder")
        }
        if nb.isSecure {
            Button {
                unprotecting = nb
            } label: {
                Label("Remove Protection…", systemImage: "lock.open")
            }
        } else {
            Button {
                toProtect = [nb]
            } label: {
                Label("Make Secure", systemImage: "lock")
            }
        }
        Button(role: .destructive) {
            // Without asking: it can be recovered.
            store.delete([nb])
        } label: {
            Label("Delete", systemImage: "trash")
        }
    }
}

private extension View {
    /// Folders can not be favorites or secure.
    func notForFolders(_ folders: [NotebookFolder]) -> some View {
        disabled(!folders.isEmpty).opacity(folders.isEmpty ? 1 : 0.35)
    }
}

struct NotebookCard: View {
    static let columns = [GridItem(.adaptive(minimum: isPhone ? 140 : 170, maximum: 220), spacing: isPhone ? 20 : 28)]

    var notebook: NotebookSummary
    /// Under the title, instead of pages and date.
    var detail: String?
    /// Shows the creation date instead of the last change.
    var showsCreated = false
    /// nil when not selecting.
    var isSelected: Bool?
    @Environment(\.appTheme) private var theme

    private var date: Date { showsCreated ? notebook.info.createdDate : notebook.info.modifiedDate }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            picture
                .overlay(alignment: .bottomLeading) {
                    if notebook.isSecure {
                        Image(systemName: notebook.isLocked ? "lock.fill" : "lock.open.fill")
                            .font(.system(size: 17, weight: .semibold))
                            .foregroundStyle(.white)
                            .frame(width: 38, height: 38)
                            .background(.black.opacity(0.55), in: Circle())
                            .padding(10)
                            .accessibilityLabel("Secure Notebook")
                    }
                }
                .overlay(alignment: .bottomTrailing) {
                    if let isSelected {
                        Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                            .font(.title2)
                            .foregroundStyle(.white, isSelected ? Color.accentColor : .clear)
                            .background(.black.opacity(isSelected ? 0 : 0.25), in: Circle())
                            .shadow(color: .black.opacity(0.4), radius: 2)
                            .padding(10)
                    }
                }
                .opacity(isSelected == false ? 0.8 : 1)
            HStack(spacing: 5) {
                Text(notebook.title)
                    .appFont(.headline)
                    .lineLimit(2)
                if notebook.info.favorite {
                    Image(systemName: "star.fill")
                        .font(.caption)
                        .foregroundStyle(.yellow)
                        .accessibilityLabel("Favorite")
                }
            }
            Text(detail ?? (notebook.isLocked ? "" : "\(pages) · ") + date.formatted(date: .abbreviated, time: .shortened))
                .appFont(.caption1)
                .foregroundStyle(.primary.opacity(0.68))
                .lineLimit(2)
                .truncationMode(.middle)
        }
    }

    private var pages: String {
        let count = notebook.info.pages.count
        return count == 1 ? loc("1 page") : loc("\(count) pages")
    }

    @ViewBuilder
    private var picture: some View {
        if LeonardoCover.suits(notebook.info.cover, theme: theme) {
            LeonardoCover(title: notebook.title)
        } else if notebook.showsCover, let image = notebook.thumbnail {
            Image(uiImage: image)
                .resizable()
                .aspectRatio(Covers.aspectRatio, contentMode: .fit)
                .clipShape(CoverShape(size: 200))
                .overlay(CoverShape(size: 200).stroke(.black.opacity(0.12), lineWidth: 0.6))
                .shadow(color: .black.opacity(0.13), radius: 1, y: 1)
                .shadow(color: .black.opacity(0.13), radius: 5, y: 4)
        } else {
            Group {
                if notebook.isSecure {
                    Color.white
                } else if let page = notebook.info.pages.first, theme == .leonardo {
                    PagePicture(notebook: notebook, page: page)
                } else if let image = notebook.thumbnail {
                    Image(uiImage: image).resizable()
                } else {
                    TemplatePreview(template: notebook.info.pages.first?.template ?? .blank)
                }
            }
            .aspectRatio(notebook.isSecure ? Covers.aspectRatio : (notebook.info.pages.first?.paper.width ?? 595) / (notebook.info.pages.first?.paper.height ?? 842), contentMode: .fit)
            .background(Color.white)
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .shadow(color: .black.opacity(0.15), radius: 4, y: 2)
        }
    }
}

/// Small drawing of a page template for cards and pickers.
struct TemplatePreview: View {
    @Environment(\.palette) private var palette
    var template: PageTemplate

    var body: some View {
        Canvas { ctx, size in
            let s = size.width / 595
            let line = Color(red: 0.77, green: 0.82, blue: 0.86)
            switch template {
            case .blank:
                break
            case .lined:
                var y = 78 * s
                while y < size.height - 26 * s {
                    ctx.fill(Path(CGRect(x: 0, y: y, width: size.width, height: max(0.5, 0.6 * s))), with: .color(line))
                    y += 26 * s
                }
            case .grid:
                var x = 7.5 * s
                while x < size.width {
                    ctx.fill(Path(CGRect(x: x, y: 0, width: max(0.5, 0.6 * s), height: size.height)), with: .color(line.opacity(0.8)))
                    x += 20 * s
                }
                var y = 1 * s
                while y < size.height {
                    ctx.fill(Path(CGRect(x: 0, y: y, width: size.width, height: max(0.5, 0.6 * s))), with: .color(line.opacity(0.8)))
                    y += 20 * s
                }
            case .dotted:
                var y = 11 * s
                while y < size.height {
                    var x = 17.5 * s
                    while x < size.width {
                        let r = max(0.6, 0.9 * s)
                        ctx.fill(Path(ellipseIn: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r)), with: .color(.gray.opacity(0.7)))
                        x += 20 * s
                    }
                    y += 20 * s
                }
            case .genkoyoshi, .vertical:
                let ruling = Self.ruling[template] ?? Path()
                ctx.fill(ruling.applying(CGAffineTransform(scaleX: s, y: s)), with: .color(Color(red: 0.84, green: 0.63, blue: 0.55)))
            }
        }
        .background(Color(rgb: palette.paper ?? 0xFFFFFF))
    }

    /// Rulings too intricate to repeat here, taken from the page's own mesh (A4).
    private static let ruling: [PageTemplate: Path] = {
        var out: [PageTemplate: Path] = [:]
        for t in [PageTemplate.genkoyoshi, .vertical] { out[t] = Core.paperMesh(t, .a4).rulingPath }
        return out
    }()
}

/// Row of page templates to choose from.
struct TemplateChooser: View {
    @Binding var template: PageTemplate

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 18) {
                ForEach(PageTemplate.allCases) { t in
                    Button {
                        template = t
                    } label: {
                        VStack(spacing: 6) {
                            TemplatePreview(template: t)
                                .frame(width: 78, height: 110)
                                .background(Color.white)
                                .overlay(RoundedRectangle(cornerRadius: 4)
                                    .stroke(template == t ? Color.accentColor : Color.gray.opacity(0.3), lineWidth: template == t ? 3 : 1))
                            Text(t.title).appFont(.caption1).fixedSize()
                        }
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(template == t ? .isSelected : [])
                }
            }
            .padding(.vertical, 8)
            .padding(.horizontal, 4)
        }
    }
}

struct NewNotebookSheet: View {
    var create: (String, PageTemplate, CoverDraft) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var template: PageTemplate = .lined
    @State private var cover = CoverDraft.next

    var body: some View {
        NavigationStack {
            ThemedForm {
                TextField("Title", text: $title)
                Section("Cover") {
                    // As the list will show it.
                    Group {
                        if cover.cover.isFirstPage {
                            TemplatePreview(template: template)
                                .frame(width: 120, height: 120 / Covers.aspectRatio)
                                .background(.white)
                                .shadow(color: .black.opacity(0.2), radius: 4, y: 2)
                        } else {
                            CoverView(cover: cover.cover, title: name, photo: cover.photo.map(CoverPhoto.temporary), width: 120)
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 8)
                    .accessibilityElement()
                    .accessibilityLabel("Cover")
                    .accessibilityIdentifier("coverPreview")
                    CoverChooser(draft: $cover, title: name)
                }
                Section("Paper") {
                    TemplateChooser(template: $template)
                }
            }
            .navigationTitle("New Notebook")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Create") {
                        dismiss()
                        CoverDraft.advance()
                        create(name, template, cover)
                    }
                }
            }
        }
    }

    private var name: String {
        let t = title.trimmingCharacters(in: .whitespaces)
        return t.isEmpty ? loc("Untitled") : t
    }
}
