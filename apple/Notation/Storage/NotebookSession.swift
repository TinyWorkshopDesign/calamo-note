import Combine
import Foundation
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// The canvas, for the notebook: where a text box may be being written.
@MainActor
protocol TextEditing: AnyObject {
    func finishText()
    func saveText()
    func undoTyping() -> Bool
    func redoTyping() -> Bool
    /// Deletes tables, after asking if formulas of others use them.
    func askToLose(_ tables: Set<String>, then delete: @escaping () -> Void)
}

/// An open notebook: the core notebook plus file coordination. Local edits are
/// appended to this device's log (debounced); changes to other devices' logs
/// (sync) are merged when the file system reports them.
@MainActor
final class NotebookSession: NSObject, ObservableObject {
    #if PENCIL_DIAGNOSTICS
    struct PencilRecognizer: Codable {
        let className: String
        let scope: String
        let category: String
        let state: String
        let cancelsTouchesInView: Bool
        let pencilListed: Bool

        var activeCanceller: Bool {
            cancelsTouchesInView && (state == "began" || state == "changed" || state == "ended")
        }

        /// For `PencilTrace.labels`.
        var label: String { "\(className)|\(scope)|\(category)|\(state)|\(cancelsTouchesInView)|\(pencilListed)" }
    }

    // Aggregate distances in page points. No locations, wall times or notebook identifiers.
    struct PencilStroke: Codable {
        let number: Int
        let tool: String
        let backgroundsAtStart: Int
        var durationMS = 0, samples = 0, moves = 0, afterSnap = 0
        var inputLength = 0.0
        var committedLength: Double?
        var flushed = false, cancelled = false, snapped = false
        var directContact = false, zooming = false, dragging = false, hover = false
        var inactiveAtEnd = false, detachedAtEnd = false, backgroundDuringStroke = false
        var activeCancellers: [String] = []
        // nil in older diagnostics. An empty array means the touch listed no recognizers.
        var recognizersAtStart: [PencilRecognizer]?
        var recognizersAtEnd: [PencilRecognizer]?
    }

    struct PencilCounts: Codable {
        var began = 0, ink = 0, moves = 0, samples = 0, atMostTwoSamples = 0
        var unmatchedMoveSamples = 0, delayedBatches = 0, snaps = 0, afterSnap = 0
        var ended = 0, cancelled = 0, committed = 0, flushed = 0
        var zeroForceBatches = 0, noMoveEnds = 0, unmatchedEndSamples = 0
        var missingLiveMesh = 0, missingPageMesh = 0, hoverDuringContact = 0, undoTaps = 0

        // Optional for summaries from the first diagnostic build.
        var visit: Int?
        var backgrounds: Int? = 0
        var strokes: [PencilStroke]? = []

        mutating func record(_ stroke: PencilStroke) {
            if strokes?.count == 100 { strokes?.removeFirst() }
            strokes?.append(stroke)
        }

        mutating func didFlush() {
            flushed = committed
            for i in 0..<(strokes?.count ?? 0) where strokes?[i].committedLength != nil {
                strokes?[i].flushed = true
            }
        }

        mutating func save(to url: URL) throws {
            // A second visit may have saved since this one was backgrounded.
            // Re-read before updating our entry. Never replace unreadable history.
            var history: [PencilCounts] = []
            if FileManager.default.fileExists(atPath: url.path) {
                history = try JSONDecoder().decode([PencilCounts].self, from: Data(contentsOf: url))
            }
            var snapshot = self
            if let visit {
                // A late save must not displace a newer visit after eviction.
                guard let index = history.firstIndex(where: { $0.visit == visit }) else { return }
                history[index] = snapshot
            } else {
                snapshot.visit = (history.compactMap(\.visit).max() ?? 0) + 1
                history.append(snapshot)
            }
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
            try encoder.encode(history.suffix(3)).write(to: url, options: [.atomic, .completeFileProtection])
            visit = snapshot.visit
        }
    }
    var pencilCounts = PencilCounts()
    private static let countsURL = URL.cachesDirectory.appendingPathComponent("PencilCounts.json")

    // For PencilTrace. A visit is counted at its first ink from the Pencil.
    let openedAt = ProcessInfo.processInfo.systemUptime
    lazy var traceVisit = PencilTraceRecorder.shared.opened()

    private static var isPrepared = false

    static func preparePencilCounts() {
        guard !isPrepared else { return }
        isPrepared = true
        PencilTraceRecorder.shared.launched()
        // Also without an open notebook: the app may not come back.
        for name in [UIApplication.willTerminateNotification, UIApplication.didEnterBackgroundNotification] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { PencilTraceRecorder.shared.save(waiting: true) }
            }
        }
        if !FileManager.default.fileExists(atPath: countsURL.path) {
            try? Data("[]".utf8).write(to: countsURL, options: [.atomic, .completeFileProtection])
        }
    }

    private func savePencilCounts() {
        guard isOpen, !isSecure, pencilCounts.began > 0 else { return }
        try? pencilCounts.save(to: Self.countsURL)
    }
    #endif
    let url: URL
    let core: CoreNotebook
    @Published private(set) var info: NotebookInfo
    /// Encrypted: nothing of it is kept outside its package.
    let isSecure: Bool
    @Published var lastError: String?

    /// Called after the document changed for a reason other than a local edit
    /// made through the canvas (sync, undo from the toolbar...).
    var onExternalChange: (() -> Void)?
    weak var textEditing: TextEditing?
    /// Text to show when the notebook opens, found from the library.
    var found: FoundText?

    /// `PageInfo.ink` of the pages when it was opened.
    private let inkBefore: [String: UInt64]
    private var flushScheduled = false
    private var reloadScheduled = false
    private var isOpen = true
    private var watch: Timer?
    /// `LibraryWatch.logs` of the other devices when they were last read.
    private var watched: String?
    private let presenterQueue: OperationQueue = {
        let q = OperationQueue()
        q.maxConcurrentOperationCount = 1
        q.name = "notebook file presenter"
        return q
    }()

    var logURL: URL { url.appendingPathComponent("ops/\(DeviceIdentity.id).jsonl") }

    static func open(url: URL) throws -> NotebookSession {
        var error: NSError?
        var result: Result<CoreNotebook, Error> = .failure(CoreError(message: loc("The notebook could not be opened.")))
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &error) { url in
            result = Result { try CoreNotebook.open(at: url, device: DeviceIdentity.id) }
        }
        if let error { throw error }
        let core = try result.get()
        let isSecure = try Core.isSecure(url)
        if isSecure {
            var failure: Error?
            NSFileCoordinator().coordinate(writingItemAt: url, options: .forMerging, error: &error) { _ in
                do { try core.secureRecovery(saving: false) } catch { failure = error }
            }
            if let error { throw error }
            if let failure { throw failure }
        }
        return NotebookSession(url: url, core: core, isSecure: isSecure)
    }

    private init(url: URL, core: CoreNotebook, isSecure: Bool) {
        self.url = url
        self.core = core
        self.isSecure = isSecure
        let info = core.info
        self.info = info
        inkBefore = Dictionary(info.pages.map { ($0.id, $0.ink) }, uniquingKeysWith: { a, _ in a })
        super.init()
        NSFileCoordinator.addFilePresenter(self)
        // The list reads it in clear while it is locked.
        if isSecure, core.updateListing() { scheduleFlush() }
        startDownloadingLogs()
        // In a folder the user chose, not every service tells about its changes.
        if LibraryFolder.saved != nil {
            watch = Timer.scheduledTimer(withTimeInterval: 3, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.look() } }
        }
        // The last strokes may still be waiting to be written.
        for name in [UIApplication.willTerminateNotification, UIApplication.didEnterBackgroundNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(leaving), name: name, object: nil)
        }
    }

    func close(locking: Bool = false) -> Bool {
        guard isOpen else { return true }
        textEditing?.finishText()
        flush()
        #if PENCIL_DIAGNOSTICS
        savePencilCounts()
        PencilTraceRecorder.shared.save()
        #endif
        if core.hasPending {
            guard locking && isSecure else { return false }
            // The screen must still lock even when the library is offline.
            do { try core.secureRecovery(saving: true) }
            catch { lastError = error.localizedDescription }
        }
        if !isSecure { readWriting() }
        isOpen = false
        watch?.invalidate()
        NSFileCoordinator.removeFilePresenter(self)
        return true
    }

    /// Reads what was written, so that searches find it at once.
    private func readWriting() {
        let written = info.pages.filter { $0.ink != 0 && $0.ink != inkBefore[$0.id] }.map { ($0, core.inkLines($0.id)) }
        guard !written.isEmpty else { return }
        let id = info.id
        Task.detached(priority: .utility) {
            for (page, lines) in written { _ = await HandwritingReader.shared.read(page, lines: lines, of: id) }
        }
    }

    // MARK: - Edits

    /// Call after any change made to `core`.
    func didEdit() {
        refreshInfo()
        scheduleFlush()
    }

    func refreshInfo() {
        let new = core.info
        if new != info { info = new }
    }

    /// While writing in a text box, first what was typed.
    func undo() {
        if textEditing?.undoTyping() == true { return }
        textEditing?.finishText()
        if core.undo() { didEdit(); onExternalChange?() }
    }

    func redo() {
        if textEditing?.redoTyping() == true { return }
        textEditing?.finishText()
        if core.redo() { didEdit(); onExternalChange?() }
    }

    func addPage(template: PageTemplate) {
        textEditing?.finishText()
        core.addPage(template)
        didEdit()
        onExternalChange?()
    }

    /// Imports a PDF into the package and inserts its pages after `after`.
    /// Returns the index of the first new page.
    @discardableResult
    func insertPDF(from source: URL, after: String?) async -> Int? {
        do {
            let package = url
            let imported = try await Task.detached(priority: .userInitiated) {
                try PdfAssets.importPDF(from: source, into: package)
            }.value
            textEditing?.finishText()
            guard isOpen, let id = core.insertDocumentPages(after: after, asset: imported.path, sizes: imported.sizes) else {
                PdfAssets.discard(imported, in: package)
                return nil
            }
            didEdit()
            onExternalChange?()
            return info.pages.firstIndex { $0.id == id }
        } catch {
            lastError = error.localizedDescription
            return nil
        }
    }

    /// Inserts a page after `after` with its paper and template; returns its index.
    @discardableResult
    func insertPage(after: String?) -> Int? {
        textEditing?.finishText()
        guard let id = core.addPage(after: after, template: nil) else { return nil }
        didEdit()
        onExternalChange?()
        return info.pages.firstIndex { $0.id == id }
    }

    @discardableResult
    func duplicatePage(_ page: String) -> Int? {
        textEditing?.finishText()
        guard let id = core.duplicatePage(page) else { return nil }
        didEdit()
        onExternalChange?()
        return info.pages.firstIndex { $0.id == id }
    }

    func movePage(_ page: String, to index: Int) {
        textEditing?.finishText()
        if core.movePage(page, to: index) { didEdit(); onExternalChange?() }
    }

    /// Paper of one page, or of all pages when `page` is nil.
    func setPaper(_ paper: PaperInfo, page: String?) {
        textEditing?.finishText()
        if core.setPaper(paper, page: page) { didEdit(); onExternalChange?() }
    }

    /// Turns a page with its ink by clockwise quarter turns, or all pages of its document.
    func rotatePage(_ page: String, by quarterTurns: Int, wholeDocument: Bool = false) {
        textEditing?.finishText()
        if core.rotatePage(page, by: quarterTurns, wholeDocument: wholeDocument) { didEdit(); onExternalChange?() }
    }

    /// Pages in the notebook that come from the same document as `page`.
    func documentPageCount(_ page: PageInfo) -> Int {
        info.pages.count { $0.background != nil && $0.background?.asset == page.background?.asset }
    }

    func setTemplate(_ template: PageTemplate, page: String) {
        textEditing?.finishText()
        if core.setTemplate(template, page: page) { didEdit(); onExternalChange?() }
    }

    func deletePage(_ page: String) {
        textEditing?.finishText()
        let tables = info.pages.first { $0.id == page }?.tables.map(\.id) ?? []
        let delete = { [weak self] in
            guard let self, core.deletePage(page) else { return }
            didEdit()
            onExternalChange?()
        }
        if let textEditing, !tables.isEmpty { textEditing.askToLose(Set(tables), then: delete) } else { delete() }
    }

    func setTitle(_ title: String) {
        textEditing?.finishText()
        core.setTitle(title)
        didEdit()
    }

    /// Cover and title, as one change for who looks at it. False if it could not be saved.
    @discardableResult
    func setCover(_ draft: CoverDraft, title: String) -> Bool {
        textEditing?.finishText()
        do {
            if draft != CoverDraft(cover: info.cover) { core.setCover(try NotebookStore.store(draft, in: url)) }
        } catch {
            lastError = error.localizedDescription
            return false
        }
        if title != info.title { core.setTitle(title) }
        didEdit()
        flush()
        return true
    }

    // MARK: - Persistence

    private func scheduleFlush() {
        guard !flushScheduled else { return }
        flushScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
            self?.flushScheduled = false
            self?.flush()
        }
    }

    /// The app may not come back.
    @objc private func leaving() {
        #if PENCIL_DIAGNOSTICS
        pencilCounts.backgrounds? += 1
        #endif
        textEditing?.saveText()
        flush()
        #if PENCIL_DIAGNOSTICS
        savePencilCounts()
        #endif
    }

    /// Appends pending operations to this device's log (coordinated write).
    func flush() {
        guard isOpen, core.hasPending else { return }
        var error: NSError?
        NSFileCoordinator(filePresenter: self).coordinate(writingItemAt: logURL, options: .forMerging, error: &error) { _ in
            do {
                try core.flush()
                #if PENCIL_DIAGNOSTICS
                pencilCounts.didFlush()
                #endif
            } catch { lastError = error.localizedDescription }
        }
        if let error { lastError = error.localizedDescription }
    }

    private func look() {
        guard UIApplication.shared.applicationState != .background else { return }
        let ops = url.appendingPathComponent("ops", isDirectory: true), known = watched
        Task.detached(priority: .utility) { [weak self] in
            let now = LibraryWatch.logs(in: ops, except: DeviceIdentity.id)
            guard now != known else { return }
            await MainActor.run {
                self?.watched = now
                self?.scheduleReload()
            }
        }
    }

    private func scheduleReload() {
        guard !reloadScheduled else { return }
        reloadScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in
            self?.reloadScheduled = false
            self?.reload()
        }
    }

    /// Merges what other devices wrote (coordinated read of the package).
    func reload() {
        guard isOpen else { return }
        startDownloadingLogs()
        var changed = false
        var error: NSError?
        NSFileCoordinator(filePresenter: self).coordinate(readingItemAt: url, options: [], error: &error) { _ in
            do { changed = try core.reload() } catch { lastError = error.localizedDescription }
        }
        if changed {
            refreshInfo()
            onExternalChange?()
        }
    }

    /// iCloud may keep other devices' logs in the cloud until asked for them.
    private func startDownloadingLogs() {
        let ops = url.appendingPathComponent("ops", isDirectory: true)
        let fm = FileManager.default
        guard fm.isUbiquitousItem(at: url),
              let items = try? fm.contentsOfDirectory(at: ops, includingPropertiesForKeys: nil, options: [])
        else { return }
        for item in items {
            try? fm.startDownloadingUbiquitousItem(at: item)
        }
    }
}

extension NotebookSession: NSFilePresenter {
    nonisolated var presentedItemURL: URL? { url }
    nonisolated var presentedItemOperationQueue: OperationQueue { presenterQueue }

    nonisolated private func externalChange(at changed: URL?) {
        // Our own log only changes through coordinated writes made with this
        // presenter, which are not reported back to it.
        DispatchQueue.main.async { [weak self] in self?.scheduleReload() }
    }

    nonisolated func presentedItemDidChange() { externalChange(at: nil) }
    nonisolated func presentedSubitemDidChange(at url: URL) { externalChange(at: url) }
    nonisolated func presentedSubitemDidAppear(at url: URL) { externalChange(at: url) }

    nonisolated func savePresentedItemChanges(completionHandler: @escaping (Error?) -> Void) {
        // Pending edits are appended by the debounced flush shortly after. Doing it
        // here would need the main thread, which may itself be waiting on a
        // coordinator, so answer right away.
        completionHandler(nil)
    }
}
