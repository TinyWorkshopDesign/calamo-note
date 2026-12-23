import SwiftUI

/// Order of the notebooks in the list (folders are always by name).
enum NotebookSort: String, CaseIterable, Identifiable {
    case modified, created, title
    var id: String { rawValue }

    var name: String {
        switch self {
        case .modified: return "Last Modified"
        case .created: return "Date Created"
        case .title: return "Title"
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
    case deleted
}

/// The folders and notebooks in one place of the library.
struct NotebookListView: View {
    @EnvironmentObject private var store: NotebookStore
    var place = ListRoute.main
    var open: (URL) -> Void
    /// Shows another folder ("" = the main list).
    var go: (String) -> Void = { _ in }

    @AppStorage("notation.sort") private var sort = NotebookSort.modified
    /// Folder being made or changed.
    @State private var folderEdit: FolderEdit?
    @State private var deletedFolder: NotebookFolder?
    @State private var creating = UserDefaults.standard.bool(forKey: "showNew")
    @State private var importing = false
    @State private var scanning = false
    /// A PDF is being imported.
    @State private var busy = false
    @State private var renameTarget: NotebookSummary?
    @State private var renameText = ""
    @State private var coverTarget: NotebookSummary?
    @State private var showingSettings = UserDefaults.standard.bool(forKey: "showIcons") || UserDefaults.standard.string(forKey: "showSettings") != nil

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
        case .favorites: return sort.sorted(store.notebooks.filter(\.info.favorite))
        default: return sort.sorted(store.notebooks.filter { $0.info.folder == folder ?? "" })
        }
    }

    private var title: String {
        switch place {
        case .recents: return "Recents"
        case .favorites: return "Favorites"
        default: return folder.map(NotebookFolder.name) ?? "Notebooks"
        }
    }

    var body: some View {
        let folders = folders, notebooks = notebooks
        ScrollView {
            if place == .main, let location = store.location {
                Label(location.title, systemImage: location == .iCloud ? "icloud" : "ipad")
                    .appFont(.subheadline)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 28)
                    .padding(.top, 4)
            }
            if let folder {
                FolderBreadcrumb(path: folder, go: go)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 20)
                    .padding(.top, 4)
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
                    Text("Recent Folders")
                        .appFont(.subheadline, weight: .semibold)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 28)
                        .padding(.top, 18)
                }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 220, maximum: 320), spacing: 16)], alignment: .leading, spacing: 16) {
                    ForEach(folders) { folderCard($0) }
                }
                .padding(.horizontal, 28)
                .padding(.top, place == .main ? 2 : 16)
            }
            LazyVGrid(columns: NotebookCard.columns, alignment: .leading, spacing: 32) {
                ForEach(notebooks) { nb in
                    Button {
                        open(nb.url)
                    } label: {
                        NotebookCard(notebook: nb, detail: detail(nb), showsCreated: sort == .created)
                    }
                    .buttonStyle(.plain)
                    .draggable(nb.info.id)
                    .contextMenu { notebookMenu(nb) }
                }
            }
            .padding(28)
        }
        .navigationTitle(title)
        .barTitleFont(folder == nil ? .interface : .folders)
        .toolbar {
            if place == .main {
                ToolbarItem(placement: .primaryAction) {
                    Button { showingSettings = true } label: { Label("Settings", systemImage: "gearshape") }
                }
            }
            if place != .recents {
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Picker("Sort By", selection: $sort) {
                            ForEach(NotebookSort.allCases) { Text($0.name).tag($0) }
                        }
                    } label: {
                        Label("Sort", systemImage: "arrow.up.arrow.down")
                    }
                }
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
                                askFolder(for: nil)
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
        .onReceive(store.$notebooks) { list in
            // Launch argument for screenshots: the cover of the notebook with that title.
            if place == .main, coverTarget == nil, let title = UserDefaults.standard.string(forKey: "showCover") {
                coverTarget = list.first { $0.title == title }
            }
        }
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
        .disabled(busy)
        .overlay {
            if busy {
                ProgressView("Importing…")
                    .padding(24)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
        }
        .sheet(isPresented: $showingSettings) { SettingsSheet(screen: Self.settingsScreen) }
        .sheet(isPresented: $creating) {
            NewNotebookSheet { title, template, cover in
                if let url = store.create(title: title, template: template, cover: cover, folder: folder ?? "") { open(url) }
            }
        }
        .sheet(item: $coverTarget) { nb in
            CoverSheet(notebook: nb) { store.setCover($0, of: nb) }
        }
        .folderEditing($folderEdit, deleting: $deletedFolder)
        .alert("Rename Notebook", isPresented: Binding(get: { renameTarget != nil }, set: { if !$0 { renameTarget = nil } })) {
            TextField("Title", text: $renameText)
            Button("Cancel", role: .cancel) {}
            Button("Rename") {
                if let t = renameTarget { store.rename(t, to: renameText.trimmingCharacters(in: .whitespaces)) }
            }
        }
    }

    /// Launch arguments for screenshots.
    private static var settingsScreen: SettingsSheet.Screen? {
        let d = UserDefaults.standard
        return d.bool(forKey: "showIcons") ? .icon : d.string(forKey: "showSettings").flatMap(SettingsSheet.Screen.init)
    }

    /// Where it is, among notebooks from any folder.
    private func detail(_ nb: NotebookSummary) -> String? {
        guard isMixed, !nb.info.folder.isEmpty else { return nil }
        return "\(nb.info.folder) · \((sort == .created && place != .recents ? nb.info.createdDate : nb.info.modifiedDate).formatted(date: .abbreviated, time: .omitted))"
    }

    private func askFolder(for notebook: NotebookSummary?) {
        folderEdit = FolderEdit(parent: canAddFolder ? folder ?? "" : NotebookFolder.parent(folder ?? ""), notebook: notebook)
    }

    private func folderCard(_ f: NotebookFolder) -> some View {
        FolderCard(folder: f, showsParent: place == .main)
            .draggable(ListDrag.folder(f.path))
            .contextMenu { FolderMenu(store: store, folder: f) { folderEdit = $0 } delete: { deletedFolder = $0 } }
    }

    @ViewBuilder
    private func notebookMenu(_ nb: NotebookSummary) -> some View {
        Button {
            renameText = nb.title
            renameTarget = nb
        } label: {
            Label("Rename", systemImage: "pencil")
        }
        Button {
            coverTarget = nb
        } label: {
            Label("Cover…", systemImage: "book.closed")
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
                askFolder(for: nb)
            } label: {
                Label("New Folder…", systemImage: "folder.badge.plus")
            }
        } label: {
            Label("Move to Folder", systemImage: "folder")
        }
        Button(role: .destructive) {
            // Without asking: it can be recovered.
            store.delete([nb])
        } label: {
            Label("Delete", systemImage: "trash")
        }
    }
}

struct NotebookCard: View {
    static let columns = [GridItem(.adaptive(minimum: 170, maximum: 220), spacing: 28)]

    var notebook: NotebookSummary
    /// Under the title, instead of pages and date.
    var detail: String?
    /// Shows the creation date instead of the last change.
    var showsCreated = false

    private var date: Date { showsCreated ? notebook.info.createdDate : notebook.info.modifiedDate }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if notebook.showsCover, let image = notebook.thumbnail {
                Image(uiImage: image)
                    .resizable()
                    .aspectRatio(Covers.aspectRatio, contentMode: .fit)
                    .clipShape(CoverShape(size: 200))
                    .shadow(color: .black.opacity(0.25), radius: 5, y: 3)
            } else {
                Group {
                    if let image = notebook.thumbnail {
                        Image(uiImage: image).resizable()
                    } else {
                        TemplatePreview(template: notebook.info.pages.first?.template ?? .blank)
                    }
                }
                .aspectRatio((notebook.info.pages.first?.paper.width ?? 595) / (notebook.info.pages.first?.paper.height ?? 842), contentMode: .fit)
                .background(Color.white)
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .shadow(color: .black.opacity(0.15), radius: 4, y: 2)
            }
            HStack(spacing: 5) {
                Text(notebook.title)
                    .appFont(.headline)
                    .lineLimit(1)
                if notebook.info.favorite {
                    Image(systemName: "star.fill")
                        .font(.caption)
                        .foregroundStyle(.yellow)
                        .accessibilityLabel("Favorite")
                }
            }
            Text(detail ?? "\(notebook.info.pages.count) \(notebook.info.pages.count == 1 ? "page" : "pages") · \(date.formatted(date: .abbreviated, time: .shortened))")
                .appFont(.caption1)
                .foregroundStyle(.secondary)
        }
    }
}

/// Small drawing of a page template for cards and pickers.
struct TemplatePreview: View {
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

private struct NewNotebookSheet: View {
    var create: (String, PageTemplate, CoverDraft) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var template: PageTemplate = .lined
    @State private var cover = CoverDraft.next

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $title)
                Section("Cover") {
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
        return t.isEmpty ? "Untitled" : t
    }
}
