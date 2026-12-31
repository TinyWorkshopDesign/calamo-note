import SwiftUI

/// The places of the library. Notebooks and folders can be dropped on them.
struct LibrarySidebar: View {
    @EnvironmentObject private var store: NotebookStore
    /// What is shown beside it.
    var current: ListRoute
    var go: (ListRoute) -> Void

    /// Paths of the folders shown without those inside, one per line.
    @AppStorage("notation.sidebar.closed") private var closedPaths = ""
    @State private var folderEdit: FolderEdit?
    @State private var deletedFolders: FolderDeletion?
    /// Dropped to be made secure.
    @State private var toProtect: [NotebookSummary] = []

    @State private var icon = AppIconChoice.nib

    /// In a list that has the field: the secure notes and the deleted ones are not searched.
    private func search() {
        if current == .secure || current == .deleted { go(.main) } else { go(current) }
        // Once it is shown.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) { AppActions.shared.library.send(.find) }
    }

    private var closed: Set<String> { Set(closedPaths.split(separator: "\n").map(String.init)) }

    var body: some View {
        // Computed once: the store builds the list every time.
        let folders = store.folders, closed = closed
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 12) {
                    Image(icon.rawValue + "Preview").resizable().frame(width: 36, height: 36)
                        .clipShape(RoundedRectangle(cornerRadius: 8.5, style: .continuous))
                    Text(verbatim: "Calamo Note").themeTitle(.headline)
                }
                .padding(.leading, 6)
                .padding(.bottom, 14)
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
                row(.main, loc("Notebooks"), icon: "books.vertical", count: store.listed.count, dropFiles: { store.take($0, into: "") }) { store.drop($0, into: "") }
                SidebarRow(name: loc("Search"), glyph: "GlyphSearch", isCurrent: false, action: search)
                row(.recents, loc("Recents"), icon: "clock")
                row(.favorites, loc("Favorites"), icon: "star", count: store.listed.filter(\.info.favorite).count) { items in
                    let dropped = store.notebooks(in: items)
                    store.setFavorite(dropped, true)
                    return !dropped.isEmpty
                }
                HStack {
                    Text("Folders").appFont(.footnote, weight: .semibold).foregroundStyle(.secondary)
                    Spacer()
                    Button { folderEdit = FolderEdit() } label: {
                        Image(systemName: "plus").font(.footnote.weight(.semibold)).frame(width: 32, height: 32).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .foregroundStyle(.tint)
                    .accessibilityLabel("New Folder")
                    .disabled(store.location == nil)
                }
                .padding(.leading, 12)
                .padding(.trailing, 4)
                .padding(.top, 14)
                ForEach(folders.filter { f in !closed.contains { f.path.hasPrefix($0 + "/") } }) { f in
                    folderRow(f, hasInside: folders.contains { $0.parent == f.path }, isClosed: closed.contains(f.path))
                }
                row(.secure, loc("Secure Notes"), icon: store.secureState == .unlocked ? "lock.open" : "lock", count: store.secure.count + store.locked.count) { items in
                    toProtect = store.notebooks(in: items).filter { !$0.isSecure }
                    return !toProtect.isEmpty
                }
                .padding(.top, 18)
                row(.deleted, loc("Recently Deleted"), icon: "trash", count: store.deleted.count, drop: delete)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
        }
        .themedScreen(\.rail)
        .onAppear { icon = .current }
        .onReceive(NotificationCenter.default.publisher(for: AppIconChoice.changed)) { _ in icon = .current }
        .navigationTitle("Library")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
        .folderEditing($folderEdit, deleting: $deletedFolders)
        .protecting($toProtect)
    }

    private func row(_ place: ListRoute, _ name: String, icon: String, count: Int = 0,
                     dropFiles: (([NSItemProvider]) -> Bool)? = nil, drop: (([String]) -> Bool)? = nil) -> some View {
        SidebarRow(name: name, icon: Image(systemName: icon), count: count, isCurrent: current == place, drop: drop, dropFiles: dropFiles) { go(place) }
    }

    private func folderRow(_ f: NotebookFolder, hasInside: Bool, isClosed: Bool) -> some View {
        let count = store.contents(of: f).count, isCurrent = current == .folder(f.path)
        // Those with a symbol of their own are known by it.
        return SidebarRow(name: f.name, icon: FolderSymbol(rawValue: f.symbol)?.image, folder: isCurrent ? .open : (hasInside || count > 0) ? .full : .empty, folderColor: f.color,
                   count: count, isCurrent: isCurrent, role: .folders,
                   level: NotebookFolder.depth(f.path) - 1, isClosed: hasInside ? isClosed : nil,
                   toggle: { setClosed(f.path, !isClosed) }, drop: { store.drop($0, into: f.path) },
                   dropFiles: { store.take($0, into: f.path) }) { go(.folder(f.path)) }
            .draggable(ListDrag.folder(f.path))
            .contextMenu { FolderMenu(store: store, folder: f) { folderEdit = $0 } delete: { deletedFolders = FolderDeletion(folders: [$0]) } }
    }

    private func setClosed(_ path: String, _ isClosed: Bool) {
        var paths = closed
        if isClosed { paths.insert(path) } else { paths.remove(path) }
        withAnimation(.snappy(duration: 0.2)) { closedPaths = paths.sorted().joined(separator: "\n") }
    }

    /// Notebooks go at once, they can be recovered; with folders it asks.
    private func delete(_ items: [String]) -> Bool {
        let dropped = store.notebooks(in: items)
        let folders = store.folders(in: items)
        if !folders.isEmpty { deletedFolders = FolderDeletion(folders: folders, notebooks: dropped) } else if !dropped.isEmpty { store.delete(dropped) }
        return !dropped.isEmpty || !folders.isEmpty
    }
}

private struct SidebarRow: View {
    var name: String
    /// Of the system; nil: a folder.
    var icon: Image?
    var glyph: String?
    var folder = FolderState.empty
    var folderColor = ""
    var count = 0
    var isCurrent: Bool
    var role = AppFonts.Role.interface
    /// How deep inside other folders.
    var level = 0
    /// Whether what is inside is hidden; nil if there is nothing.
    var isClosed: Bool?
    var toggle: () -> Void = {}
    /// nil: nothing can be dropped here.
    var drop: (([String]) -> Bool)?
    /// The same for files from other apps.
    var dropFiles: (([NSItemProvider]) -> Bool)?
    var action: () -> Void
    @State private var targeted = false
    @Environment(\.palette) private var palette

    var body: some View {
        if let drop {
            content
                .listDrop(isTargeted: $targeted, items: drop, files: dropFiles)
                .task(id: targeted) {
                    // Held over a closed folder, a drag opens it.
                    guard targeted, isClosed == true, (try? await Task.sleep(for: .seconds(0.7))) != nil else { return }
                    toggle()
                }
        } else {
            content
        }
    }

    private var content: some View {
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 10) {
                    Group {
                        if let icon {
                            icon.font(.system(size: 17))
                        } else if let glyph {
                            Image(glyph).resizable().frame(width: 22, height: 22)
                        } else {
                            FolderIcon(color: folderColor, symbol: "", size: 17.6, state: targeted ? .open : folder)
                        }
                    }
                        .foregroundStyle(FolderColor.color(folderColor))
                        .frame(width: 26)
                    Text(name).appFont(.body, weight: isCurrent ? .semibold : .regular, for: role).lineLimit(1).foregroundStyle(isCurrent ? .theme(\.accent) : .theme(\.ink))
                    Spacer(minLength: 4)
                    if count > 0 { Text("\(count)").appFont(.subheadline, digits: true).foregroundStyle(.secondary) }
                }
                .padding(.leading, 10 + CGFloat(level) * 24)
                .padding(.trailing, isClosed == nil ? 12 : 0)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(isCurrent ? .isSelected : [])
            if let isClosed {
                Button(action: toggle) {
                    Image(systemName: "chevron.right")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .rotationEffect(.degrees(isClosed ? 0 : 90))
                        .frame(width: 36, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isClosed ? "Show folders inside" : "Hide folders inside")
            }
        }
        .background(targeted ? Color.accentColor.opacity(0.25) : isCurrent ? Color(rgb: palette.selection) : .clear, in: RoundedRectangle(cornerRadius: 12))
        .hoverEffect(.highlight)
    }
}
