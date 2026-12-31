import SwiftUI

/// Pictures a folder can have. The names are those of the file format.
enum FolderSymbol: String, CaseIterable, Identifiable {
    case book, school, science, math, language, history, music, art, work, home, travel, idea, heart, star, code, sport, health, food, money, archive
    case calendar, tasks, clock, flag, bookmark, camera, film, computer, mail, chat, mountains, sun, weather, nature, location, car, coffee, gift, tools, chart, motocross
    case homeAssistant, wifi, bolt, gear, key, shield, network, phone, headphones, games, people, pets, shopping, tag, documents, drawing, bell, moon, flame, bike
    var id: String { rawValue }

    var name: String {
        switch self {
        case .homeAssistant: return loc("Home Assistant")
        case .wifi: return loc("Wi-Fi")
        case .bolt: return loc("Energy")
        case .gear: return loc("Settings")
        case .key: return loc("Key")
        case .shield: return loc("Shield")
        case .network: return loc("Network")
        case .phone: return loc("Phone")
        case .headphones: return loc("Headphones")
        case .games: return loc("Games")
        case .people: return loc("People")
        case .pets: return loc("Pets")
        case .shopping: return loc("Shopping")
        case .tag: return loc("Tag")
        case .documents: return loc("Documents")
        case .drawing: return loc("Drawing")
        case .bell: return loc("Bell")
        case .moon: return loc("Moon")
        case .flame: return loc("Fire")
        case .bike: return loc("Bicycle")
        case .book: return loc("Book")
        case .school: return loc("School")
        case .science: return loc("Science")
        case .math: return loc("Math")
        case .language: return loc("Language")
        case .history: return loc("History")
        case .music: return loc("Music")
        case .art: return loc("Art")
        case .work: return loc("Work")
        case .home: return loc("Home")
        case .travel: return loc("Travel")
        case .idea: return loc("Idea")
        case .heart: return loc("Heart")
        case .star: return loc("Star")
        case .code: return loc("Code")
        case .sport: return loc("Sport")
        case .health: return loc("Health")
        case .food: return loc("Food")
        case .money: return loc("Money")
        case .archive: return loc("Archive")
        case .calendar: return loc("Calendar")
        case .tasks: return loc("Tasks")
        case .clock: return loc("Time")
        case .flag: return loc("Flag")
        case .bookmark: return loc("Bookmark")
        case .camera: return loc("Photography")
        case .film: return loc("Cinema")
        case .computer: return loc("Computer")
        case .mail: return loc("Mail")
        case .chat: return loc("Messages")
        case .mountains: return loc("Mountains")
        case .sun: return loc("Sun")
        case .weather: return loc("Weather")
        case .nature: return loc("Nature")
        case .location: return loc("Location")
        case .car: return loc("Car")
        case .coffee: return loc("Coffee")
        case .gift: return loc("Gift")
        case .tools: return loc("Tools")
        case .chart: return loc("Statistics")
        case .motocross: return loc("Motocross")
        }
    }

    var image: Image {
        switch self {
        case .motocross: return Image("Motocross")
        case .homeAssistant: return Image("GlyphHomeAssistant")
        case .wifi: return Image(systemName: "wifi")
        case .bolt: return Image(systemName: "bolt.fill")
        case .gear: return Image(systemName: "gearshape.fill")
        case .key: return Image(systemName: "key.fill")
        case .shield: return Image(systemName: "shield.fill")
        case .network: return Image(systemName: "network")
        case .phone: return Image(systemName: "iphone")
        case .headphones: return Image(systemName: "headphones")
        case .games: return Image(systemName: "gamecontroller.fill")
        case .people: return Image(systemName: "person.2.fill")
        case .pets: return Image(systemName: "pawprint.fill")
        case .shopping: return Image(systemName: "cart.fill")
        case .tag: return Image(systemName: "tag.fill")
        case .documents: return Image(systemName: "doc.fill")
        case .drawing: return Image(systemName: "pencil")
        case .bell: return Image(systemName: "bell.fill")
        case .moon: return Image(systemName: "moon.fill")
        case .flame: return Image(systemName: "flame.fill")
        case .bike: return Image(systemName: "bicycle")
        case .book: return Image(systemName: "book.fill")
        case .school: return Image(systemName: "graduationcap.fill")
        case .science: return Image(systemName: "atom")
        case .math: return Image(systemName: "function")
        case .language: return Image(systemName: "character.bubble.fill")
        case .history: return Image(systemName: "building.columns.fill")
        case .music: return Image(systemName: "music.note")
        case .art: return Image(systemName: "paintpalette.fill")
        case .work: return Image(systemName: "briefcase.fill")
        case .home: return Image(systemName: "house.fill")
        case .travel: return Image(systemName: "airplane")
        case .idea: return Image(systemName: "lightbulb.fill")
        case .heart: return Image(systemName: "heart.fill")
        case .star: return Image(systemName: "star.fill")
        case .code: return Image(systemName: "chevron.left.forwardslash.chevron.right")
        case .sport: return Image(systemName: "figure.run")
        case .health: return Image(systemName: "cross.fill")
        case .food: return Image(systemName: "fork.knife")
        case .money: return Image(systemName: "creditcard.fill")
        case .archive: return Image(systemName: "archivebox.fill")
        case .calendar: return Image(systemName: "calendar")
        case .tasks: return Image(systemName: "checkmark.circle.fill")
        case .clock: return Image(systemName: "clock.fill")
        case .flag: return Image(systemName: "flag.fill")
        case .bookmark: return Image(systemName: "bookmark.fill")
        case .camera: return Image(systemName: "camera.fill")
        case .film: return Image(systemName: "film.fill")
        case .computer: return Image(systemName: "desktopcomputer")
        case .mail: return Image(systemName: "envelope.fill")
        case .chat: return Image(systemName: "bubble.left.fill")
        case .mountains: return Image(systemName: "mountain.2.fill")
        case .sun: return Image(systemName: "sun.max.fill")
        case .weather: return Image(systemName: "cloud.fill")
        case .nature: return Image(systemName: "leaf.fill")
        case .location: return Image(systemName: "mappin.circle.fill")
        case .car: return Image(systemName: "car.fill")
        case .coffee: return Image(systemName: "cup.and.saucer.fill")
        case .gift: return Image(systemName: "gift.fill")
        case .tools: return Image(systemName: "hammer.fill")
        case .chart: return Image(systemName: "chart.bar.fill")
        }
    }
}

enum FolderColor {
    /// The first is the app's own color.
    static let all: [(hex: String, name: String)] = [
        ("", loc("Default")), ("#c0392b", loc("Red")), ("#d9772b", loc("Orange")), ("#c79a1e", loc("Yellow")), ("#2f8f5b", loc("Green")),
        ("#2a8c99", loc("Teal")), ("#4a55c0", loc("Indigo")), ("#8547a8", loc("Purple")), ("#d0608f", loc("Pink")), ("#8a6242", loc("Brown")), ("#66707a", loc("Gray")),
    ]

    static func rgb(_ hex: String) -> UInt32? {
        guard hex.count == 7, hex.hasPrefix("#") else { return nil }
        return UInt32(hex.dropFirst(), radix: 16)
    }

    static func ink(_ hex: String, palette: Palette) -> Color {
        Palette.contrast(0xFFFFFF, rgb(hex) ?? palette.accent) >= 3.5 ? .white : Color(rgb: 0x15181F)
    }

    static func color(_ hex: String) -> Color {
        guard let value = rgb(hex) else { return .accentColor }
        return Color(rgb: value)
    }
}

/// How a folder is drawn.
enum FolderState {
    case empty, full
    /// Shown now, or about to take what is dragged over it.
    case open
    case selected
}

/// A folder in its color, with its symbol on it.
struct FolderIcon: View {
    /// Height in the list.
    static let listed: CGFloat = 36

    var color: String
    var symbol: String
    /// Height of the folder.
    var size: CGFloat
    var state = FolderState.empty

    @Environment(\.palette) private var palette

    var body: some View {
        let side = size * 1.25
        let tint = FolderColor.color(color)
        let ink = FolderColor.ink(color, palette: palette)
        let open = state == .open
        ZStack {
            Image("GlyphFolderBack").resizable()
                .foregroundStyle(tint.mix(with: .black, by: 0.32))
            if state == .full {
                Image("GlyphFolderRear").resizable().foregroundStyle(Color(rgb: 0xD7C6A5))
                Image("GlyphFolderPaper").resizable().foregroundStyle(Color(rgb: 0xFFFAF0))
            }
            Image(open ? "GlyphFolderLip" : "GlyphFolderFront").resizable()
                .foregroundStyle(LinearGradient(
                    colors: [tint.mix(with: .white, by: 0.20), tint, tint.mix(with: .black, by: 0.13)],
                    startPoint: UnitPoint(x: 0.5, y: open ? 0.42 : 0.33), endPoint: .bottom))
            if let mark = state == .selected ? Image(systemName: "checkmark") : FolderSymbol(rawValue: symbol)?.image {
                mark.resizable().scaledToFit().fontWeight(.semibold)
                    .foregroundStyle(ink)
                    .frame(width: side * 0.42, height: side * (open ? 0.27 : 0.31))
                    .offset(x: open ? side * 0.04 : 0, y: side * (open ? 0.135 : 0.094))
            }
        }
        .frame(width: side, height: side)
        .frame(width: side, height: size)
        .accessibilityHidden(true)
    }
}

struct FolderCard: View {
    @EnvironmentObject private var store: NotebookStore
    var folder: NotebookFolder
    /// Says which folder it is in, if any.
    var showsParent = false
    /// nil when not selecting.
    var isSelected: Bool?
    var select: () -> Void = {}
    @State private var targeted = false

    var body: some View {
        Group {
            if let isSelected {
                Button(action: select) { card }.accessibilityAddTraits(isSelected ? .isSelected : [])
            } else {
                NavigationLink(value: ListRoute.folder(folder.path)) { card }
            }
        }
        .buttonStyle(.plain)
        .listDrop(isTargeted: $targeted, items: { store.drop($0, into: folder.path) }, files: { store.take($0, into: folder.path) })
    }

    private var card: some View {
        let tint = FolderColor.color(folder.color)
        let shape = RoundedRectangle(cornerRadius: 16, style: .continuous)
        return HStack(spacing: 12) {
            FolderIcon(color: folder.color, symbol: folder.symbol, size: FolderIcon.listed,
                       state: isSelected == true ? .selected : targeted ? .open : isEmpty ? .empty : .full)
            VStack(alignment: .leading, spacing: 2) {
                Text(folder.name).appFont(.headline, for: .folders).lineLimit(1)
                Text(contents).appFont(.caption1).foregroundStyle(.primary.opacity(0.68)).lineLimit(1)
            }
            Spacer(minLength: 0)
            if let isSelected {
                Image(systemName: isSelected ? "checkmark.circle.fill" : "circle")
                    .font(.title2)
                    .foregroundStyle(isSelected ? AnyShapeStyle(.tint) : AnyShapeStyle(.tertiary))
            }
        }
        .padding(14)
        .background(tint.opacity(targeted ? 0.19 : 0.085), in: shape)
        .overlay(shape.strokeBorder(targeted ? tint : isSelected == true ? .accentColor : tint.opacity(0.18),
                                    lineWidth: targeted || isSelected == true ? 2.5 : 0.75))
        .contentShape(Rectangle())
    }

    private var isEmpty: Bool { store.subfolders(of: folder.path).isEmpty && !store.listed.contains { folder.contains($0.info.folder) } }

    private var contents: String {
        let count = store.listed.reduce(0) { $0 + (folder.contains($1.info.folder) ? 1 : 0) }
        let inside = store.subfolders(of: folder.path).count
        if count == 0 && inside == 0 && (!showsParent || folder.parent.isEmpty) { return loc("Empty Folder") }
        let notebooks = count == 1 ? loc("1 notebook") : loc("\(count) notebooks")
        if showsParent, !folder.parent.isEmpty { return "\(folder.parent) · \(notebooks)" }
        return inside == 0 ? notebooks : "\(inside == 1 ? loc("1 folder") : loc("\(inside) folders")) · \(notebooks)"
    }
}

/// Where the shown folder is: each step goes there, and takes what is dropped on it.
struct FolderBreadcrumb: View {
    @EnvironmentObject private var store: NotebookStore
    var path: String
    var go: (String) -> Void

    var body: some View {
        HStack(spacing: 6) {
            step("", name: loc("Notebooks"))
            ForEach(NotebookFolder.chain(path), id: \.self) { p in
                Image(systemName: "chevron.right").font(.caption2).foregroundStyle(.tertiary)
                if p == path {
                    Text(NotebookFolder.name(p)).lineLimit(1).foregroundStyle(.secondary)
                } else {
                    step(p, name: NotebookFolder.name(p))
                }
            }
        }
        .appFont(.subheadline, for: .folders)
    }

    private func step(_ p: String, name: String) -> some View {
        BreadcrumbStep(name: name) { go(p) } drop: { store.drop($0, into: p) } dropFiles: { store.take($0, into: p) }
    }
}

private struct BreadcrumbStep: View {
    var name: String
    var go: () -> Void
    var drop: ([String]) -> Bool
    var dropFiles: ([NSItemProvider]) -> Bool
    @State private var targeted = false

    var body: some View {
        Button(name, action: go)
            .buttonStyle(.borderless)
            .lineLimit(1)
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(Color.accentColor.opacity(targeted ? 0.25 : 0), in: Capsule())
            .contentShape(Capsule())
            .listDrop(isTargeted: $targeted, items: drop, files: dropFiles)
    }
}

/// Folders as menu items, those with others inside as submenus.
struct FolderMenuItems: View {
    var store: NotebookStore
    /// Not offered: where the item already is.
    var current: String
    /// Folders can not go everywhere.
    var isAllowed: (String) -> Bool = { _ in true }
    var choose: (String) -> Void

    var body: some View {
        ForEach(store.subfolders(of: "")) { f in
            let inside = store.descendants(of: f.path)
            if inside.isEmpty {
                item(f, title: f.name)
            } else {
                Menu {
                    item(f, title: f.name)
                    Divider()
                    ForEach(inside) { item($0, title: String($0.path.dropFirst(f.path.count + 1))) }
                } label: {
                    label(f, title: f.name)
                }
            }
        }
    }

    private func item(_ f: NotebookFolder, title: String) -> some View {
        Button { choose(f.path) } label: { label(f, title: title) }
            .disabled(f.path == current || !isAllowed(f.path))
    }

    private func label(_ f: NotebookFolder, title: String) -> some View {
        Label { Text(title) } icon: { FolderSymbol(rawValue: f.symbol)?.image ?? Image(systemName: "folder") }
    }
}

/// Menu of a folder, in the list and in the sidebar.
struct FolderMenu: View {
    var store: NotebookStore
    var folder: NotebookFolder
    var edit: (FolderEdit) -> Void
    /// Asks before deleting.
    var delete: (NotebookFolder) -> Void

    var body: some View {
        Button {
            edit(FolderEdit(folder: folder))
        } label: {
            Label("Edit Folder…", systemImage: "pencil")
        }
        if NotebookFolder.depth(folder.path) < NotebookFolder.maxDepth {
            Button {
                edit(FolderEdit(parent: folder.path))
            } label: {
                Label("New Folder Inside…", systemImage: "folder.badge.plus")
            }
        }
        let places = store.subfolders(of: "").filter { store.canMove(folder, into: $0.path) }
        if !places.isEmpty || !folder.parent.isEmpty {
            Menu {
                ForEach(places) { p in
                    Button(p.name) { _ = store.drop([ListDrag.folder(folder.path)], into: p.path) }
                }
                if !folder.parent.isEmpty {
                    Button("No Folder") { _ = store.drop([ListDrag.folder(folder.path)], into: "") }
                }
            } label: {
                Label("Move to Folder", systemImage: "folder")
            }
        }
        Button(role: .destructive) {
            delete(folder)
        } label: {
            Label("Delete Folder", systemImage: "trash")
        }
    }
}

extension View {
    /// The sheet and the question that `FolderMenu` needs.
    func folderEditing(_ edit: Binding<FolderEdit?>, deleting: Binding<FolderDeletion?>) -> some View {
        modifier(FolderEditing(edit: edit, deleting: deleting))
    }
}

/// Folders about to be deleted, with the notebooks that were selected together.
struct FolderDeletion {
    var folders: [NotebookFolder]
    var notebooks: [NotebookSummary] = []
}

private struct FolderEditing: ViewModifier {
    @EnvironmentObject private var store: NotebookStore
    @Binding var edit: FolderEdit?
    @Binding var deleting: FolderDeletion?

    func body(content: Content) -> some View {
        content
            .sheet(item: $edit) { FolderSheet(edit: $0) }
            .confirmationDialog(title, isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), titleVisibility: .visible) {
                Button(isOne ? "Delete Folder" : "Delete", role: .destructive) {
                    guard let d = deleting else { return }
                    store.deleteFolders(d.folders)
                    if !d.notebooks.isEmpty { store.delete(d.notebooks) }
                }
            } message: {
                if let d = deleting { Text(message(d)) }
            }
    }

    private var isOne: Bool { deleting.map { $0.folders.count == 1 && $0.notebooks.isEmpty } ?? true }

    private var title: String {
        guard let d = deleting else { return "" }
        if isOne { return loc("Delete the folder \"\(d.folders[0].name)\"?") }
        return d.notebooks.isEmpty ? loc("Delete \(d.folders.count) folders?") : loc("Delete the \(d.folders.count + d.notebooks.count) selected items?")
    }

    /// What happens to what is inside.
    private func message(_ d: FolderDeletion) -> String {
        let count = d.folders.reduce(d.notebooks.count) { $0 + store.contents(of: $1).count }
        let inside = d.folders.allSatisfy { store.subfolders(of: $0.path).isEmpty } ? "" : loc("The folders inside are deleted too.") + " "
        if isOne {
            return inside + (count == 0 ? loc("There are no notebooks in it.")
                : count == 1 ? loc("Its notebook goes to Recently Deleted for 30 days. Recovering it brings the folder back.")
                : loc("Its \(count) notebooks go to Recently Deleted for 30 days. Recovering them brings the folder back."))
        }
        return inside + (count == 0 ? loc("There are no notebooks in them.")
            : count == 1 ? loc("One notebook goes to Recently Deleted for 30 days. Recovering it brings its folder back.")
            : loc("\(count) notebooks go to Recently Deleted for 30 days. Recovering them brings their folders back."))
    }
}

/// What the folder sheet is for.
struct FolderEdit: Identifiable {
    let id = UUID()
    /// nil: a new one.
    var folder: NotebookFolder?
    /// Where a new one is proposed.
    var parent = ""
    /// Go into the new folder (see `ListDrag`).
    var items: [String] = []
    /// It has to be at the top, to have others inside.
    var staysAtTop = false
}

/// Makes a folder, or changes its name, place, color and symbol.
struct FolderSheet: View {
    @EnvironmentObject private var store: NotebookStore
    @Environment(\.dismiss) private var dismiss
    @Environment(\.palette) private var palette
    var edit: FolderEdit
    @State private var name: String
    @State private var parent: String
    @State private var color: String
    @State private var symbol: String
    @FocusState private var naming: Bool

    init(edit: FolderEdit) {
        self.edit = edit
        _name = State(initialValue: edit.folder?.name ?? "")
        _parent = State(initialValue: edit.folder?.parent ?? edit.parent)
        _color = State(initialValue: edit.folder?.color ?? "")
        _symbol = State(initialValue: edit.folder?.symbol ?? "")
    }

    /// A folder with others inside stays at the top.
    private var places: [NotebookFolder] {
        if edit.staysAtTop { return [] }
        if let f = edit.folder, !store.subfolders(of: f.path).isEmpty { return [] }
        return store.subfolders(of: "").filter { $0.path != edit.folder?.path }
    }

    private var target: String { NotebookFolder.join(parent, NotebookFolder.clean(name)) }
    /// Another folder that already has this name in this place.
    private var existing: NotebookFolder? { store.folder(named: target, except: edit.folder?.path) }

    var body: some View {
        NavigationStack {
            ThemedForm {
                Section {
                    HStack(spacing: 18) {
                        FolderIcon(color: color, symbol: symbol, size: 64)
                        TextField("Name", text: $name)
                            .appFont(.title3, for: .folders)
                            .focused($naming)
                            .submitLabel(.done)
                            .onSubmit(save)
                    }
                    .padding(.vertical, 6)
                    if !places.isEmpty {
                        Picker("Inside", selection: $parent) {
                            Text("No Folder").tag("")
                            ForEach(places) { Text($0.name).tag($0.path) }
                        }
                    }
                } footer: {
                    if let existing, !name.isEmpty {
                        Text(edit.folder == nil ? "\"\(existing.name)\" already exists." : "\"\(existing.name)\" already exists: the two will become one.")
                    }
                }
                Section("Color") {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 40), spacing: 8)], spacing: 8) {
                        ForEach(FolderColor.all, id: \.hex) { c in
                            Button { color = c.hex } label: {
                                Circle()
                                    .fill(FolderColor.color(c.hex))
                                    .frame(width: 30, height: 30)
                                    .padding(4)
                                    .overlay(Circle().strokeBorder(.primary, lineWidth: color == c.hex ? 2 : 0))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(c.name)
                            .accessibilityAddTraits(color == c.hex ? .isSelected : [])
                        }
                    }
                    .padding(.vertical, 4)
                }
                Section("Symbol") {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 48), spacing: 8)], spacing: 8) {
                        symbolButton("", image: Image(systemName: "folder"))
                        ForEach(FolderSymbol.allCases) { symbolButton($0.rawValue, image: $0.image) }
                    }
                    .padding(.vertical, 4)
                }
            }
            .navigationTitle(edit.folder == nil ? "New Folder" : "Folder")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(edit.folder == nil ? "Create" : "Done", action: save)
                        .disabled(NotebookFolder.clean(name).isEmpty)
                }
            }
            .onAppear { naming = edit.folder == nil }
        }
    }

    private func symbolButton(_ value: String, image: Image) -> some View {
        let selected = symbol == value
        return Button { symbol = value } label: {
            image
                .font(.system(size: 19))
                .frame(width: 42, height: 42)
                .foregroundStyle(selected ? FolderColor.ink(color, palette: palette) : .primary)
                .background(selected ? FolderColor.color(color) : Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
        }
        .buttonStyle(.plain)
        .help(value.isEmpty ? loc("No symbol") : FolderSymbol(rawValue: value)?.name ?? value)
        .accessibilityLabel(value.isEmpty ? loc("No symbol") : FolderSymbol(rawValue: value)?.name ?? value)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private func save() {
        guard !NotebookFolder.clean(name).isEmpty else { return }
        dismiss()
        if let folder = edit.folder {
            store.change(folder, name: name, parent: parent, color: color, symbol: symbol)
        } else {
            let path = store.addFolder(name, in: parent, color: color, symbol: symbol)
            if let path, !edit.items.isEmpty { _ = store.drop(edit.items, into: path) }
        }
    }
}
