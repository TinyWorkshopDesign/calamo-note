import Combine
import Foundation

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
        Task.detached(priority: .userInitiated) {
            var found: [NotebookSummary] = []
            var error: NSError?
            NSFileCoordinator().coordinate(readingItemAt: root, options: [], error: &error) { url in
                let items = (try? FileManager.default.contentsOfDirectory(at: url, includingPropertiesForKeys: nil)) ?? []
                for item in items where item.pathExtension == ext {
                    let packageURL = root.appendingPathComponent(item.lastPathComponent, isDirectory: true)
                    if let info = Core.summary(at: item) {
                        found.append(NotebookSummary(url: packageURL, info: info))
                    }
                }
            }
            found.sort { $0.info.modified > $1.info.modified }
            let result = found
            await MainActor.run { self.notebooks = result }
        }
    }

    func create(title: String, template: PageTemplate = .lined) -> URL? {
        guard let root = rootURL else { return nil }
        let id = UUID().uuidString
        let url = root.appendingPathComponent("\(id).\(Core.packageExtension)", isDirectory: true)
        var error: NSError?
        var created: URL?
        NSFileCoordinator().coordinate(writingItemAt: url, options: [], error: &error) { url in
            do {
                _ = try CoreNotebook.create(at: url, device: DeviceIdentity.id, id: id, title: title, template: template)
                created = url
            } catch {
                self.lastError = error.localizedDescription
            }
        }
        if let error { lastError = error.localizedDescription }
        refresh()
        return created
    }

    func rename(_ notebook: NotebookSummary, to title: String) {
        let logURL = notebook.url.appendingPathComponent("ops/\(DeviceIdentity.id).jsonl")
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: logURL, options: .forMerging, error: &error) { _ in
            do {
                let nb = try CoreNotebook.open(at: notebook.url, device: DeviceIdentity.id)
                nb.setTitle(title)
                try nb.flush()
            } catch {
                self.lastError = error.localizedDescription
            }
        }
        if let error { lastError = error.localizedDescription }
        refresh()
    }

    func delete(_ notebook: NotebookSummary) {
        var error: NSError?
        NSFileCoordinator().coordinate(writingItemAt: notebook.url, options: .forDeleting, error: &error) { url in
            do { try FileManager.default.removeItem(at: url) } catch { self.lastError = error.localizedDescription }
        }
        if let error { lastError = error.localizedDescription }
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
