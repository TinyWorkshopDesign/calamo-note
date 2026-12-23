import Combine
import Foundation
import UIKit

/// Random id of this installation; names this device's log in every notebook.
enum DeviceIdentity {
    static let id: String = {
        let key = "notation.deviceID"
        if let id = UserDefaults.standard.string(forKey: key), !id.isEmpty { return id }
        var rng = SystemRandomNumberGenerator()
        let id = (0..<8).map { _ in String(format: "%02x", UInt8.random(in: 0...255, using: &rng)) }.joined()
        UserDefaults.standard.set(id, forKey: key)
        return id
    }()
}

enum StorageLocation: Equatable {
    case iCloud
    case local

    var title: String {
        switch self {
        case .iCloud: return "iCloud Drive"
        case .local:
            #if targetEnvironment(macCatalyst)
            return "On this Mac"
            #else
            return "On this iPad"
            #endif
        }
    }

    var symbol: String {
        switch self {
        case .iCloud: return "icloud"
        case .local:
            #if targetEnvironment(macCatalyst)
            return "desktopcomputer"
            #else
            return "ipad"
            #endif
        }
    }
}

struct NotebookSummary: Identifiable, Equatable {
    var url: URL
    var info: NotebookInfo
    /// Cover or first page as drawn, or nil until rendered.
    var thumbnail: UIImage?
    /// `thumbnail` is a cover.
    var showsCover = false
    var id: URL { url }
    var title: String { info.title.isEmpty ? "Untitled" : info.title }
}

/// Finds the notebooks folder (iCloud Drive container if available, else local
/// Documents), lists notebooks and creates, renames and deletes them.
/// Deleted ones stay in place, marked, until they expire.
@MainActor
final class NotebookStore: ObservableObject {
    static let iCloudContainer = "iCloud.design.tinyworkshop.notation"

    @Published private(set) var notebooks: [NotebookSummary] = []
    /// Those that can still be recovered, the last deleted first.
    @Published private(set) var deleted: [NotebookSummary] = []
    @Published private(set) var location: StorageLocation?
    @Published var lastError: String?

    private(set) var rootURL: URL?
    private var metadataQuery: NSMetadataQuery?
    private var rootPresenter: FolderPresenter?
    private var refreshScheduled = false
    /// Refreshes are numbered: one that ends after a newer one is dropped.
    private var lastRefresh = 0
    private var appliedRefresh = 0
    /// Rendered covers and first pages, keyed by package URL; reused while `Thumbnails.key` is unchanged.
    private var thumbnails: [URL: (key: String, image: UIImage, isCover: Bool)] = [:]

    func start() {
        guard location == nil else { return }
        Task.detached(priority: .userInitiated) {
            // May block while the container is set up: never on the main thread.
            let ubiquity = FileManager.default.url(forUbiquityContainerIdentifier: nil)
            await MainActor.run { self.configure(ubiquity: ubiquity) }
        }
    }

    private func configure(ubiquity: URL?) {
        let fm = FileManager.default
        // Debug: `-testLibrary <name>` keeps the user's notebooks out of tests.
        if let name = UserDefaults.standard.string(forKey: "testLibrary") {
            rootURL = fm.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("library-\(name)", isDirectory: true)
            location = .local
        } else if let ubiquity {
            rootURL = ubiquity.appendingPathComponent("Documents", isDirectory: true)
            location = .iCloud
        } else {
            rootURL = fm.urls(for: .documentDirectory, in: .userDomainMask)[0]
            location = .local
        }
        if let rootURL {
            try? fm.createDirectory(at: rootURL, withIntermediateDirectories: true)
            rootPresenter = FolderPresenter(url: rootURL) { [weak self] in self?.scheduleRefresh() }
        }
        if location == .iCloud { startMetadataQuery() }
        refresh()
    }

    /// iCloud: watch the container so notebooks from other devices are
    /// downloaded and appear in the list.
    private func startMetadataQuery() {
        let q = NSMetadataQuery()
        q.searchScopes = [NSMetadataQueryUbiquitousDocumentsScope]
        q.predicate = NSPredicate(format: "%K LIKE '*'", NSMetadataItemFSNameKey)
        let center = NotificationCenter.default
        for name in [Notification.Name.NSMetadataQueryDidFinishGathering, .NSMetadataQueryDidUpdate] {
            center.addObserver(forName: name, object: q, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.metadataChanged() }
            }
        }
        q.start()
        metadataQuery = q
    }

    private func metadataChanged() {
        guard let q = metadataQuery else { return }
        q.disableUpdates()
        for case let item as NSMetadataItem in q.results {
            guard let url = item.value(forAttribute: NSMetadataItemURLKey) as? URL else { continue }
            let status = item.value(forAttribute: NSMetadataUbiquitousItemDownloadingStatusKey) as? String
            if status != NSMetadataUbiquitousItemDownloadingStatusCurrent {
                try? FileManager.default.startDownloadingUbiquitousItem(at: url)
            }
        }
        q.enableUpdates()
        scheduleRefresh()
    }

    func scheduleRefresh() {
        guard !refreshScheduled else { return }
        refreshScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
            self?.refreshScheduled = false
            self?.refresh()
        }
    }

    func refresh() {
        guard let root = rootURL else { return }
        let ext = Core.packageExtension
        let cached = thumbnails
        lastRefresh += 1
        let number = lastRefresh
        Task.detached(priority: .userInitiated) {
            var found: [NotebookSummary] = []
            var rendered: [URL: (key: String, image: UIImage, isCover: Bool)] = [:]
            var entries: [String: FolderLibrary.Entry]?
            var error: NSError?
            NSFileCoordinator().coordinate(readingItemAt: root, options: [], error: &error) { url in
                entries = FolderLibrary.read(url)
                let items = (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil)) ?? []
                for item in items where item.pathExtension == ext {
                    let packageURL = root.appendingPathComponent(item.lastPathComponent, isDirectory: true)
                    // Read-only: this notebook instance never flushes.
                    guard let nb = try? CoreNotebook.open(at: item, device: Thumbnails.readerDevice) else { continue }
                    let info = nb.info
                    let key = Thumbnails.key(info)
                    if let ready = cached[packageURL], ready.key == key {
                        rendered[packageURL] = ready
                        found.append(NotebookSummary(url: packageURL, info: info, thumbnail: ready.image, showsCover: ready.isCover))
                    } else {
                        let (image, isCover, complete) = Thumbnails.shared.picture(nb, info: info, package: item)
                        if let image, complete { rendered[packageURL] = (key, image, isCover) }
                        found.append(NotebookSummary(url: packageURL, info: info, thumbnail: image, showsCover: isCover))
                    }
                }
            }
            found.sort { $0.info.modified > $1.info.modified }
            let result = found.filter { !$0.info.isDeleted }
            let deleted = found.filter(\.info.isDeleted).sorted { $0.info.deleted > $1.info.deleted }
            let images = rendered
            let folders = entries
            await MainActor.run {
                guard number > self.appliedRefresh else { return }
                self.appliedRefresh = number
                if let folders { self.library = folders }
                self.thumbnails = images
                self.deleted = deleted
                // Last: who waits for the notebooks finds the rest up to date.
                self.notebooks = result
                // Only from a complete reading of the folder.
                if error == nil { self.removeExpired() }
                if folders != nil { self.adoptOldFolders() }
            }
        }
    }

    // MARK: - Folders

    /// Folders are names in the notebooks' own logs; those listed when empty, colors
    /// and symbols are in the library beside them (see docs/file-format.md).
    @Published private var library: [String: FolderLibrary.Entry] = [:]
    /// Where empty folders were remembered before the library, on the device only.
    private static let oldFoldersKey = "notation.folders"

    /// Every folder, each followed by those inside it.
    var folders: [NotebookFolder] {
        let used = library.values.filter(\.listed).map(\.path) + notebooks.map(\.info.folder)
        return Set(used.flatMap(NotebookFolder.chain)).map { path in
            let entry = library[path]
            return NotebookFolder(path: path, color: entry?.color ?? "", symbol: entry?.symbol ?? "")
        }
        .sorted { a, b in
            let (x, y) = (a.path.split(separator: "/"), b.path.split(separator: "/"))
            for (i, j) in zip(x, y) where i != j {
                let order = String(i).localizedStandardCompare(String(j))
                return order == .orderedSame ? i < j : order == .orderedAscending
            }
            return x.count < y.count
        }
    }

    /// The folders right inside one ("" = at the top).
    func subfolders(of path: String) -> [NotebookFolder] { folders.filter { $0.parent == path } }

    /// The folders inside one, at any level.
    func descendants(of path: String) -> [NotebookFolder] { folders.filter { $0.path.hasPrefix(path + "/") } }

    /// The folder with this path, whatever the case.
    func folder(named path: String, except: String? = nil) -> NotebookFolder? {
        folders.first { $0.path != except && $0.path.localizedCaseInsensitiveCompare(path) == .orderedSame }
    }

    /// Adds an empty folder; returns the path of it, or of one that already has
    /// that name (nil if the name is empty).
    @discardableResult
    func addFolder(_ name: String, in parent: String = "", color: String = "", symbol: String = "") -> String? {
        let clean = NotebookFolder.clean(name)
        guard !clean.isEmpty else { return nil }
        let path = NotebookFolder.join(parent, clean)
        if let same = folder(named: path) { return same.path }
        changeLibrary(listing(path) + [.style(path, color: color, symbol: symbol)])
        noteUsed(folder: path)
        return path
    }

    /// Files notebooks in a folder ("" = none).
    func move(_ items: [NotebookSummary], to folder: String) {
        // Folders stay listed when the last notebook leaves.
        let involved = Set([folder] + items.map(\.info.folder)).subtracting([""])
        changeLibrary(involved.sorted().flatMap(listing))
        file(items, in: folder)
        noteUsed(folder: folder)
        refresh()
    }

    /// Changes a folder. Its new name or place moves what is inside; if another
    /// folder is there already, the two become one.
    func change(_ folder: NotebookFolder, name: String, parent: String, color: String, symbol: String) {
        let clean = NotebookFolder.clean(name)
        guard !clean.isEmpty else { return }
        let target = NotebookFolder.join(parent, clean)
        if target == folder.path {
            if (color, symbol) != (folder.color, folder.symbol) {
                changeLibrary(listing(folder.path) + [.style(folder.path, color: color, symbol: symbol)])
            }
            return
        }
        guard !target.hasPrefix(folder.path + "/") else { return }
        let old = [folder] + descendants(of: folder.path)
        let others = folders.filter { !folder.contains($0.path) }
        var changes: [FolderLibrary.Change] = []
        var moved: [String: String] = [:]
        for f in old {
            let suffix = String(f.path.dropFirst(folder.path.count))
            let wanted = (moved[folder.path] ?? target) + suffix
            let same = others.first { $0.path.localizedCaseInsensitiveCompare(wanted) == .orderedSame }
            let new = same?.path ?? wanted
            moved[f.path] = new
            if same == nil {
                let style = f == folder ? (color, symbol) : (f.color, f.symbol)
                changes += listing(new) + [.style(new, color: style.0, symbol: style.1)]
            }
            changes.append(.listed(f.path, false))
        }
        changeLibrary(changes)
        // Deleted notebooks can be in folders that went with them.
        foldersMoved.send(moved)
        setOpenedFolders(Dictionary(openedFolders.map { (moved[$0.key] ?? $0.key, $0.value) }, uniquingKeysWith: max))
        for (from, items) in Dictionary(grouping: notebooks + deleted, by: \.info.folder) where folder.contains(from) {
            file(items, in: moved[from] ?? (moved[folder.path] ?? target) + from.dropFirst(folder.path.count))
        }
        refresh()
    }

    /// Old and new paths of folders that were renamed or moved.
    let foldersMoved = PassthroughSubject<[String: String], Never>()

    /// Whether a folder can go inside another ("" = at the top).
    func canMove(_ folder: NotebookFolder, into parent: String) -> Bool {
        guard folder.parent != parent, !folder.contains(parent) else { return false }
        let levels = folders.filter { folder.contains($0.path) }.map { NotebookFolder.depth($0.path) }.max() ?? 1
        return NotebookFolder.depth(parent) + levels - NotebookFolder.depth(folder.path) + 1 <= NotebookFolder.maxDepth
    }

    /// Notebooks and folders (see `ListDrag`) dropped on a folder ("" = no folder).
    func drop(_ items: [String], into path: String) -> Bool {
        var accepted = false
        for dragged in items.compactMap(ListDrag.folder(in:)) {
            guard let f = folders.first(where: { $0.path == dragged }), canMove(f, into: path) else { continue }
            change(f, name: f.name, parent: path, color: f.color, symbol: f.symbol)
            accepted = true
        }
        let dropped = notebooks(in: items).filter { $0.info.folder != path }
        if !dropped.isEmpty { move(dropped, to: path) }
        return accepted || !dropped.isEmpty
    }

    /// The notebooks in a folder and in those inside it.
    func contents(of folder: NotebookFolder) -> [NotebookSummary] { notebooks.filter { folder.contains($0.info.folder) } }

    /// Removes a folder and those inside it; their notebooks go among the deleted
    /// ones and keep their folder, which comes back with them.
    func deleteFolder(_ folder: NotebookFolder) {
        let gone = [folder] + descendants(of: folder.path)
        for item in contents(of: folder) { edit(item) { $0.setDeleted(.now) } }
        changeLibrary(gone.map { .listed($0.path, false) } + (folder.parent.isEmpty ? [] : listing(folder.parent)))
        refresh()
    }

    private func file(_ items: [NotebookSummary], in folder: String) {
        for item in items where item.info.folder != folder { edit(item) { $0.setFolder(folder) } }
    }

    /// Changes that list a folder and those it is in, where they are not yet.
    private func listing(_ path: String) -> [FolderLibrary.Change] {
        NotebookFolder.chain(path).filter { library[$0]?.listed != true }.map { .listed($0, true) }
    }

    private func changeLibrary(_ changes: [FolderLibrary.Change]) {
        guard let root = rootURL, !changes.isEmpty else { return }
        do {
            try FolderLibrary.write(changes, in: root)
            if let entries = FolderLibrary.read(root) { library = entries }
            // What refreshes already running have read is older than this.
            appliedRefresh = lastRefresh
            scheduleRefresh()
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func adoptOldFolders() {
        guard let old = UserDefaults.standard.stringArray(forKey: Self.oldFoldersKey) else { return }
        changeLibrary(old.map(NotebookFolder.clean).filter { !$0.isEmpty }.flatMap(listing))
        UserDefaults.standard.removeObject(forKey: Self.oldFoldersKey)
    }

    // MARK: - Notebooks

    func create(title: String, template: PageTemplate = .lined, cover: CoverDraft = CoverDraft(), folder: String = "") -> URL? {
        guard let root = rootURL else { return nil }
        let id = UUID().uuidString
        let url = root.appendingPathComponent("\(id).\(Core.packageExtension)", isDirectory: true)
        var error: NSError?
        var created: URL?
        NSFileCoordinator().coordinate(writingItemAt: url, options: [], error: &error) { url in
            do {
                let nb = try CoreNotebook.create(at: url, device: DeviceIdentity.id, id: id, title: title, template: template)
                nb.setFolder(folder)
                nb.setCover(try Self.store(cover, in: url))
                try nb.flush()
                created = url
            } catch {
                self.lastError = error.localizedDescription
            }
        }
        if let error { lastError = error.localizedDescription }
        refresh()
        return created
    }

    /// New notebook made of the pages of a PDF, titled after the file.
    func importPDF(_ source: URL, folder: String = "") async -> URL? {
        guard let root = rootURL else { return nil }
        let device = DeviceIdentity.id
        do {
            let url = try await Task.detached(priority: .userInitiated) {
                try Self.makeNotebook(fromPDF: source, in: root, folder: folder, device: device)
            }.value
            refresh()
            return url
        } catch {
            lastError = error.localizedDescription
            return nil
        }
    }

    /// Builds the notebook in a temporary folder and moves it into `root` when it
    /// is complete, so that neither the list nor sync ever see half of it.
    nonisolated private static func makeNotebook(fromPDF source: URL, in root: URL, folder: String, device: String) throws -> URL {
        let fm = FileManager.default
        let id = UUID().uuidString
        let name = "\(id).\(Core.packageExtension)"
        let work = fm.temporaryDirectory.appendingPathComponent("import-\(id)", isDirectory: true)
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: work) }

        let draft = work.appendingPathComponent(name, isDirectory: true)
        let nb = try CoreNotebook.create(at: draft, device: device, id: id,
                                         title: source.deletingPathExtension().lastPathComponent, template: .blank)
        let blank = nb.info.pages.first?.id
        let imported = try PdfAssets.importPDF(from: source, into: draft)
        nb.insertDocumentPages(after: nil, asset: imported.path, sizes: imported.sizes)
        if let blank { nb.deletePage(blank) }
        nb.setFolder(folder)
        try nb.flush()

        let dest = root.appendingPathComponent(name, isDirectory: true)
        var coordinationError: NSError?
        var moved: Result<Void, Error> = .failure(CoreError(message: "Could not save the notebook."))
        NSFileCoordinator().coordinate(writingItemAt: dest, options: .forReplacing, error: &coordinationError) { url in
            moved = Result { try fm.moveItem(at: draft, to: url) }
        }
        if let coordinationError { throw coordinationError }
        try moved.get()
        return dest
    }

    func rename(_ notebook: NotebookSummary, to title: String) {
        edit(notebook) { $0.setTitle(title) }
        refresh()
    }

    func setCover(_ draft: CoverDraft, of notebook: NotebookSummary) {
        do {
            let cover = try Self.store(draft, in: notebook.url)
            edit(notebook) { $0.setCover(cover) }
        } catch {
            lastError = error.localizedDescription
        }
        refresh()
    }

    /// Copies the picture of a photo cover into the package. Like every asset it
    /// is never changed; an old one stays, another device may still show it.
    private static func store(_ draft: CoverDraft, in package: URL) throws -> CoverInfo {
        guard draft.cover.isPhoto, let photo = draft.photo else { return draft.cover }
        var cover = draft.cover
        let path = "\(PdfAssets.directory)/\(UUID().uuidString).jpg"
        let dest = package.appendingPathComponent(path)
        var coordinationError: NSError?
        var copied: Result<Void, Error> = .failure(CoreError(message: "Could not save the picture."))
        NSFileCoordinator().coordinate(writingItemAt: dest, options: .forReplacing, error: &coordinationError) { dest in
            copied = Result {
                try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
                try FileManager.default.copyItem(at: photo, to: dest)
            }
        }
        if let coordinationError { throw coordinationError }
        try copied.get()
        try? FileManager.default.removeItem(at: photo)
        cover.asset = path
        return cover
    }

    /// Changes a notebook that is not open. Done at once: opening it before the
    /// change is in the log would write two operations with the same clock.
    private func edit(_ notebook: NotebookSummary, _ change: (CoreNotebook) -> Void) {
        let logURL = notebook.url.appendingPathComponent("ops/\(DeviceIdentity.id).jsonl")
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: logURL, options: .forMerging, error: &error) { _ in
            do {
                let nb = try CoreNotebook.open(at: notebook.url, device: DeviceIdentity.id)
                change(nb)
                try nb.flush()
            } catch {
                self.lastError = error.localizedDescription
            }
        }
        if let error { lastError = error.localizedDescription }
    }

    // MARK: - Recents and favorites

    /// When notebooks were last opened on this device, by the name of their package.
    @Published private var opened = UserDefaults.standard.dictionary(forKey: openedKey) as? [String: Double] ?? [:]
    private static let openedKey = "notation.opened"
    private static let recentCount = 20
    /// The same for folders, by their path.
    @Published private var openedFolders = UserDefaults.standard.dictionary(forKey: openedFoldersKey) as? [String: Double] ?? [:]
    private static let openedFoldersKey = "notation.openedFolders"
    private static let recentFolderCount = 6

    func noteOpened(_ url: URL) {
        opened[url.lastPathComponent] = Date.now.timeIntervalSince1970
        let kept = opened.sorted { $0.value > $1.value }.prefix(2 * Self.recentCount)
        opened = Dictionary(uniqueKeysWithValues: kept.map { ($0.key, $0.value) })
        UserDefaults.standard.set(opened, forKey: Self.openedKey)
    }

    /// A folder was shown, made or given something.
    func noteUsed(folder path: String) {
        guard !path.isEmpty else { return }
        setOpenedFolders(openedFolders.merging([path: Date.now.timeIntervalSince1970]) { $1 })
    }

    private func setOpenedFolders(_ dates: [String: Double]) {
        let kept = dates.sorted { $0.value > $1.value }.prefix(4 * Self.recentFolderCount)
        openedFolders = Dictionary(uniqueKeysWithValues: kept.map { ($0.key, $0.value) })
        UserDefaults.standard.set(openedFolders, forKey: Self.openedFoldersKey)
    }

    private func lastUse(_ notebook: NotebookSummary) -> Double {
        max(opened[notebook.url.lastPathComponent] ?? 0, notebook.info.modifiedDate.timeIntervalSince1970)
    }

    /// The last opened on this device or changed on any, the latest first.
    var recents: [NotebookSummary] {
        notebooks.map { ($0, lastUse($0)) }.sorted { $0.1 > $1.1 }.prefix(Self.recentCount).map(\.0)
    }

    /// The folders last used, at any level, the latest first: by when they were
    /// shown or a notebook right inside was opened or changed. Then the others by name.
    var recentFolders: [NotebookFolder] {
        var used = openedFolders
        for nb in notebooks where !nb.info.folder.isEmpty { used[nb.info.folder] = max(used[nb.info.folder] ?? 0, lastUse(nb)) }
        // The order of equal ones is kept, but only the index guarantees it.
        return folders.enumerated().map { ($0.element, used[$0.element.path] ?? 0, $0.offset) }
            .sorted { ($1.1, $0.2) < ($0.1, $1.2) }.prefix(Self.recentFolderCount).map(\.0)
    }

    func setFavorite(_ items: [NotebookSummary], _ favorite: Bool) {
        for item in items where item.info.favorite != favorite { edit(item) { $0.setFavorite(favorite) } }
        refresh()
    }

    /// The notebooks among dragged items (see `ListDrag`).
    func notebooks(in items: [String]) -> [NotebookSummary] {
        let ids = Set(items.flatMap(ListDrag.notebooks(in:)))
        return notebooks.filter { ids.contains($0.info.id) }
    }

    // MARK: - Deleting

    /// Puts notebooks among the deleted ones.
    func delete(_ items: [NotebookSummary]) {
        // Their folders stay listed when the last notebook leaves.
        changeLibrary(Set(items.map(\.info.folder)).subtracting([""]).sorted().flatMap(listing))
        for item in items { edit(item) { $0.setDeleted(.now) } }
        refresh()
    }

    /// Takes them back, each in its folder, even if that was deleted.
    func recover(_ items: [NotebookSummary]) {
        changeLibrary(Set(items.map(\.info.folder)).subtracting([""]).sorted().flatMap(listing))
        for item in items { edit(item) { $0.setDeleted(nil) } }
        refresh()
    }

    /// Removes the packages, for good.
    func remove(_ items: [NotebookSummary]) {
        items.forEach(removePackage)
        refresh()
    }

    /// When this device first saw a notebook expired, by its id.
    private static let expiredKey = "notation.expired"
    private static let expiredWait: TimeInterval = 24 * 60 * 60

    /// Removes notebooks deleted long ago. It could have been recovered on another
    /// device while this one was off: a day passes from when it is first seen
    /// expired, for sync to tell, and every log must have been downloaded.
    private func removeExpired() {
        let now = Date.now
        let old = UserDefaults.standard.dictionary(forKey: Self.expiredKey) as? [String: Double] ?? [:]
        var seen: [String: Double] = [:]
        for nb in deleted where nb.info.expiryDate <= now {
            let first = old[nb.info.id] ?? now.timeIntervalSince1970
            // A date to come is from when the clock was wrong.
            seen[nb.info.id] = min(first, now.timeIntervalSince1970)
            guard now.timeIntervalSince1970 - first >= Self.expiredWait, Self.isDownloaded(nb.url),
                  let current = try? CoreNotebook.open(at: nb.url, device: Thumbnails.readerDevice).info,
                  current.isDeleted, current.expiryDate <= now else { continue }
            removePackage(nb)
        }
        if seen != old { UserDefaults.standard.set(seen, forKey: Self.expiredKey) }
    }

    /// Whether all the logs of a package are on this device in their last version.
    private static func isDownloaded(_ package: URL) -> Bool {
        let fm = FileManager.default
        guard let logs = try? fm.contentsOfDirectory(at: package.appendingPathComponent("ops"), includingPropertiesForKeys: nil) else { return false }
        guard fm.isUbiquitousItem(at: package) else { return true }
        return logs.allSatisfy { log in
            let status = try? log.resourceValues(forKeys: [.ubiquitousItemDownloadingStatusKey]).ubiquitousItemDownloadingStatus
            return log.pathExtension == "jsonl" && status == .current
        }
    }

    private func removePackage(_ notebook: NotebookSummary) {
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: notebook.url, options: .forDeleting, error: &error) { url in
            do { try FileManager.default.removeItem(at: url) } catch { self.lastError = error.localizedDescription }
        }
        if let error { lastError = error.localizedDescription }
        if !FileManager.default.fileExists(atPath: notebook.url.path) {
            for asset in Set(notebook.info.pages.compactMap(\.background?.asset)) {
                ScanReader.forget(asset: asset)
                DocumentIndex.forget(asset: asset)
            }
        }
        deleted.removeAll { $0.url == notebook.url }
    }
}

/// Calls `onChange` when anything inside a folder changes (other processes,
/// sync, the Files app).
final class FolderPresenter: NSObject, NSFilePresenter {
    let presentedItemURL: URL?
    let presentedItemOperationQueue = OperationQueue.main
    private let onChange: @MainActor () -> Void

    init(url: URL, onChange: @escaping @MainActor () -> Void) {
        presentedItemURL = url
        self.onChange = onChange
        super.init()
        NSFileCoordinator.addFilePresenter(self)
    }

    deinit { NSFileCoordinator.removeFilePresenter(self) }

    private func changed() {
        MainActor.assumeIsolated { onChange() }
    }

    func presentedItemDidChange() { changed() }
    func presentedSubitemDidChange(at url: URL) { changed() }
    func presentedSubitemDidAppear(at url: URL) { changed() }
    func accommodatePresentedSubitemDeletion(at url: URL, completionHandler: @escaping (Error?) -> Void) {
        changed()
        completionHandler(nil)
    }
}
