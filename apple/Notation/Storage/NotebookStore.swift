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
        case .local: return "On this iPad"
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
@MainActor
final class NotebookStore: ObservableObject {
    static let iCloudContainer = "iCloud.design.tinyworkshop.notation"

    @Published private(set) var notebooks: [NotebookSummary] = []
    @Published private(set) var location: StorageLocation?
    @Published var lastError: String?

    private(set) var rootURL: URL?
    private var metadataQuery: NSMetadataQuery?
    private var rootPresenter: FolderPresenter?
    private var refreshScheduled = false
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
        if let ubiquity {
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
        Task.detached(priority: .userInitiated) {
            var found: [NotebookSummary] = []
            var rendered: [URL: (key: String, image: UIImage, isCover: Bool)] = [:]
            var error: NSError?
            NSFileCoordinator().coordinate(readingItemAt: root, options: [], error: &error) { url in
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
            let result = found
            let images = rendered
            await MainActor.run {
                self.thumbnails = images
                self.notebooks = result
            }
        }
    }

    // MARK: - Folders

    private static let foldersKey = "notation.folders"
    /// Folders made or used on this device: kept in the list even when empty.
    @Published private var rememberedFolders = Set(UserDefaults.standard.stringArray(forKey: foldersKey) ?? []) {
        didSet { UserDefaults.standard.set(rememberedFolders.sorted(), forKey: Self.foldersKey) }
    }

    /// Every folder, by name. Folders are a property of the notebooks (see
    /// docs/file-format.md), so those of other devices appear with their notebooks.
    var folders: [String] {
        rememberedFolders.union(notebooks.map(\.info.folder)).subtracting([""])
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    /// Adds an empty folder; returns its name as listed (nil if the name is empty).
    @discardableResult
    func addFolder(_ name: String) -> String? {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "/", with: "-")
        guard !clean.isEmpty else { return nil }
        if let same = folders.first(where: { $0.localizedCaseInsensitiveCompare(clean) == .orderedSame }) { return same }
        rememberedFolders.insert(clean)
        return clean
    }

    /// Files notebooks in a folder ("" = none).
    func move(_ items: [NotebookSummary], to folder: String) {
        if !folder.isEmpty { rememberedFolders.insert(folder) }
        // Stay listed when the last notebook leaves.
        rememberedFolders.formUnion(items.map(\.info.folder).filter { !$0.isEmpty })
        for item in items where item.info.folder != folder {
            edit(item) { $0.setFolder(folder) }
        }
        refresh()
    }

    /// Renames a folder; the name of another folder merges the two.
    func renameFolder(_ folder: String, to name: String) {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "/", with: "-")
        guard !clean.isEmpty, clean != folder else { return }
        let other = folders.first { $0 != folder && $0.localizedCaseInsensitiveCompare(clean) == .orderedSame }
        move(notebooks.filter { $0.info.folder == folder }, to: other ?? clean)
        rememberedFolders.remove(folder)
    }

    /// Removes a folder; its notebooks are kept, outside any folder.
    func deleteFolder(_ folder: String) {
        move(notebooks.filter { $0.info.folder == folder }, to: "")
        rememberedFolders.remove(folder)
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

    func delete(_ notebook: NotebookSummary) {
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: notebook.url, options: .forDeleting, error: &error) { url in
            do { try FileManager.default.removeItem(at: url) } catch { self.lastError = error.localizedDescription }
        }
        if let error { lastError = error.localizedDescription }
        if !FileManager.default.fileExists(atPath: notebook.url.path) {
            for asset in Set(notebook.info.pages.compactMap(\.background?.asset)) { ScanReader.forget(asset: asset) }
        }
        notebooks.removeAll { $0.url == notebook.url }
        refresh()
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
