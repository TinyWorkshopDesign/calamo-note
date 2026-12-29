import Combine
import Foundation
import PDFKit

/// A place in a notebook found from the library, to open it there.
struct FoundText: Equatable {
    var query: String
    var pageID: String
    /// Id of the `SearchHit` on that page.
    var hit: SearchHit.ID
}

/// A PDF may become secure on another device. Its extracted text stays in memory.
actor DocumentIndex {
    static let shared = DocumentIndex()

    private final class Pages {
        let texts: [String]
        init(_ texts: [String]) { self.texts = texts }
    }

    private let documents = NSCache<NSString, Pages>()
    private let scans = NSCache<NSString, NSString>()
    private var reading: [String: Task<Pages?, Never>] = [:]
    private var recognizing: [BackgroundInfo: Task<ScannedText?, Never>] = [:]

    private init() {
        documents.totalCostLimit = 48 << 20
        scans.totalCostLimit = 16 << 20
    }

    /// Legacy text files cannot be mapped back to notebooks which have
    /// already left this library. Only remove the app's generated JSON files.
    static func clearOldFiles(in directory: URL) throws {
        let fm = FileManager.default
        guard fm.fileExists(atPath: directory.path),
              try directory.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else { return }
        for file in try fm.contentsOfDirectory(at: directory, includingPropertiesForKeys: [.isRegularFileKey]) where file.pathExtension == "json" {
            do {
                if try file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile == true { try fm.removeItem(at: file) }
            } catch CocoaError.fileNoSuchFile { continue }
        }
    }

    /// Keep recognition results only for the public notebooks still here.
    static func pruneRecognition(in root: URL, notebooks: Set<String>, assets: Set<String>) throws {
        let fm = FileManager.default
        for (folder, live) in [("scan-text-1", assets), ("handwriting-1", notebooks)] {
            let base = root.appendingPathComponent(folder, isDirectory: true)
            guard fm.fileExists(atPath: base.path),
                  try base.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else { continue }
            for dir in try fm.contentsOfDirectory(at: base, includingPropertiesForKeys: [.isDirectoryKey]) {
                guard !live.contains(dir.lastPathComponent),
                      try dir.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true else { continue }
                try clearOldFiles(in: dir)
            }
        }
    }

    /// Text of every page of a document; nil if it is not there (not downloaded yet).
    /// A document being read is finished even if the search is cancelled.
    private func pages(package: URL, asset: String) async -> Pages? {
        guard let url = PdfAssets.assetURL(asset, in: package) else { return nil }
        let path = url.path
        let key = path as NSString
        if let known = documents.object(forKey: key) { return known }
        let task = reading[path] ?? Task.detached(priority: .userInitiated) { Self.read(package: package, asset: asset) }
        reading[path] = task
        let pages = await task.value
        guard !task.isCancelled else { return nil }
        reading[path] = nil
        if let pages { documents.setObject(pages, forKey: key, cost: pages.texts.reduce(0) { $0 + 2 * $1.utf8.count }) }
        return pages
    }

    private static func read(package: URL, asset: String) -> Pages? {
        guard let identity = Core.identify(package), identity.vault == nil else { return nil }
        guard let url = PdfAssets.assetURL(asset, in: package) else { return nil }
        guard var doc = PDFDocument(url: url) else { return nil }
        var texts: [String] = []
        for i in 0..<doc.pageCount {
            // A document keeps every page it has opened: start over to release them.
            if i > 0, i % 64 == 0, let fresh = PDFDocument(url: url) { doc = fresh }
            texts.append(autoreleasepool { DocumentText.text(of: doc.page(at: i)) })
        }
        guard let current = Core.identify(package), current.id == identity.id, current.vault == nil else { return nil }
        return Pages(texts)
    }

    /// Text of the page of a notebook; nil if the document is missing. `isScan`: it
    /// is an image that was not read yet.
    private func text(package: URL, background bg: BackgroundInfo) async -> (text: String, isScan: Bool)? {
        guard let pages = await pages(package: package, asset: bg.asset), pages.texts.indices.contains(bg.page) else { return nil }
        let own = pages.texts[bg.page]
        if DocumentText.isEnough(own) { return (own, false) }
        let key = "\(bg.asset)#\(bg.page)#\(bg.turns)" as NSString
        if let known = scans.object(forKey: key) { return (known as String, false) }
        guard let scanned = ScanReader.cached(bg) else { return (own, true) }
        let text = scanned.text.isEmpty ? own : scanned.text
        scans.setObject(text as NSString, forKey: key, cost: 2 * text.utf8.count)
        return (text, false)
    }

    /// Occurrences in some pages of a notebook, given with their number, and the
    /// pages whose text has to be recognized first.
    func search(_ pages: [(number: Int, page: PageInfo)], of package: URL, id: String, for query: String, limit: Int) async
        -> (found: [LibrarySearch.Match], scans: [LibrarySearch.Unread]) {
        var found: [LibrarySearch.Match] = []
        var unread: [LibrarySearch.Unread] = []
        for (number, page) in pages {
            if Task.isCancelled || found.count >= limit { break }
            // Text boxes come before what is in the document.
            for (n, hit) in DocumentText.searchTexts(page, for: query, limit: limit - found.count).enumerated() {
                found.append(.init(id: hit.id, pageID: page.id, page: number, location: n - 1_000_000, before: hit.before, match: hit.match, after: hit.after,
                                   height: hit.height(on: page)))
            }
            if page.ink != 0 {
                if let writing = await HandwritingReader.shared.known(page, of: id) {
                    found += LibrarySearch.matches(writing.search(query, on: page, limit: limit - found.count), on: page, number: number)
                } else {
                    unread.append(.init(number: number, page: page, isWritten: true))
                }
            }
            guard let bg = page.background else { continue }
            guard let (text, isScan) = await text(package: package, background: bg) else { continue }
            if isScan { unread.append(.init(number: number, page: page, isWritten: false)) }
            let ns = text as NSString
            for r in DocumentText.occurrences(of: query, in: ns, limit: limit - found.count) {
                let around = DocumentText.context(of: r, in: ns)
                found.append(.init(id: SearchHit.id(page: page.id, at: r.location), pageID: page.id, page: number, location: r.location,
                                   before: around.before, match: ns.substring(with: r), after: around.after))
            }
        }
        return (found, unread)
    }

    /// Text of a page of a document; that of a scan is recognized, if it was not before.
    func pageText(package: URL, background bg: BackgroundInfo, recognizing: Bool = true) async -> String? {
        guard let (own, isScan) = await text(package: package, background: bg) else { return nil }
        guard isScan, recognizing else { return own }
        await recognize(package: package, background: bg)
        return await text(package: package, background: bg)?.text ?? own
    }

    /// Reads what was not read yet in a notebook, so that a search has only to look for it.
    /// `willRead` is called if there is something. `isComplete`: no document is missing.
    func prepare(_ notebook: NotebookSummary, willRead: @MainActor () -> Void) async -> (found: Bool, isComplete: Bool) {
        var (found, isComplete) = (false, true)
        for page in notebook.info.pages {
            guard !Task.isCancelled else { break }
            if page.ink != 0, await HandwritingReader.shared.known(page, of: notebook.info.id) == nil {
                if !found { await willRead() }
                found = true
                await Self.rest()
                if await HandwritingReader.shared.read(page, in: notebook.url) == nil { isComplete = false }
            }
            guard let bg = page.background else { continue }
            guard let (_, isScan) = await text(package: notebook.url, background: bg) else {
                isComplete = false
                continue
            }
            guard isScan else { continue }
            if !found { await willRead() }
            found = true
            await Self.rest()
            await recognize(package: notebook.url, background: bg)
        }
        await HandwritingReader.shared.closeNotebook()
        return (found, isComplete)
    }

    /// Waits while the computer is hot, or saves its battery.
    private static func rest() async {
        let now = ProcessInfo.processInfo
        while now.isLowPowerModeEnabled || now.thermalState.rawValue >= ProcessInfo.ThermalState.serious.rawValue, !Task.isCancelled {
            try? await Task.sleep(for: .seconds(15))
        }
    }

    /// Release cached results and discard reads from the old library.
    func forgetMemory() {
        for task in reading.values { task.cancel() }
        reading.removeAll()
        documents.removeAllObjects()
        scans.removeAllObjects()
    }

    /// Recognizes a scanned page. Like a document, it is finished once started.
    func recognize(package: URL, background bg: BackgroundInfo) async {
        let task = recognizing[bg] ?? Task { await ScanReader.read(package: package, background: bg) }
        recognizing[bg] = task
        _ = await task.value
        recognizing[bg] = nil
    }
}

/// The search of the library: titles are compared at once; the text of imported
/// documents is searched in the background, notebook by notebook, and starts
/// again when the text changes. Handwritten and scanned pages not read yet come last.
@MainActor
final class LibrarySearch: ObservableObject {
    /// An occurrence in a document.
    struct Match: Identifiable, Equatable {
        var id: SearchHit.ID
        var pageID: String
        /// From 1.
        var page: Int
        var location: Int
        var before: String
        var match: String
        var after: String
        /// How far down the page it is, from 0 to 1, if that is known.
        var height: CGFloat?
    }

    /// Occurrences in handwriting, between the text boxes and the document.
    nonisolated static func matches(_ hits: [SearchHit], on page: PageInfo, number: Int) -> [Match] {
        hits.enumerated().map { n, hit in
            Match(id: hit.id, pageID: hit.pageID, page: number, location: n - 500_000, before: hit.before, match: hit.match, after: hit.after,
                  height: hit.height(on: page))
        }
    }

    /// A page to be recognized: its handwriting, or the scan it is on.
    struct Unread {
        var number: Int
        var page: PageInfo
        var isWritten: Bool
    }

    struct Found: Identifiable, Equatable {
        /// The notebook.
        var url: URL
        /// In page order, at most `limit`.
        var matches: [Match]
        var id: URL { url }
    }

    /// Occurrences looked for in each notebook.
    static let limit = 100

    @Published var query = ""
    @Published private(set) var found: [Found] = []
    @Published private(set) var isSearching = false
    /// Scanned and handwritten pages being recognized.
    @Published private(set) var scanning: PageSearch.Progress?

    private var task: Task<Void, Never>?
    private var isPaused = false

    var text: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }
    var isActive: Bool { !text.isEmpty }

    /// Whether a title has every word of the query, in any order.
    func matches(_ title: String) -> Bool {
        text.split(whereSeparator: \.isWhitespace).allSatisfy { title.range(of: $0, options: [.caseInsensitive, .diacriticInsensitive]) != nil }
    }

    /// Searches the documents of `notebooks`, whose order the results keep.
    func start(in notebooks: [NotebookSummary]) {
        task?.cancel()
        isPaused = false
        found = []
        scanning = nil
        let q = text
        isSearching = DocumentText.isLongEnough(q)
        guard isSearching else { return }
        let withDocuments = notebooks.filter { nb in nb.info.pages.contains(where: \.hasSearchableText) }
        task = Task { [weak self] in
            // Wait for a pause in typing.
            try? await Task.sleep(for: .milliseconds(250))
            await self?.run(q, in: withDocuments)
        }
    }

    /// The screen is left; what was found stays.
    func pause() {
        guard isSearching else { return }
        task?.cancel()
        isPaused = true
    }

    func resume(in notebooks: [NotebookSummary]) {
        if isPaused { start(in: notebooks) }
    }

    private func run(_ q: String, in notebooks: [NotebookSummary]) async {
        let index = DocumentIndex.shared
        var results: [Int: [Match]] = [:]
        var scans: [(rank: Int, unread: Unread)] = []
        func show() { found = results.sorted { $0.key < $1.key }.map { Found(url: notebooks[$0.key].url, matches: $0.value) } }

        for (rank, nb) in notebooks.enumerated() {
            guard !Task.isCancelled else { return }
            let pages = nb.info.pages.enumerated().map { (number: $0.offset + 1, page: $0.element) }
            let (matches, unread) = await index.search(pages, of: nb.url, id: nb.info.id, for: q, limit: Self.limit)
            guard !Task.isCancelled else { return }
            scans += unread.map { (rank, $0) }
            if !matches.isEmpty {
                results[rank] = matches
                show()
            }
        }
        // Handwriting first, then scans.
        scans = scans.filter(\.unread.isWritten) + scans.filter { !$0.unread.isWritten }
        for (n, scan) in scans.enumerated() {
            let (number, page) = (scan.unread.number, scan.unread.page)
            guard results[scan.rank, default: []].count < Self.limit else { continue }
            scanning = .init(done: n, total: scans.count)
            // Let a hot device cool down.
            while ProcessInfo.processInfo.thermalState.rawValue >= ProcessInfo.ThermalState.serious.rawValue, !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
            }
            guard !Task.isCancelled else { return }
            let nb = notebooks[scan.rank]
            var known = results[scan.rank, default: []]
            let matches: [Match]
            if scan.unread.isWritten {
                let writing = await HandwritingReader.shared.read(page, in: nb.url)
                matches = Self.matches(writing?.search(q, on: page, limit: Self.limit) ?? [], on: page, number: number)
            } else if let bg = page.background {
                await index.recognize(package: nb.url, background: bg)
                matches = await index.search([(number, page)], of: nb.url, id: nb.info.id, for: q, limit: Self.limit).found
                // The little text it had may have been found already.
                known.removeAll { $0.page == number }
            } else {
                continue
            }
            guard !Task.isCancelled else { return }
            guard !matches.isEmpty else { continue }
            results[scan.rank] = Array((known + matches).sorted { ($0.page, $0.location) < ($1.page, $1.location) }.prefix(Self.limit))
            show()
        }
        await HandwritingReader.shared.closeNotebook()
        scanning = nil
        isSearching = false
    }
}
