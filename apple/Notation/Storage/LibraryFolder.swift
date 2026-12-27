import Foundation

/// The folder the user chose for the notebooks, instead of the app's own: one that
/// a sync service keeps the same on several devices. Remembered with a bookmark,
/// which lets the app back in after it was closed.
struct LibraryFolder {
    /// Opens the way to the folder that was picked.
    private var bookmark: Data
    /// The library is in this folder inside the one picked; empty: in that one.
    private var inside: String
    var name: String
    private var use: Use

    enum Use {
        /// The notebooks shown.
        case library
        /// Where they are kept too (`LibraryCopy`).
        case copy
    }

    /// Made inside a folder that has other things in it.
    static let ownName = "Notation"

    // MARK: - Choosing

    /// Finds where the library goes in a folder just picked, and makes it if needed.
    /// It can take a while: not on the main thread.
    static func pick(_ picked: URL, for use: Use = .library) throws -> (LibraryFolder, Access) {
        let isScoped = picked.startAccessingSecurityScopedResource()
        // Closes the access again if something fails.
        let access = Access(picked: picked, root: picked, isScoped: isScoped)
        let bookmark = try picked.bookmarkData(options: making, includingResourceValuesForKeys: nil, relativeTo: nil)
        let folder = LibraryFolder(bookmark: bookmark, inside: try inside(picked), name: displayName(picked), use: use)
        access.root = folder.root(in: picked)
        try FileManager.default.createDirectory(at: access.root, withIntermediateDirectories: true)
        return (folder, access)
    }

    private func root(in picked: URL) -> URL { inside.isEmpty ? picked : picked.appendingPathComponent(inside, isDirectory: true) }

    /// A folder with notebooks, an empty one, or one with the app's name is taken as
    /// it is; so the same folder can be picked on another device, or the one around it.
    private static func inside(_ picked: URL) throws -> String {
        var listing: Result<[URL], Error>?
        var error: NSError?
        // What is in a folder in the cloud may not be known here yet: this asks for it.
        NSFileCoordinator().coordinate(readingItemAt: picked, options: [], error: &error) { url in
            listing = Result { try FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil, options: .skipsHiddenFiles) }
        }
        if let error { throw error }
        guard let items = try listing?.get() else { throw CocoaError(.fileReadUnknown) }
        let isLibrary = items.isEmpty || picked.lastPathComponent == ownName
            || items.contains { $0.pathExtension == Core.packageExtension || $0.lastPathComponent == "library" }
        return isLibrary ? "" : ownName
    }

    private static func displayName(_ url: URL) -> String {
        (try? url.resourceValues(forKeys: [.localizedNameKey]).localizedName) ?? url.lastPathComponent
    }

    // MARK: - Remembering

    /// Tests with a library of their own have a choice of their own too.
    private static func key(_ use: Use) -> String {
        (use == .copy ? "notation.libraryCopy" : "notation.library") + (UserDefaults.standard.string(forKey: "testLibrary").map { ".test-\($0)" } ?? "")
    }

    static var saved: LibraryFolder? { saved(.library) }

    static func saved(_ use: Use) -> LibraryFolder? {
        guard let d = UserDefaults.standard.dictionary(forKey: key(use)), let bookmark = d["bookmark"] as? Data else { return nil }
        return LibraryFolder(bookmark: bookmark, inside: d["inside"] as? String ?? "", name: d["name"] as? String ?? "", use: use)
    }

    private init(bookmark: Data, inside: String, name: String, use: Use) {
        (self.bookmark, self.inside, self.name, self.use) = (bookmark, inside, name, use)
    }

    func save() { UserDefaults.standard.set(["bookmark": bookmark, "inside": inside, "name": name] as [String: Any], forKey: Self.key(use)) }
    static func forget(_ use: Use = .library) { UserDefaults.standard.removeObject(forKey: key(use)) }
    func isSame(as other: LibraryFolder) -> Bool { bookmark == other.bookmark && inside == other.inside }

    #if targetEnvironment(macCatalyst) || os(macOS)
    private static let making: URL.BookmarkCreationOptions = .withSecurityScope
    private static let resolving: URL.BookmarkResolutionOptions = .withSecurityScope
    #else
    private static let making: URL.BookmarkCreationOptions = .minimalBookmark
    private static let resolving: URL.BookmarkResolutionOptions = []
    #endif

    // MARK: - Access

    /// Open access to the folder; it closes with the last reference.
    final class Access {
        fileprivate(set) var root: URL
        private let picked: URL
        private let isScoped: Bool

        fileprivate init(picked: URL, root: URL, isScoped: Bool) { (self.picked, self.root, self.isScoped) = (picked, root, isScoped) }
        deinit { if isScoped { picked.stopAccessingSecurityScopedResource() } }
    }

    /// Nil if the folder can not be reached now. It can take a while: not on the main thread.
    func open() -> Access? {
        var isStale = false
        guard let picked = try? URL(resolvingBookmarkData: bookmark, options: Self.resolving, relativeTo: nil, bookmarkDataIsStale: &isStale) else { return nil }
        let isScoped = picked.startAccessingSecurityScopedResource()
        let access = Access(picked: picked, root: root(in: picked), isScoped: isScoped)
        guard Self.isThere(access.root) else { return nil }
        if isStale, let new = try? picked.bookmarkData(options: Self.making, includingResourceValuesForKeys: nil, relativeTo: nil) {
            LibraryFolder(bookmark: new, inside: inside, name: Self.displayName(picked), use: use).save()
        }
        return access
    }

    static func isThere(_ root: URL) -> Bool {
        var isFolder: ObjCBool = false
        return FileManager.default.fileExists(atPath: root.path, isDirectory: &isFolder) && isFolder.boolValue
            && (try? FileManager.default.contentsOfDirectory(atPath: root.path)) != nil
    }
}

/// Sees changes made by a sync service, which not all tell the system: compares
/// names and sizes of the logs now and then. Logs only grow.
enum LibraryWatch {
    /// The logs in a folder. Those still to be downloaded are asked for.
    static func logs(in ops: URL, except device: String? = nil) -> String {
        let fm = FileManager.default
        let keys: [URLResourceKey] = [.fileSizeKey, .ubiquitousItemDownloadingStatusKey]
        let items = (try? fm.contentsOfDirectory(at: ops, includingPropertiesForKeys: keys, options: [])) ?? []
        return items.compactMap { item -> String? in
            guard !isArriving(item), item.deletingPathExtension().lastPathComponent != device else { return nil }
            let values = try? item.resourceValues(forKeys: Set(keys))
            let status = values?.ubiquitousItemDownloadingStatus
            if let status, status != .current { try? fm.startDownloadingUbiquitousItem(at: item) }
            return "\(item.lastPathComponent):\(values?.fileSize ?? 0):\(status?.rawValue ?? "")"
        }
        .sorted().joined(separator: " ")
    }

    /// What Syncthing is still receiving: it gets its own name when it is complete.
    static func isArriving(_ file: URL) -> Bool {
        let name = file.lastPathComponent
        return name.hasSuffix(".tmp") && (name.hasPrefix(".syncthing.") || name.hasPrefix("~syncthing~"))
    }

    /// What a package can not be opened without. Files come in any order: these can be
    /// the last. The lock has the same size with another password.
    private static func needed(in package: URL) -> String {
        ["manifest.json", "lock.json"].compactMap { name in
            let values = try? package.appendingPathComponent(name).resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey])
            return values?.fileSize.map { "\(name):\($0):\(values?.contentModificationDate?.timeIntervalSince1970 ?? 0)" }
        }
        .joined(separator: " ")
    }

    static func library(_ root: URL) -> String {
        let items = (try? FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? []
        let notebooks = items.filter { $0.pathExtension == Core.packageExtension }
            .map { "\($0.lastPathComponent) \(logs(in: $0.appendingPathComponent("ops", isDirectory: true))) \(needed(in: $0))" }
        return (notebooks.sorted() + [logs(in: root.appendingPathComponent("library", isDirectory: true))]).joined(separator: "\n")
    }
}

/// Notebooks from one library to another.
enum LibraryTransfer {
    struct Outcome {
        var done = 0
        var copiedAll = false
        /// Of those that stayed where they were.
        var failed: [String] = []
        var reason: String?
    }

    /// Each notebook is copied, joined with the same one if it is there, and checked;
    /// `removes`: only then it is removed from where it was.
    static func run(from: URL, to: URL, removes: Bool, progress: @escaping (Int, Int) -> Void) -> Outcome {
        let fm = FileManager.default
        var out = Outcome()
        func fail(_ item: URL, _ why: String) {
            out.failed.append(item.lastPathComponent)
            out.reason = why
        }
        let items: [URL]
        do {
            items = try fm.contentsOfDirectory(at: from, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)
                .filter { $0.pathExtension == Core.packageExtension }
        } catch {
            out.reason = error.localizedDescription
            return out
        }
        guard let known = FolderLibrary.read(to), let source = FolderLibrary.read(from) else {
            out.reason = loc("They could not be reached.")
            return out
        }
        for (i, item) in items.enumerated() {
            progress(i, items.count)
            let dest = to.appendingPathComponent(item.lastPathComponent, isDirectory: true)
            var error: NSError?
            var why: String? = loc("They could not be reached.")
            // The read brings what is still in the cloud.
            NSFileCoordinator().coordinate(readingItemAt: item, options: [], writingItemAt: dest, options: .forMerging, error: &error) { item, dest in
                why = Core.mergePackage(item, into: dest)
            }
            if let why = error?.localizedDescription ?? why {
                fail(item, why)
                continue
            }
            out.done += 1
        }
        guard out.failed.isEmpty else { return out }
        progress(items.count, items.count)
        // The folders that are not there yet, with their looks.
        var changes: [FolderLibrary.Change] = []
        for entry in source.values.sorted(by: { $0.path < $1.path }) where entry.listed && known[entry.path]?.listed != true {
            changes.append(.listed(entry.path, true))
            if !entry.color.isEmpty || !entry.symbol.isEmpty { changes.append(.style(entry.path, color: entry.color, symbol: entry.symbol)) }
        }
        do { try FolderLibrary.write(changes, in: to) } catch { out.reason = out.reason ?? error.localizedDescription }
        guard out.reason == nil else { return out }
        out.copiedAll = true
        // Never start removing originals during a partial copy.
        guard removes else { return out }
        for item in items {
            let dest = to.appendingPathComponent(item.lastPathComponent, isDirectory: true)
            var error: NSError?
            var why: String? = loc("They could not be removed.")
            NSFileCoordinator().coordinate(writingItemAt: item, options: .forDeleting, error: &error) { item in
                // Once more, for what came in meanwhile.
                why = Core.mergePackage(item, into: dest)
                guard why == nil else { return }
                do { try fm.removeItem(at: item) } catch { why = error.localizedDescription }
            }
            if let why = error?.localizedDescription ?? why { fail(item, why) }
        }
        return out
    }
}

/// iCloud Drive takes a notebook for one document: written on two devices at once,
/// it keeps one of the two and sets the other aside.
enum PackageConflicts {
    /// Joins what was set aside with the notebook.
    static func resolve(_ package: URL) {
        let fm = FileManager.default
        guard fm.isUbiquitousItem(at: package), let versions = NSFileVersion.unresolvedConflictVersionsOfItem(at: package), !versions.isEmpty else { return }
        for version in versions {
            let work = fm.temporaryDirectory.appendingPathComponent("conflict-\(UUID().uuidString)", isDirectory: true)
            defer { try? fm.removeItem(at: work) }
            let copy = work.appendingPathComponent(package.lastPathComponent, isDirectory: true)
            guard (try? fm.createDirectory(at: work, withIntermediateDirectories: true)) != nil, (try? version.replaceItem(at: copy)) != nil else { continue }
            var error: NSError?
            var isJoined = false
            NSFileCoordinator().coordinate(writingItemAt: package, options: .forMerging, error: &error) { isJoined = Core.mergePackage(copy, into: $0) == nil }
            // Else it stays aside: nothing is lost.
            guard error == nil, isJoined else { continue }
            version.isResolved = true
            try? version.remove()
        }
    }
}
