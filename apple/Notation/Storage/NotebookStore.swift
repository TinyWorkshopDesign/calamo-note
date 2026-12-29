import Combine
import Foundation
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// Random id of this installation; names this device's log in every notebook.
enum DeviceIdentity {
    static let id: String = {
        // Two programs can not share a log: the service of the Mac app has its own.
        let key = isService ? "notation.serviceID" : "notation.deviceID"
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
    /// Chosen by the user; its name, and whether it is in iCloud Drive.
    case folder(String, inCloud: Bool)

    /// Removing something there can remove it from other devices too.
    var isShared: Bool { self != .local }

    var title: String {
        switch self {
        case .iCloud: return "iCloud Drive"
        case .folder(let name, _): return name
        case .local:
            #if targetEnvironment(macCatalyst)
            return loc("On this Mac")
            #else
            return isPhone ? loc("On this iPhone") : loc("On this iPad")
            #endif
        }
    }

    var symbol: String {
        switch self {
        case .iCloud, .folder(_, inCloud: true): return "icloud"
        case .folder: return "folder"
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
    /// Of a secure notebook.
    var vault: String?
    /// Only what the list shows of it is known: it has no pages.
    var isLocked = false
    var id: URL { url }
    var isSecure: Bool { vault != nil }
    var title: String { info.title.isEmpty ? isLocked ? loc("Secure Notebook") : loc("Untitled") : info.title }

    /// The same once it is locked, with nothing of what is inside.
    var closed: NotebookSummary {
        var out = self
        out.isLocked = true
        out.info.pages = []
        if !showsCover || info.cover.isPhoto { (out.thumbnail, out.showsCover) = (nil, false) }
        return out
    }
}

/// Finds the notebooks folder (the one chosen by the user, else the iCloud Drive
/// container if available, else local Documents), lists notebooks and creates, renames and deletes them.
/// Deleted ones stay in place, marked, until they expire.
@MainActor
final class NotebookStore: ObservableObject {
    /// The one of the app, that can be started by Siri without a window.
    static let shared = NotebookStore()
    static let iCloudContainer = "iCloud.design.tinyworkshop.notation"

    /// Those that are not secure. What reads the contents of notebooks (search, assistants)
    /// goes through these, and never meets the others.
    @Published private(set) var notebooks: [NotebookSummary] = []
    /// Those that can still be recovered, the last deleted first; secure ones too.
    @Published private(set) var deleted: [NotebookSummary] = []
    /// Encrypted ones, while they are unlocked.
    @Published private(set) var secure: [NotebookSummary] = []
    /// Those that are locked.
    @Published private(set) var locked: [NotebookSummary] = []
    /// All that are in their folders, the secure ones with a padlock.
    var listed: [NotebookSummary] { notebooks + secure + locked }
    @Published private(set) var location: StorageLocation?
    @Published var lastError: String?

    /// Why a folder could not be used, or notebooks not be taken there. Shown by the
    /// settings, on top of which the alert for `lastError` can not appear.
    @Published var folderError: String?
    /// The notebooks of the present folder have been read.
    @Published private(set) var isLoaded = false
    /// Files dropped or opened are being added.
    @Published private(set) var isAdding = false
    /// The chosen folder, while it can not be reached.
    @Published private(set) var missingFolder: String?
    /// Notebooks being moved: how many are done, and of how many.
    @Published private(set) var moving: (done: Int, count: Int)?

    private(set) var rootURL: URL?
    /// The app's own folder, used unless another is chosen.
    private var ownRoot: URL?
    private var ownLocation = StorageLocation.local
    /// To the chosen folder.
    private(set) var access: LibraryFolder.Access?
    private var watch: Timer?
    /// `LibraryWatch.library` when the list was last read.
    private var watched = ""
    private var isLooking = false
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
            if UserDefaults.standard.string(forKey: "testLibrary") == nil {
                let old = URL.cachesDirectory.appendingPathComponent("document-text-1", isDirectory: true)
                do { try DocumentIndex.clearOldFiles(in: old) }
                catch { await MainActor.run { self.lastError = error.localizedDescription } }
            }
            // May block while the container is set up: never on the main thread.
            let ubiquity = FileManager.default.url(forUbiquityContainerIdentifier: nil)
            let chosen = LibraryFolder.saved, access = chosen?.open()
            await MainActor.run {
                self.findOwn(ubiquity: ubiquity)
                if let chosen { self.show(chosen, access) } else { self.show(self.ownRoot, self.ownLocation) }
                #if targetEnvironment(macCatalyst) || os(macOS)
                LibraryCopy.shared.start()
                #endif
            }
        }
    }

    private func findOwn(ubiquity: URL?) {
        let fm = FileManager.default
        // Debug: `-testLibrary <name>` keeps the user's notebooks out of tests.
        #if DEBUG
        if let name = UserDefaults.standard.string(forKey: "testLibrary"),
           !name.isEmpty, name.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }) {
            ownRoot = fm.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("library-\(name)", isDirectory: true)
        } else if let ubiquity {
            ownRoot = ubiquity.appendingPathComponent("Documents", isDirectory: true)
            ownLocation = .iCloud
        } else {
            ownRoot = fm.urls(for: .documentDirectory, in: .userDomainMask)[0]
        }
        #else
        if let ubiquity {
            ownRoot = ubiquity.appendingPathComponent("Documents", isDirectory: true)
            ownLocation = .iCloud
        } else {
            ownRoot = fm.urls(for: .documentDirectory, in: .userDomainMask)[0]
        }
        #endif
        if let ownRoot { try? fm.createDirectory(at: ownRoot, withIntermediateDirectories: true) }
    }

    /// The chosen folder; without access, that it is missing. Nothing is made in
    /// another place meanwhile, where it would not be found later.
    private func show(_ folder: LibraryFolder, _ access: LibraryFolder.Access?) {
        if let access {
            show(access.root, .folder(folder.name, inCloud: FileManager.default.isUbiquitousItem(at: access.root)), access)
        } else {
            show(nil, nil)
            missingFolder = folder.name
        }
        startWatch()
    }

    private func startWatch() {
        let timer = Timer.scheduledTimer(withTimeInterval: isService ? 30 : 5, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.look() } }
        // Together with what else wakes the computer.
        if isService { timer.tolerance = 15 }
        watch = timer
    }

    private func show(_ root: URL?, _ location: StorageLocation?, _ access: LibraryFolder.Access? = nil) {
        metadataQuery?.stop()
        (metadataQuery, rootPresenter) = (nil, nil)
        watch?.invalidate()
        (watch, watched, missingFolder) = (nil, "", nil)
        // What refreshes already running have read is of another place.
        appliedRefresh = lastRefresh
        if rootURL != nil { (notebooks, deleted, secure, locked, library, thumbnails) = ([], [], [], [], [:], [:]) }
        (rootURL, self.location, isLoaded) = (root, location, false)
        self.access = access
        guard let root else { return }
        if isService {
            // Not at every stroke written in the app: now and then, and before an answer.
            startWatch()
        } else {
            rootPresenter = FolderPresenter(url: root) { [weak self] in self?.scheduleRefresh() }
        }
        if location == .iCloud { startMetadataQuery() }
        refresh()
    }

    /// Whether something changed in the chosen folder, or it came back or went away.
    private func look() {
        guard !isLooking, moving == nil, isService || UIApplication.shared.applicationState != .background else { return }
        isLooking = true
        let root = rootURL, known = watched
        Task.detached(priority: .utility) {
            var back: LibraryFolder.Access?
            var now: String?
            if let root { now = LibraryFolder.isThere(root) ? LibraryWatch.library(root) : nil } else { back = LibraryFolder.saved?.open() }
            let (found, access) = (now, back)
            await MainActor.run {
                self.isLooking = false
                guard self.rootURL == root, self.moving == nil else { return }
                if root == nil {
                    if let access, let folder = LibraryFolder.saved { self.show(folder, access) }
                } else if found == nil {
                    if let folder = LibraryFolder.saved { self.show(folder, nil) }
                } else if found != known, self.watched == known {
                    self.refresh()
                }
            }
        }
    }

    /// Reads the notebooks again if something changed, and waits for them.
    func catchUp() async {
        guard let root = rootURL else { return }
        let now = await Task.detached { LibraryWatch.library(root) }.value
        guard rootURL == root, now != watched else { return }
        refresh()
        let number = lastRefresh
        for _ in 0..<200 where appliedRefresh < number { try? await Task.sleep(for: .milliseconds(50)) }
    }

    // MARK: - Choosing the folder

    /// A folder just picked, before it is used.
    struct Choice {
        fileprivate var folder: LibraryFolder
        fileprivate var access: LibraryFolder.Access
        var name: String { folder.name }
    }

    /// How many notebooks can be taken along, with those that can be recovered.
    var movable: Int { notebooks.count + deleted.count + secure.count + locked.count }

    /// Nil if it is the present one, or can not be used.
    func choice(_ picked: URL) async -> Choice? {
        do {
            let (folder, access) = try await Task.detached { try LibraryFolder.pick(picked) }.value
            func isSame(_ other: URL?) -> Bool { other?.resolvingSymlinksInPath().standardizedFileURL == access.root.resolvingSymlinksInPath().standardizedFileURL }
            if isSame(rootURL) { return nil }
            if isSame(ownRoot) {
                await useOwnFolder(takes: true)
                return nil
            }
            return Choice(folder: folder, access: access)
        } catch {
            folderError = loc("This folder can not be used: \(error.localizedDescription)")
            return nil
        }
    }

    /// `takes`: with the notebooks shown now. They are moved from the app's own
    /// folder, but only copied from a shared one, where other devices have them.
    func use(_ choice: Choice, takes: Bool) async {
        if takes { guard await take(to: choice.access.root) else { return } }
        choice.folder.save()
        show(choice.folder, choice.access)
        folderChanged()
    }

    func useOwnFolder(takes: Bool) async {
        guard let ownRoot, LibraryFolder.saved != nil else { return }
        if takes { guard await take(to: ownRoot) else { return } }
        LibraryFolder.forget()
        show(ownRoot, ownLocation)
        folderChanged()
    }

    private func folderChanged() {
        #if targetEnvironment(macCatalyst)
        SearchService.Signal.restart.send()
        #endif
    }

    private func take(to root: URL) async -> Bool {
        guard let from = rootURL, let location else {
            folderError = loc("They could not be reached.")
            return false
        }
        moving = (0, movable)
        let removes = location == ownLocation
        let outcome = await Task.detached(priority: .userInitiated) {
            LibraryTransfer.run(from: from, to: root, removes: removes) { done, count in
                Task { @MainActor in if self.moving != nil { self.moving = (done, count) } }
            }
        }.value
        moving = nil
        if let reason = outcome.reason {
            let n = outcome.failed.count
            folderError = n == 0 ? reason
                : n == 1 ? loc("A notebook stayed where it was, nothing is lost: \(reason)") : loc("\(n) notebooks stayed where they were, nothing is lost: \(reason)")
        }
        return outcome.copiedAll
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
        let isLocal = location == .local
        lastRefresh += 1
        let number = lastRefresh
        Task.detached(priority: .userInitiated) {
            var found: [NotebookSummary] = []
            var secure: [NotebookSummary] = [], locked: [NotebookSummary] = []
            /// Secure ones the list would not show as they are, once locked.
            var unlisted: [NotebookSummary] = []
            var rendered: [URL: (key: String, image: UIImage, isCover: Bool)] = [:]
            var entries: [String: FolderLibrary.Entry]?
            var error: NSError?
            // Before reading: what comes in meanwhile is seen the next time.
            let watched = LibraryWatch.library(root)
            var listingError: Error?
            var skippedPackage = false
            NSFileCoordinator().coordinate(readingItemAt: root, options: [], error: &error) { url in
                let items: [URL]
                do { items = try FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil) }
                catch { listingError = error; return }
                entries = FolderLibrary.read(url)
                for item in items where item.pathExtension == ext {
                    let packageURL = root.appendingPathComponent(item.lastPathComponent, isDirectory: true)
                    guard let identity = Core.identify(item) else { skippedPackage = true; continue }
                    let vault = identity.vault
                    // Read-only: this notebook instance never flushes.
                    guard let nb = try? CoreNotebook.openListed(at: item, device: Thumbnails.readerDevice) else {
                        skippedPackage = true
                        continue
                    }
                    let info = nb.info, isLocked = nb.isLocked
                    func add(_ summary: NotebookSummary) {
                        var summary = summary
                        (summary.vault, summary.isLocked) = (vault, isLocked)
                        if vault == nil || info.isDeleted { found.append(summary) } else if isLocked { locked.append(summary) } else { secure.append(summary) }
                        if vault != nil, !isLocked, nb.isListingOld { unlisted.append(summary) }
                    }
                    let key = Thumbnails.key(info)
                    if isService {
                        // Nobody looks at it.
                        add(NotebookSummary(url: packageURL, info: info))
                    } else if let ready = cached[packageURL], ready.key == key, vault == nil || ready.isCover {
                        rendered[packageURL] = ready
                        add(NotebookSummary(url: packageURL, info: info, thumbnail: ready.image, showsCover: ready.isCover))
                    } else {
                        let (image, isCover, complete) = Thumbnails.shared.picture(nb, info: info, package: item, allowFirstPage: vault == nil && !isLocked)
                        if let image, complete { rendered[packageURL] = (key, image, isCover) }
                        add(NotebookSummary(url: packageURL, info: info, thumbnail: image, showsCover: isCover))
                    }
                }
            }
            if let failure = listingError ?? error {
                await MainActor.run {
                    guard number > self.appliedRefresh else { return }
                    self.appliedRefresh = number
                    self.lastError = failure.localizedDescription
                }
                return
            }
            let complete = !skippedPackage
            // The app keeps the library in order, not its service.
            if !isService {
                for nb in found + secure + locked {
                    PackageConflicts.resolve(nb.url)
                    // The date of a locked one is only that of its files.
                    if isLocal, !nb.isLocked { Self.date(nb) }
                }
                for nb in found + secure where nb.isSecure && !nb.isLocked { Self.updateLock(nb.url) }
            }
            found.sort { $0.info.modified > $1.info.modified }
            let result = found.filter { !$0.info.isDeleted }
            let deleted = found.filter(\.info.isDeleted).sorted { $0.info.deleted > $1.info.deleted }
            let images = rendered
            let folders = entries
            let (unlocked, closed, old) = (secure, locked, unlisted)
            await MainActor.run {
                guard number > self.appliedRefresh else { return }
                self.appliedRefresh = number
                self.watched = watched
                if let folders { self.library = folders }
                self.thumbnails = images
                self.deleted = deleted
                (self.secure, self.locked) = (unlocked.sorted { $0.info.modified > $1.info.modified }, closed)
                self.updateSecureState()
                // Last: who waits for the notebooks finds the rest up to date.
                let removed = !Set(self.notebooks.map(\.url)).isSubset(of: Set(result.map(\.url)))
                self.notebooks = result
                if removed {
                    Task {
                        await DocumentIndex.shared.forgetMemory()
                        await HandwritingReader.shared.forgetMemory()
                        await HandwritingReader.shared.closeNotebook()
                    }
                }
                if complete, UserDefaults.standard.string(forKey: "testLibrary") == nil {
                    let visible = result + deleted.filter { !$0.isSecure }
                    Task.detached(priority: .utility) {
                        let ids = Set(visible.map { $0.info.id.replacingOccurrences(of: "/", with: "-") })
                        let assets = Set(visible.flatMap { $0.info.pages.compactMap { page in
                            page.background.map { (($0.asset as NSString).lastPathComponent as NSString).deletingPathExtension }
                        } })
                        do { try DocumentIndex.pruneRecognition(in: .cachesDirectory, notebooks: ids, assets: assets) }
                        catch { await MainActor.run { self.lastError = error.localizedDescription } }
                    }
                }
                SpotlightIndex.shared.update(result)
                self.isLoaded = true
                if isService { return }
                // Only from a complete reading of the folder.
                if complete { self.removeExpired() }
                if folders != nil { self.adoptOldFolders() }
                // An open one does it by itself.
                for nb in old where nb.url != self.openSession?.url { self.edit(nb) { $0.updateListing() } }
            }
        }
    }

    /// Gives a package the date its notebook was last changed: that of a folder does not
    /// follow the logs in it, and Finder and Files draw its icon again only when it changes.
    /// Never in a folder that is synced: a service takes the new date for a change made
    /// here, and may keep the old logs in place of those it is about to bring.
    nonisolated private static func date(_ notebook: NotebookSummary) {
        var url = notebook.url
        guard !FileManager.default.isUbiquitousItem(at: url),
              let old = try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate,
              notebook.info.modifiedDate.timeIntervalSince(old) > 1 else { return }
        var values = URLResourceValues()
        values.contentModificationDate = notebook.info.modifiedDate
        try? url.setResourceValues(values)
    }

    // MARK: - Folders

    /// Folders are names in the notebooks' own logs; those listed when empty, colors
    /// and symbols are in the library beside them (see docs/file-format.md).
    @Published private var library: [String: FolderLibrary.Entry] = [:]
    /// Where empty folders were remembered before the library, on the device only.
    private static let oldFoldersKey = "notation.folders"

    /// Every folder, each followed by those inside it.
    var folders: [NotebookFolder] {
        let used = library.values.filter(\.listed).map(\.path) + listed.map(\.info.folder)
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
        for (from, items) in Dictionary(grouping: listed + deleted, by: \.info.folder) where folder.contains(from) {
            file(items, in: moved[from] ?? (moved[folder.path] ?? target) + from.dropFirst(folder.path.count))
        }
        refresh()
    }

    /// Old and new paths of folders that were renamed or moved.
    let foldersMoved = PassthroughSubject<[String: String], Never>()

    /// Whether a folder can go inside another ("" = at the top).
    func canMove(_ folder: NotebookFolder, into parent: String) -> Bool {
        guard folder.parent != parent, !folder.contains(parent) else { return false }
        return NotebookFolder.depth(parent) + levels(of: folder) <= NotebookFolder.maxDepth
    }

    /// 1: no folder inside; 2: one level of them.
    private func levels(of folder: NotebookFolder) -> Int {
        (descendants(of: folder.path).map { NotebookFolder.depth($0.path) }.max() ?? NotebookFolder.depth(folder.path)) - NotebookFolder.depth(folder.path) + 1
    }

    /// Whether all of these can be inside `parent` afterwards, and some are not yet.
    func canMove(_ moved: [NotebookFolder], _ items: [NotebookSummary], into parent: String) -> Bool {
        let away = moved.filter { $0.parent != parent }
        return away.allSatisfy { canMove($0, into: parent) } && !moved.contains { $0.contains(parent) }
            && (!away.isEmpty || items.contains { $0.info.folder != parent })
    }

    /// Whether they can all go inside a new folder.
    func canGather(_ moved: [NotebookFolder]) -> Bool { moved.allSatisfy { levels(of: $0) < NotebookFolder.maxDepth } }

    /// Notebooks and folders (see `ListDrag`) dropped on a folder ("" = no folder).
    func drop(_ items: [String], into path: String) -> Bool {
        var accepted = false
        for f in folders(in: items) where canMove(f, into: path) {
            change(f, name: f.name, parent: path, color: f.color, symbol: f.symbol)
            accepted = true
        }
        let dropped = notebooks(in: items).filter { $0.info.folder != path }
        if !dropped.isEmpty { move(dropped, to: path) }
        return accepted || !dropped.isEmpty
    }

    /// The notebooks in a folder and in those inside it.
    func contents(of folder: NotebookFolder) -> [NotebookSummary] { listed.filter { folder.contains($0.info.folder) } }

    /// Removes folders and those inside them; their notebooks go among the deleted
    /// ones and keep their folder, which comes back with them.
    func deleteFolders(_ list: [NotebookFolder]) {
        let gone = list.flatMap { [$0] + descendants(of: $0.path) }
        for item in list.flatMap(contents(of:)) { edit(item) { $0.setDeleted(.now) } }
        let outside = Set(list.map(\.parent)).filter { parent in !parent.isEmpty && !list.contains { $0.contains(parent) } }
        changeLibrary(gone.map { .listed($0.path, false) } + outside.sorted().flatMap(listing))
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

    /// In a vault, if it is to be a secure one.
    func create(title: String, template: PageTemplate = .lined, cover: CoverDraft = CoverDraft(), folder: String = "", vault: String? = nil) -> URL? {
        guard let root = rootURL else { return nil }
        let id = UUID().uuidString
        let url = root.appendingPathComponent("\(id).\(Core.packageExtension)", isDirectory: true)
        var error: NSError?
        var created: URL?
        NSFileCoordinator().coordinate(writingItemAt: url, options: [], error: &error) { url in
            do {
                let nb = try CoreNotebook.create(at: url, device: DeviceIdentity.id, id: id, title: title, template: template, vault: vault)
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
    func importPDF(_ source: URL, folder: String = "", vault: String? = nil) async -> URL? {
        guard let root = rootURL else { return nil }
        let device = DeviceIdentity.id
        do {
            let url = try await Task.detached(priority: .userInitiated) {
                try Self.makeNotebook(fromPDF: source, in: root, folder: folder, device: device, vault: vault)
            }.value
            refresh()
            return url
        } catch {
            lastError = error.localizedDescription
            return nil
        }
    }

    // MARK: - Files from other apps

    /// Adds PDFs and notebooks dropped on a folder ("" = no folder).
    func take(_ providers: [NSItemProvider], into folder: String) -> Bool {
        guard rootURL != nil, moving == nil, !isAdding else { return false }
        isAdding = true
        FileDrop.load(providers) { loaded in
            Task {
                self.lastError = loaded.error
                _ = await self.add(loaded.files, to: folder)
                loaded.discard()
            }
        }
        return true
    }

    /// Makes notebooks of PDFs, and copies notebooks here; one that is here already is
    /// joined with the copy. `folder` nil: where they are, new ones in no folder.
    func add(_ files: [URL], to folder: String?) async -> [URL] {
        isAdding = true
        defer { isAdding = false }
        var added: [URL] = []
        for file in files {
            guard let root = rootURL else { break }
            if file.pathExtension.lowercased() == Core.packageExtension {
                let known = Dictionary((listed + deleted).map { ($0.info.id, $0.url) }, uniquingKeysWith: { a, _ in a })
                let device = DeviceIdentity.id
                do {
                    added.append(try await Task.detached(priority: .userInitiated) {
                        try Self.addNotebook(file, in: root, known: known, folder: folder, device: device)
                    }.value)
                } catch {
                    lastError = loc("“\(file.deletingPathExtension().lastPathComponent)” was not added: \(error.localizedDescription)")
                }
            } else if let url = await importPDF(file, folder: folder ?? "") {
                added.append(url)
            }
        }
        if !added.isEmpty { refresh() }
        return added
    }

    nonisolated private static func addNotebook(_ source: URL, in root: URL, known: [String: URL], folder: String?, device: String) throws -> URL {
        guard let id = Core.identify(source)?.id, UUID(uuidString: id) != nil else { throw CoreError(message: loc("It is not a readable notebook.")) }
        let dest = known[id] ?? root.appendingPathComponent("\(id).\(Core.packageExtension)", isDirectory: true)
        let isNew = !FileManager.default.fileExists(atPath: dest.path)
        var error: NSError?
        var result: Result<Void, Error> = .failure(CoreError(message: loc("It could not be read.")))
        NSFileCoordinator().coordinate(readingItemAt: source, options: [], writingItemAt: dest, options: .forMerging, error: &error) { source, dest in
            result = Result {
                if let why = Core.mergePackage(source, into: dest) { throw CoreError(message: why) }
                let nb = try CoreNotebook.openListed(at: dest, device: device)
                if let place = folder ?? (isNew ? "" : nil), nb.info.folder != place { nb.setFolder(place) }
                if nb.info.isDeleted { nb.setDeleted(nil) }
                try nb.flush()
            }
        }
        if let error { throw error }
        try result.get()
        return dest
    }

    nonisolated private static func info(of package: URL) -> NotebookInfo? {
        var error: NSError?
        var info: NotebookInfo?
        NSFileCoordinator().coordinate(readingItemAt: package, options: [], error: &error) { info = Core.summary(at: $0) }
        return info
    }

    /// The notebook of this library that a file is; nil: it is somewhere else.
    func own(_ file: URL) -> URL? {
        func path(_ url: URL) -> String { url.resolvingSymlinksInPath().standardizedFileURL.path }
        guard let root = rootURL, path(file.deletingLastPathComponent()) == path(root) else { return nil }
        // As the list has it, to be known as the same.
        return root.appendingPathComponent(file.lastPathComponent, isDirectory: true)
    }

    /// Title of a notebook somewhere else, and whether it is also here.
    func outside(_ file: URL) async -> (title: String, isKnown: Bool)? {
        if let id = await Task.detached(operation: { Core.identify(file) }).value, id.vault != nil {
            let title = await Task.detached { (try? CoreNotebook.openListed(at: file, device: Thumbnails.readerDevice))?.info.title }.value ?? ""
            return (title.isEmpty ? loc("Secure Notebook") : title, (listed + deleted).contains { $0.info.id == id.id })
        }
        guard let info = await Task.detached(operation: { Self.info(of: file) }).value else { return nil }
        return (info.title.isEmpty ? loc("Untitled") : info.title, (notebooks + deleted).contains { $0.info.id == info.id })
    }

    /// Builds the notebook in a temporary folder and moves it into `root` when it
    /// is complete, so that neither the list nor sync ever see half of it.
    nonisolated private static func makeNotebook(fromPDF source: URL, in root: URL, folder: String, device: String, vault: String?) throws -> URL {
        let fm = FileManager.default
        let id = UUID().uuidString
        let name = "\(id).\(Core.packageExtension)"
        let work = fm.temporaryDirectory.appendingPathComponent("import-\(id)", isDirectory: true)
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: work) }

        let draft = work.appendingPathComponent(name, isDirectory: true)
        let nb = try CoreNotebook.create(at: draft, device: device, id: id,
                                         title: source.deletingPathExtension().lastPathComponent, template: .blank, vault: vault)
        let blank = nb.info.pages.first?.id
        let imported = try PdfAssets.importPDF(from: source, into: draft)
        nb.insertDocumentPages(after: nil, asset: imported.path, sizes: imported.sizes)
        if let blank { nb.deletePage(blank) }
        nb.setFolder(folder)
        try nb.flush()

        let dest = root.appendingPathComponent(name, isDirectory: true)
        try Self.move(draft, to: dest)
        return dest
    }

    /// Puts a package that is complete in the library.
    nonisolated private static func move(_ draft: URL, to dest: URL) throws {
        var coordinationError: NSError?
        var moved: Result<Void, Error> = .failure(CoreError(message: loc("Could not save the notebook.")))
        NSFileCoordinator().coordinate(writingItemAt: dest, options: .forReplacing, error: &coordinationError) { url in
            moved = Result { try FileManager.default.moveItem(at: draft, to: url) }
        }
        if let coordinationError { throw coordinationError }
        try moved.get()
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
    static func store(_ draft: CoverDraft, in package: URL) throws -> CoverInfo {
        guard draft.cover.isPhoto, let photo = draft.photo else { return draft.cover }
        var cover = draft.cover
        let path = "\(PdfAssets.directory)/\(UUID().uuidString).jpg"
        let dest = package.appendingPathComponent(path)
        var coordinationError: NSError?
        var copied: Result<Void, Error> = .failure(CoreError(message: loc("Could not save the picture.")))
        NSFileCoordinator().coordinate(writingItemAt: dest, options: .forReplacing, error: &coordinationError) { _ in
            copied = Result { try PdfAssets.store(photo, as: path, in: package) }
        }
        if let coordinationError { throw coordinationError }
        try copied.get()
        try? FileManager.default.removeItem(at: photo)
        cover.asset = path
        return cover
    }

    /// The notebook on the screen: changes from elsewhere go through it.
    var openSession: NotebookSession?
    /// A notebook to be shown, by the window or, if it is closed, by the next one.
    @Published var asksToOpen: URL?

    /// Changes a notebook, open or not.
    func change(_ notebook: NotebookSummary, _ change: (CoreNotebook) throws -> Void) throws {
        if let session = openSession, session.url == notebook.url {
            session.textEditing?.finishText()
            // Also if it fails half way: what was done is there.
            defer {
                session.didEdit()
                session.onExternalChange?()
            }
            return try change(session.core)
        }
        var failure: Error?
        lastError = nil
        edit(notebook) { core in do { try change(core) } catch { failure = error } }
        refresh()
        if let failure { throw failure }
        if let why = lastError {
            lastError = nil
            throw CoreError(message: why)
        }
    }

    /// Changes a notebook that is not open; of one that is locked, what the list shows.
    /// Done at once: opening it before the change is in the log would write two operations
    /// with the same clock.
    private func edit(_ notebook: NotebookSummary, _ change: (CoreNotebook) -> Void) {
        let logURL = notebook.url.appendingPathComponent("ops/\(DeviceIdentity.id).jsonl")
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: logURL, options: .forMerging, error: &error) { _ in
            do {
                let nb = try CoreNotebook.openListed(at: notebook.url, device: DeviceIdentity.id)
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
        guard !path.isEmpty, !isService else { return }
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
        listed.map { ($0, lastUse($0)) }.sorted { $0.1 > $1.1 }.prefix(Self.recentCount).map(\.0)
    }

    /// The folders last used, at any level, the latest first: by when they were
    /// shown or a notebook right inside was opened or changed. Then the others by name.
    var recentFolders: [NotebookFolder] {
        var used = openedFolders
        for nb in listed where !nb.info.folder.isEmpty { used[nb.info.folder] = max(used[nb.info.folder] ?? 0, lastUse(nb)) }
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
        return listed.filter { ids.contains($0.info.id) }
    }

    /// The folders among dragged items. One that is inside another of them goes with it.
    func folders(in items: [String]) -> [NotebookFolder] {
        let paths = Set(items.flatMap(ListDrag.folders(in:)))
        guard !paths.isEmpty else { return [] }
        return folders.filter { f in paths.contains(f.path) && !NotebookFolder.chain(f.path).dropLast().contains(where: paths.contains) }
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
                  let current = try? CoreNotebook.openListed(at: nb.url, device: Thumbnails.readerDevice).info,
                  current.isDeleted, current.expiryDate <= now else { continue }
            removePackage(nb)
        }
        if seen != old { UserDefaults.standard.set(seen, forKey: Self.expiredKey) }
    }

    /// Whether all the logs of a package are on this device in their last version.
    private static func isDownloaded(_ package: URL) -> Bool {
        let fm = FileManager.default
        guard let logs = try? fm.contentsOfDirectory(at: package.appendingPathComponent("ops"), includingPropertiesForKeys: nil) else { return false }
        guard fm.isUbiquitousItem(at: package) else { return !logs.contains(where: LibraryWatch.isArriving) }
        func status(_ url: URL) -> URLUbiquitousItemDownloadingStatus? {
            var url = url
            url.removeAllCachedResourceValues()
            return try? url.resourceValues(forKeys: [.ubiquitousItemDownloadingStatusKey]).ubiquitousItemDownloadingStatus
        }
        // iCloud Drive takes a package for one document: only the whole has a status, unless
        // it does not know the type yet and keeps it as a folder.
        let whole = status(package)
        guard whole == nil || whole == .current else { return false }
        return logs.allSatisfy { log in log.pathExtension == "jsonl" && (status(log) ?? whole) == .current }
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
            }
            HandwritingReader.forget(notebook: notebook.info.id)
            Task { await DocumentIndex.shared.forgetMemory() }
        }
        deleted.removeAll { $0.url == notebook.url }
        secure.removeAll { $0.url == notebook.url }
        locked.removeAll { $0.url == notebook.url }
    }

    // MARK: - Secure notebooks

    /// A secure notebook is being opened or closed to others: what is running.
    @Published private(set) var securing = false
    /// A secure notebook, or their list, is on the screen.
    var showsSecure = false
    /// Locked while the app was not shown: what is open is still to be closed.
    private var closesWhenBack = false
    /// Sent when the notes lock, for what is open to be closed. An open notebook can still be saved.
    let locking = PassthroughSubject<Void, Never>()
    private lazy var leaving: LeavingWatch = {
        let watch = LeavingWatch()
        watch.isNeeded = { !Core.unlockedVaults.isEmpty }
        watch.isSeen = { [weak self] in self?.showsSecure == true && !Core.unlockedVaults.isEmpty }
        watch.lock = { [weak self] in self?.lock() }
        watch.returned = { [weak self] in
            guard let self, closesWhenBack else { return }
            closesWhenBack = false
            locking.send()
        }
        return watch
    }()

    enum SecureState {
        /// There is no password yet.
        case none
        case locked
        case unlocked
    }

    @Published private(set) var secureState = SecureState.none

    /// Every locked notebook, also those in Recently Deleted.
    private var closed: [NotebookSummary] { locked + deleted.filter(\.isLocked) }

    private func updateSecureState() {
        let state: SecureState = !Core.unlockedVaults.isEmpty ? .unlocked : closed.isEmpty && KnownVault.saved == nil ? .none : .locked
        if state != secureState { secureState = state }
    }

    /// Vault for new secure notebooks: devices set up apart can have made more than one.
    var vault: String? {
        let used = usedVaults
        return Core.unlockedVaults.max { (used[$0] ?? 0, $1) < (used[$1] ?? 0, $0) }
    }

    /// How many notebooks each vault has, locked or not.
    private var usedVaults: [String: Int] {
        Dictionary(grouping: (listed + deleted).compactMap(\.vault)) { $0 }.mapValues(\.count)
    }

    /// The vault kept on this device. Not one without notebooks when others have some: a
    /// password was chosen here before those of the other devices had arrived.
    private var knownVault: (id: String, lock: String)? {
        let used = usedVaults
        return KnownVault.saved.flatMap { used.isEmpty || used[$0.id] != nil ? $0 : nil }
    }

    /// Notebooks can be made secure without asking for the password: it is needed only to
    /// open them. Not before this device has been given it once.
    var canProtect: Bool { !Core.unlockedVaults.isEmpty || knownVault.map { Core.canProtect(lock: $0.lock) } ?? false }

    /// The first password, for notebooks to come.
    func setUpVault(password: String, biometric: Bool) async throws {
        _ = leaving
        let id = try await Task.detached(priority: .userInitiated) { try Core.createVault(password: password) }.value
        KnownVault.save(id)
        updateSecureState()
        if biometric {
            // The password works all the same.
            do { try BiometricKey.save(vault: id) } catch { lastError = loc("\(BiometricKey.name ?? loc("The key")) can not be used: \(error.localizedDescription)") }
        }
        refresh()
    }

    /// False: it is not the password of any of the locked notebooks, or of the one given.
    func unlock(_ notebook: NotebookSummary? = nil, password: String) async throws -> Bool {
        _ = leaving
        let vaults = Dictionary(grouping: closed.filter { notebook == nil || $0.vault == notebook?.vault }, by: \.vault).mapValues { $0.map(\.url) }
        // That of a notebook counts more: the password can have been changed elsewhere.
        let known = notebook == nil ? knownVault.flatMap { vaults[$0.id] == nil ? $0.lock : nil } : nil
        let isOpen = await Task.detached(priority: .userInitiated) {
            // One notebook of every vault, with its latest password.
            let doors = vaults.values.compactMap { $0.max { (Core.identify($0)?.revision ?? 0) < (Core.identify($1)?.revision ?? 0) } }
            // Every one is tried: they can have the same password.
            let opened = doors.filter { (try? Core.unlock($0, password: password)) != nil }.count
            return known.flatMap { try? Core.unlock(lock: $0, password: password) } != nil || opened > 0
        }.value
        if isOpen { unlocked() }
        return isOpen
    }

    /// Face ID or Touch ID can open the notebooks that are locked.
    var hasBiometricKey: Bool {
        guard let vault = BiometricKey.vault else { return false }
        return (knownVault?.id == vault || closed.contains { $0.vault == vault }) && BiometricKey.name != nil
    }

    /// The same for one of them.
    func hasBiometricKey(for notebook: NotebookSummary) -> Bool { notebook.vault == BiometricKey.vault && hasBiometricKey }

    /// Whether a notebook opens without asking.
    func isOpen(_ notebook: NotebookSummary) -> Bool { notebook.vault.map(Core.unlockedVaults.contains) ?? true }

    /// Forgets a password that no notebook has, for another to be chosen.
    func forgetUnusedVault() {
        guard closed.isEmpty, secure.isEmpty, !deleted.contains(where: \.isSecure) else { return }
        KnownVault.forget()
        BiometricKey.forget()
        Core.lockVaults()
        updateSecureState()
    }

    /// False if the question was cancelled.
    func unlockWithBiometrics() async throws -> Bool {
        guard !leaving.isAsking else { return false }
        leaving.isAsking = true
        defer { leaving.isAsking = false }
        guard try await Task.detached(priority: .userInitiated, operation: { try BiometricKey.unlock() }).value else { return false }
        unlocked()
        return true
    }

    private func unlocked() {
        if let id = vault {
            let used = usedVaults
            // One opened for a single notebook does not take the place of the one most are in.
            if knownVault.map({ $0.id == id || used[id] ?? 0 > used[$0.id] ?? 0 }) ?? true { KnownVault.save(id) }
            // The face or the finger opened a vault without notebooks: now it opens this one.
            if let old = BiometricKey.vault, old != id, used[id] != nil, used[old] == nil { try? BiometricKey.save(vault: id) }
        }
        updateSecureState()
        refresh()
    }

    /// The window of the Mac was closed, and the app stays. The notebook in it is closed too;
    /// one that can not be saved now is kept, and the next window shows it.
    func windowClosed() {
        if let open = openSession, open.close(locking: open.isSecure) { openSession = nil }
        showsSecure = false
        lockIfNotShown()
        // There is no screen left to close when the app is back.
        closesWhenBack = false
        refresh()
    }

    /// The lock does not stay open once nothing of it is on the screen.
    func lockIfNotShown() { if !showsSecure { lock() } }

    func lock() {
        guard !Core.unlockedVaults.isEmpty else { return }
        // Screens do not close while the app is not shown.
        if UIApplication.shared.applicationState == .background { closesWhenBack = true } else { locking.send() }
        Core.lockVaults()
        // What refreshes already running have read is not to be shown.
        appliedRefresh = lastRefresh
        for nb in secure + deleted where nb.isSecure { thumbnails[nb.url] = nil }
        locked += secure.map(\.closed)
        secure = []
        deleted = deleted.map { $0.isSecure ? $0.closed : $0 }
        PdfAssets.closeAll()
        Task { await HandwritingReader.shared.forgetMemory() }
        updateSecureState()
        refresh()
    }

    /// Checks the old password and sets the new one in every notebook that is unlocked.
    /// One that can not be reached now takes it when it is seen again.
    func changePassword(from old: String, to new: String) async throws {
        let packages = secure.map(\.url)
        try await Task.detached(priority: .userInitiated) {
            let vaults = Core.unlockedVaults.filter { Core.isPassword(old, ofVault: $0) }
            guard !vaults.isEmpty else { throw CoreError(message: loc("The current password is not right.")) }
            for vault in vaults { try Core.changePassword(ofVault: vault, to: new) }
            packages.forEach(Self.updateLock)
        }.value
        // The key kept for the face or the finger carries the password's lock with it.
        if let vault { KnownVault.save(vault) }
        if let vault = BiometricKey.vault, Core.unlockedVaults.contains(vault) { try BiometricKey.save(vault: vault) }
        refresh()
    }

    nonisolated private static func updateLock(_ package: URL) {
        guard Core.isLockOld(package) else { return }
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: package.appendingPathComponent("lock.json"), options: .forReplacing, error: &error) { _ in
            try? Core.updateLock(package)
        }
    }

    /// A notebook became secure: what the screens kept of it has to go.
    var onProtected: ((String) -> Void)?

    /// Encrypts notebooks with the password there is, without asking for it, or (`isSecure`
    /// false, once unlocked) takes the protection away. They stay in their folders. Each
    /// becomes a new one, checked before the old is removed; other devices see it the same way.
    func protect(_ items: [NotebookSummary], _ isSecure: Bool = true) async {
        guard let root = rootURL, !securing else { return }
        let how: Protection
        if !isSecure {
            how = .none
        } else if let vault {
            how = .vault(vault)
        } else if let known = knownVault, Core.canProtect(lock: known.lock) {
            how = .lock(known.lock, vault: known.id)
        } else {
            return
        }
        securing = true
        defer {
            securing = false
            lockIfNotShown()
        }
        for nb in items where nb.isSecure != isSecure {
            do {
                guard Self.isDownloaded(nb.url) else { throw CoreError(message: loc("“\(nb.title)” is still being downloaded. Try again in a moment.")) }
                let copy = try await Task.detached(priority: .userInitiated) { try Self.convert(nb, in: root, how) }.value
                guard LibraryWatch.logs(in: nb.url.appendingPathComponent("ops", isDirectory: true)) == copy.logs else {
                    // Something came in meanwhile, and it is not in the copy.
                    try? FileManager.default.removeItem(at: copy.url)
                    throw CoreError(message: loc("“\(nb.title)” was being changed by another device. Try again in a moment."))
                }
                removePackage(nb)
                if isSecure { onProtected?(nb.info.id) }
                notebooks.removeAll { $0.url == nb.url }
                // In its place at once, with the padlock or without.
                var new = isSecure ? nb.closed : nb
                (new.url, new.vault, new.isLocked) = (copy.url, how.vault, isSecure)
                new.info.id = copy.url.deletingPathExtension().lastPathComponent
                if isSecure { locked.append(new) } else { notebooks.append(new) }
            } catch {
                lastError = error.localizedDescription
                break
            }
        }
        refresh()
    }

    private enum Protection {
        case none
        /// Unlocked.
        case vault(String)
        /// The lock kept of a vault that is locked.
        case lock(String, vault: String)

        var vault: String? {
            switch self {
            case .none: return nil
            case .vault(let id), .lock(_, let id): return id
            }
        }
    }

    nonisolated private static func convert(_ nb: NotebookSummary, in root: URL, _ how: Protection) throws -> (url: URL, logs: String) {
        let fm = FileManager.default
        let id = UUID().uuidString, name = "\(id).\(Core.packageExtension)"
        let work = fm.temporaryDirectory.appendingPathComponent("convert-\(id)", isDirectory: true)
        try fm.createDirectory(at: work, withIntermediateDirectories: true)
        defer { try? fm.removeItem(at: work) }
        let draft = work.appendingPathComponent(name, isDirectory: true)
        var error: NSError?
        var result: Result<String, Error> = .failure(CoreError(message: loc("The notebook could not be read.")))
        // The read brings what is still in the cloud.
        NSFileCoordinator().coordinate(readingItemAt: nb.url, options: [], error: &error) { package in
            result = Result {
                let logs = LibraryWatch.logs(in: package.appendingPathComponent("ops", isDirectory: true))
                if case .lock(let lock, _) = how {
                    try Core.protect(package, into: draft, id: id, lock: lock)
                } else {
                    try Core.convert(package, into: draft, id: id, vault: how.vault)
                }
                return logs
            }
        }
        if let error { throw error }
        let logs = try result.get()
        let dest = root.appendingPathComponent(name, isDirectory: true)
        try move(draft, to: dest)
        return (dest, logs)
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
