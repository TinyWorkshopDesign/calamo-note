import Combine
import Foundation
import PDFKit

/// One occurrence of the searched text on a notebook page.
struct SearchHit: Identifiable, Equatable {
    /// Stays the same while more results are found.
    var id: String
    var pageID: String
    /// Quarter turns the page had when it was searched.
    var turns: Int
    /// One rectangle per line, in points from the top-left corner of the document
    /// page as displayed (`pageSize`), whatever paper it is fitted on.
    var rects: [CGRect]
    var pageSize: CGSize
    /// Text around the occurrence.
    var before: String
    var match: String
    var after: String
    /// Set if it is in a text box: its id and the place in its text.
    var box: (id: String, range: NSRange)?
    /// Set if it is in a table: the cell, or none for its name.
    var cell: (table: String, at: TableCellID?)?

    static func == (a: SearchHit, b: SearchHit) -> Bool {
        a.id == b.id && a.rects == b.rects && a.turns == b.turns && a.before == b.before && a.match == b.match && a.after == b.after
    }

    static func id(page: String, at location: Int) -> ID { "\(page)#\(location)" }

    /// The middle of the occurrence on `page`, from 0 at its top to 1.
    func height(on page: PageInfo) -> CGFloat? { rects(on: page).first.map { $0.midY / max(page.paper.height, 1) } }

    /// Where the occurrence is on `page`, which may have been turned since.
    func rects(on page: PageInfo) -> [CGRect] {
        if let cell {
            guard let now = page.tables.first(where: { $0.id == cell.table }) else { return [] }
            guard let at = cell.at else {
                return now.name.contains(match) ? [CGRect(x: 0, y: TableDrawing.outline(now).minY, width: TableDrawing.outline(now).width, height: -TableDrawing.outline(now).minY).applying(now.toPage)] : []
            }
            guard let place = now.place(at), now.cell(place)?.text.contains(match) == true else { return [] }
            return [now.rect(place).applying(now.toPage)]
        }
        if let box {
            // Boxes can be moved and written again.
            guard let now = page.texts.first(where: { $0.id == box.id }), NSMaxRange(box.range) <= (now.text as NSString).length,
                  (now.text as NSString).substring(with: box.range) == match else { return [] }
            return TextLayout(now).rects(for: box.range).map { $0.applying(now.toPage) }
        }
        var rects = rects, size = pageSize
        for _ in 0..<((page.turns - turns + 4) % 4) {
            let height = size.height
            rects = rects.map { CGRect(x: height - $0.maxY, y: $0.minX, width: $0.height, height: $0.width) }
            size = CGSize(width: size.height, height: size.width)
        }
        let fit = PdfAssets.fit(size, in: page.paper.size)
        return rects.map { $0.applying(fit) }
    }
}

/// Text of a notebook's imported documents, tables and text boxes. Pages are read when first searched
/// and only their text is kept, so typing further searches memory.
actor DocumentText {
    /// Pages with less text than this (page numbers, stamps) are taken for scans.
    private static let scanThreshold = 16

    enum State {
        case ready
        /// An image whose text has not been recognized yet.
        case scan
        /// The document is not there (not downloaded yet).
        case missing
    }

    private struct PageText {
        var text: String
        /// Set if the text was recognized in the image; else it is the document's.
        var scanned: ScannedText?
    }

    private let package: URL
    private let isSecure: Bool
    private var documents: [String: PDFDocument] = [:]
    private var texts: [BackgroundInfo: PageText] = [:]
    private var scans: Set<BackgroundInfo> = []
    private var reading: [BackgroundInfo: Task<ScannedText?, Never>] = [:]
    /// Pages read from the open documents, which keep every page they have opened.
    private var pagesRead = 0

    init(package: URL, isSecure: Bool? = nil) {
        self.package = package
        self.isSecure = isSecure ?? Core.isSecure(package)
    }

    // MARK: - Loading

    /// Gets the text of a page from the document or from what was recognized before.
    func load(_ bg: BackgroundInfo) -> State {
        if texts[bg] != nil { return .ready }
        if scans.contains(bg) { return .scan }
        // Start over with fresh documents now and then to release the pages read.
        if pagesRead >= 64 {
            documents.removeAll()
            pagesRead = 0
        }
        guard let doc = document(bg.asset) else { return .missing }
        pagesRead += 1
        let own = autoreleasepool { Self.text(of: doc.page(at: bg.page)) }
        if Self.isEnough(own) {
            texts[bg] = PageText(text: own)
            return .ready
        }
        if !isSecure, let scanned = ScanReader.cached(bg) {
            set(scanned, own: own, for: bg)
            return .ready
        }
        scans.insert(bg)
        return .scan
    }

    /// Recognizes the text of a scanned page. A page being read is finished and
    /// kept even if the search that asked for it is cancelled.
    func recognize(_ bg: BackgroundInfo) async {
        guard texts[bg] == nil else { return }
        let task = reading[bg] ?? Task { [package] in await ScanReader.read(package: package, background: bg) }
        reading[bg] = task
        let scanned = await task.value
        reading[bg] = nil
        guard let scanned, texts[bg] == nil else { return }
        set(scanned, own: "", for: bg)
    }

    private func set(_ scanned: ScannedText, own: String, for bg: BackgroundInfo) {
        scans.remove(bg)
        // Nothing recognized: keep the little text the document has.
        texts[bg] = scanned.text.isEmpty ? PageText(text: own) : PageText(text: scanned.text, scanned: scanned)
    }

    private func document(_ asset: String) -> PDFDocument? {
        if let d = documents[asset] { return d }
        let d = PdfAssets.open(asset, in: package, file: PDFDocument.init(url:), data: PDFDocument.init(data:))
        documents[asset] = d
        return d
    }

    // MARK: - Searching

    /// Of the same length as the original, so ranges still match the page.
    static func text(of page: PDFPage?) -> String { (page?.string ?? "").replacingOccurrences(of: "\n", with: " ") }

    /// Whether a page with this text is not a scan.
    static func isEnough(_ text: String) -> Bool { text.trimmingCharacters(in: .whitespaces).count >= scanThreshold }

    /// One letter would be found everywhere, but not one ideogram.
    static func isLongEnough(_ query: String) -> Bool { query.count > 1 || (!query.isEmpty && !query.utf8.allSatisfy { $0 < 128 }) }

    /// Ignores case, accents and line breaks.
    static func occurrences(of query: String, in text: NSString, limit: Int) -> [NSRange] {
        var out: [NSRange] = []
        var from = 0
        while out.count < limit, from < text.length {
            let r = text.range(of: query, options: [.caseInsensitive, .diacriticInsensitive], range: NSRange(location: from, length: text.length - from))
            guard r.location != NSNotFound, r.length > 0 else { break }
            from = NSMaxRange(r)
            out.append(r)
        }
        return out
    }

    static func context(of r: NSRange, in text: NSString) -> (before: String, after: String) {
        let from = NSMaxRange(r), start = max(0, r.location - 32), end = min(text.length, from + 48)
        let before = text.rangeOfComposedCharacterSequences(for: NSRange(location: start, length: r.location - start))
        let after = text.rangeOfComposedCharacterSequences(for: NSRange(location: from, length: end - from))
        return ((start > 0 ? "…" : "") + text.substring(with: before), text.substring(with: after) + (end < text.length ? "…" : ""))
    }

    /// False if the page is loaded and has no text at all.
    func hasText(_ bg: BackgroundInfo) -> Bool { !(texts[bg]?.text.isEmpty ?? true) }

    /// Occurrences in the tables and text boxes of a page.
    static func searchTexts(_ page: PageInfo, for query: String, limit: Int) -> [SearchHit] {
        var hits: [SearchHit] = []
        for table in page.tables {
            // One for each cell, whatever the times it is there.
            func look(in text: String, at cell: TableCellID?, around: (String, String)) {
                let ns = text.replacingOccurrences(of: "\n", with: " ") as NSString
                guard hits.count < limit, let r = occurrences(of: query, in: ns, limit: 1).first else { return }
                let near = context(of: r, in: ns)
                hits.append(SearchHit(id: SearchHit.id(page: "\(table.id)/\(cell?.row ?? "")/\(cell?.column ?? "")", at: 0), pageID: page.id, turns: 0, rects: [],
                                      pageSize: page.paper.size, before: around.0 + near.before, match: (text as NSString).substring(with: r),
                                      after: near.after + around.1, cell: (table.id, cell)))
            }
            look(in: table.name, at: nil, around: ("", ""))
            let cells = table.searched
            for (i, c) in cells.enumerated() where hits.count < limit {
                guard c.text.range(of: query, options: [.caseInsensitive, .diacriticInsensitive]) != nil else { continue }
                // With what is beside it in the row.
                let before = i > 0 && cells[i - 1].row == c.row ? cells[i - 1].text + " · " : ""
                let after = i + 1 < cells.count && cells[i + 1].row == c.row ? " · " + cells[i + 1].text : ""
                look(in: c.text, at: table.id(TablePlace(row: c.row, column: c.column)), around: (before, after))
            }
        }
        for box in page.texts {
            let ns = box.text.replacingOccurrences(of: "\n", with: " ") as NSString
            for r in occurrences(of: query, in: ns, limit: limit - hits.count) {
                let around = context(of: r, in: ns)
                hits.append(SearchHit(id: SearchHit.id(page: box.id, at: r.location), pageID: page.id, turns: 0, rects: [], pageSize: page.paper.size,
                                      before: around.before, match: (box.text as NSString).substring(with: r), after: around.after, box: (box.id, r)))
            }
        }
        return hits
    }

    /// Occurrences of `query` on a loaded page.
    func search(_ page: PageInfo, for query: String, limit: Int) -> [SearchHit] {
        guard let bg = page.background, let content = texts[bg] else { return [] }
        let ns = content.text as NSString
        var hits: [SearchHit] = []
        for r in Self.occurrences(of: query, in: ns, limit: limit) {
            guard let pdfPage = document(bg.asset)?.page(at: bg.page),
                  let place = Self.place(r, on: pdfPage, turns: bg.turns, scanned: content.scanned) else { continue }
            let around = Self.context(of: r, in: ns)
            hits.append(SearchHit(id: SearchHit.id(page: page.id, at: r.location), pageID: page.id, turns: bg.turns, rects: place.rects,
                                  pageSize: place.size, before: around.before, match: ns.substring(with: r), after: around.after))
        }
        return hits
    }

    private static func place(_ range: NSRange, on page: PDFPage, turns: Int, scanned: ScannedText?) -> (rects: [CGRect], size: CGSize)? {
        guard let ref = page.pageRef else { return nil }
        let shown = DocumentPage(ref: ref, turns: turns)
        let size = shown.size
        let found: [CGRect]
        if let scanned {
            found = scanned.rects(for: range)
        } else {
            guard let selection = page.selection(for: range) else { return nil }
            let toDisplay = shown.toDisplay
            found = selection.selectionsByLine().map { line in
                let r = line.bounds(for: page).applying(toDisplay)
                return CGRect(x: r.minX, y: size.height - r.maxY, width: r.width, height: r.height)
            }
        }
        // Text can lie outside the visible part of a cropped page.
        let rects: [CGRect] = found.compactMap { r in
            let shown = r.intersection(CGRect(origin: .zero, size: size))
            return shown.isNull || shown.width < 1 || shown.height < 1 ? nil : shown
        }
        return rects.isEmpty ? nil : (rects, size)
    }
}

/// The search of an open notebook: runs in the background, page by page, and
/// starts again when the text changes. Pages with text come first; then handwritten
/// and scanned pages are recognized one by one, and their results join the others.
@MainActor
final class PageSearch: ObservableObject {
    static let limit = 500

    struct Progress: Equatable {
        var done: Int
        var total: Int
    }

    @Published var query = "" { didSet { if query != oldValue { start() } } }
    /// In page order, from the page where the search started.
    @Published private(set) var hits: [SearchHit] = []
    /// The occurrence shown.
    @Published var current: SearchHit.ID?
    @Published private(set) var isSearching = false
    /// Scanned and handwritten pages being recognized.
    @Published private(set) var scanning: Progress?
    /// No page has any text.
    @Published private(set) var hasNoText = false

    private let session: NotebookSession
    private var text: DocumentText?
    private var task: Task<Void, Never>?
    /// Notebook page where the search starts from.
    var startPage = 0
    /// Shown first, once it is found.
    private var wanted: SearchHit.ID?

    init(session: NotebookSession) { self.session = session }

    var currentIndex: Int? { current.flatMap { id in hits.firstIndex { $0.id == id } } }

    /// Starts reading the documents, so that results are ready sooner.
    func open(at page: Int, query: String = "", showing hit: SearchHit.ID? = nil) {
        startPage = page
        text = DocumentText(package: session.url, isSecure: session.isSecure)
        wanted = hit
        if query.isEmpty { start() } else { self.query = query }
    }

    /// Clears the search and frees the documents and their text.
    func close() {
        text = nil
        query = ""
        start()
    }

    /// Pages were turned, added or removed. Occurrences found stay valid; a scan
    /// turned upright may have text that could not be read before.
    func pagesChanged() {
        if text != nil, hits.isEmpty { start() }
    }

    func next() { step(1) }
    func previous() { step(-1) }

    private func step(_ d: Int) {
        guard !hits.isEmpty else { return }
        current = hits[currentIndex.map { ($0 + d + hits.count) % hits.count } ?? 0].id
    }

    private func start() {
        task?.cancel()
        hits = []
        current = nil
        hasNoText = false
        isSearching = false
        scanning = nil
        guard let text else { return }
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        // Without a query the documents are only read.
        let q = DocumentText.isLongEnough(trimmed) ? trimmed : nil
        isSearching = q != nil
        // From the page in view to the end, then from the beginning: the nearest
        // results come first, also when there are more than `limit`.
        let all = session.info.pages
        let first = min(max(startPage, 0), all.count)
        let pages = (all[first...] + all[..<first]).filter(\.hasSearchableText)
        task = Task { [weak self] in
            // Wait for a pause in typing.
            try? await Task.sleep(for: .milliseconds(200))
            await self?.run(q, pages: pages, text: text)
        }
    }

    private func run(_ q: String?, pages: [PageInfo], text: DocumentText) async {
        var found: [Int: [SearchHit]] = [:]
        var count = 0, shown = 0
        var anyText = false, anyMissing = false
        var scans: [Int] = [], written: [Int] = []
        var lastUpdate = ContinuousClock.now

        for (rank, page) in pages.enumerated() {
            guard !Task.isCancelled else { return }
            guard count < Self.limit else { break }
            if !page.texts.isEmpty || !page.tables.isEmpty {
                anyText = true
                let hits = q.map { DocumentText.searchTexts(page, for: $0, limit: Self.limit - count) } ?? []
                if !hits.isEmpty {
                    found[rank] = hits
                    count += hits.count
                }
            }
            if page.ink != 0 {
                if let writing = await HandwritingReader.shared.known(page, of: session.info.id, isSecure: session.isSecure) {
                    if !writing.isEmpty { anyText = true }
                    let hits = q.map { writing.search($0, on: page, limit: Self.limit - count) } ?? []
                    if !hits.isEmpty {
                        found[rank, default: []] += hits
                        count += hits.count
                    }
                } else {
                    written.append(rank)
                }
            }
            guard let bg = page.background else { continue }
            switch await text.load(bg) {
            case .scan: scans.append(rank)
            case .missing: anyMissing = true
            case .ready:
                if !anyText { anyText = await text.hasText(bg) }
                guard let q else { continue }
                let hits = await text.search(page, for: q, limit: Self.limit - count)
                guard !hits.isEmpty else { continue }
                found[rank, default: []] += hits
                count += hits.count
                // The first result at once, the others in batches.
                if shown == 0 || ContinuousClock.now - lastUpdate > .milliseconds(100) {
                    guard !Task.isCancelled else { return }
                    show(found)
                    shown = count
                    lastUpdate = .now
                }
            }
        }
        guard !Task.isCancelled else { return }
        show(found)

        let unread = written.map { (rank: $0, isWritten: true) } + scans.map { (rank: $0, isWritten: false) }
        for (n, (rank, isWritten)) in unread.enumerated() {
            guard count < Self.limit else { break }
            scanning = Progress(done: n, total: unread.count)
            // Let a hot device cool down.
            while ProcessInfo.processInfo.thermalState.rawValue >= ProcessInfo.ThermalState.serious.rawValue, !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
            }
            guard !Task.isCancelled else { return }
            var hits: [SearchHit] = []
            if isWritten {
                // It may have been written on, or deleted, meanwhile.
                guard let page = session.info.pages.first(where: { $0.id == pages[rank].id }) else { continue }
                let writing = await HandwritingReader.shared.read(page, lines: session.core.inkLines(page.id), of: session.info.id, isSecure: session.isSecure)
                if !writing.isEmpty { anyText = true }
                if let q { hits = writing.search(q, on: page, limit: Self.limit - count) }
            } else if let bg = pages[rank].background {
                await text.recognize(bg)
                if !anyText { anyText = await text.hasText(bg) }
                if let q { hits = await text.search(pages[rank], for: q, limit: Self.limit - count) }
            }
            if q != nil {
                if !hits.isEmpty {
                    guard !Task.isCancelled else { return }
                    found[rank, default: []] += hits
                    count += hits.count
                    show(found)
                }
            }
            guard !Task.isCancelled else { return }
        }
        scanning = nil
        isSearching = false
        hasNoText = !anyText && !anyMissing && !pages.isEmpty
        // The one wanted is not there: any other.
        wanted = nil
        show(found)
    }

    private func show(_ found: [Int: [SearchHit]]) {
        let list = found.sorted { $0.key < $1.key }.flatMap(\.value)
        if hits.count != list.count { hits = list }
        guard current == nil, !list.isEmpty else { return }
        if let wanted, !list.contains(where: { $0.id == wanted }) { return }
        current = wanted ?? list.first?.id
        wanted = nil
    }
}
