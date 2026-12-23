import Combine
import Foundation
import PDFKit

/// One occurrence of the searched text on a notebook page.
struct SearchHit: Identifiable, Equatable {
    var id: Int
    var pageID: String
    /// One rectangle per line, in points from the top-left corner of the document
    /// page as displayed (`pageSize`), whatever paper it is fitted on.
    var rects: [CGRect]
    var pageSize: CGSize
    /// Text around the occurrence.
    var before: String
    var match: String
    var after: String
}

/// Text of a notebook's imported documents. Pages are read when first searched
/// and only their text is kept, so typing further searches memory.
actor DocumentText {
    private let package: URL
    private var documents: [String: PDFDocument] = [:]
    private var texts: [BackgroundInfo: String] = [:]
    /// Pages read from the open documents, which keep every page they have opened.
    private var pagesRead = 0

    init(package: URL) { self.package = package }

    struct PageResult {
        /// False if the page has no text (a scan) or its document is missing.
        var hasText: Bool
        var hits: [SearchHit]
    }

    /// Occurrences of `query` on a page, ignoring case, accents and line breaks.
    func search(_ page: PageInfo, for query: String, firstID: Int, limit: Int) -> PageResult {
        guard let bg = page.background, let text = text(bg), !text.isEmpty else { return PageResult(hasText: false, hits: []) }
        let ns = text as NSString
        var hits: [SearchHit] = []
        var from = 0
        while hits.count < limit, from < ns.length {
            let r = ns.range(of: query, options: [.caseInsensitive, .diacriticInsensitive], range: NSRange(location: from, length: ns.length - from))
            guard r.location != NSNotFound, r.length > 0 else { break }
            from = r.location + r.length
            guard let pdfPage = document(bg.asset)?.page(at: bg.page), let where_ = Self.rects(r, on: pdfPage) else { continue }
            let start = max(0, r.location - 32), end = min(ns.length, from + 48)
            let before = ns.rangeOfComposedCharacterSequences(for: NSRange(location: start, length: r.location - start))
            let after = ns.rangeOfComposedCharacterSequences(for: NSRange(location: from, length: end - from))
            hits.append(SearchHit(id: firstID + hits.count, pageID: page.id, rects: where_.rects, pageSize: where_.size,
                                  before: (start > 0 ? "…" : "") + ns.substring(with: before), match: ns.substring(with: r),
                                  after: ns.substring(with: after) + (end < ns.length ? "…" : "")))
        }
        return PageResult(hasText: true, hits: hits)
    }

    private func document(_ asset: String) -> PDFDocument? {
        if let d = documents[asset] { return d }
        let d = PDFDocument(url: package.appendingPathComponent(asset))
        documents[asset] = d
        return d
    }

    private func text(_ bg: BackgroundInfo) -> String? {
        if let t = texts[bg] { return t }
        // Start over with fresh documents now and then to release the pages read.
        if pagesRead >= 64 {
            documents.removeAll()
            pagesRead = 0
        }
        guard let doc = document(bg.asset) else { return nil }
        pagesRead += 1
        let t = autoreleasepool {
            // Same length as the original, so ranges still match the page.
            (doc.page(at: bg.page)?.string ?? "").replacingOccurrences(of: "\n", with: " ")
        }
        texts[bg] = t
        return t
    }

    private static func rects(_ range: NSRange, on page: PDFPage) -> (rects: [CGRect], size: CGSize)? {
        guard let selection = page.selection(for: range), let ref = page.pageRef else { return nil }
        let size = PdfAssets.pageSize(ref)
        let toDisplay = PdfAssets.displayTransform(ref)
        let rects: [CGRect] = selection.selectionsByLine().compactMap { line in
            let r = line.bounds(for: page).applying(toDisplay)
            // Text can lie outside the visible part of a cropped page.
            let shown = CGRect(x: r.minX, y: size.height - r.maxY, width: r.width, height: r.height)
                .intersection(CGRect(origin: .zero, size: size))
            return shown.isNull || shown.width < 1 || shown.height < 1 ? nil : shown
        }
        return rects.isEmpty ? nil : (rects, size)
    }
}

/// The search of an open notebook: runs in the background, page by page, and is
/// cancelled as soon as the text changes.
@MainActor
final class PageSearch: ObservableObject {
    static let limit = 500

    @Published var query = "" { didSet { if query != oldValue { start() } } }
    @Published private(set) var hits: [SearchHit] = []
    /// Index in `hits` of the occurrence shown.
    @Published var current: Int?
    @Published private(set) var isSearching = false
    /// The documents have no text at all (scans).
    @Published private(set) var hasNoText = false

    private let session: NotebookSession
    private var text: DocumentText?
    private var task: Task<Void, Never>?
    /// Notebook page where the search starts from.
    var startPage = 0

    init(session: NotebookSession) { self.session = session }

    /// Clears the search and frees the documents and their text.
    func close() {
        query = ""
        text = nil
    }

    func next() { step(1) }
    func previous() { step(-1) }

    private func step(_ d: Int) {
        guard !hits.isEmpty else { return }
        current = current.map { ($0 + d + hits.count) % hits.count } ?? 0
    }

    private func start() {
        task?.cancel()
        hits = []
        current = nil
        hasNoText = false
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard q.count > 1 || (!q.isEmpty && !q.utf8.allSatisfy { $0 < 128 }) else {
            isSearching = false
            return
        }
        isSearching = true
        let text = self.text ?? DocumentText(package: session.url)
        self.text = text
        // From the page in view to the end, then from the beginning: the nearest
        // results come first, also when there are more than `limit`.
        let all = session.info.pages
        let first = min(max(startPage, 0), all.count)
        let pages = (all[first...] + all[..<first]).filter { $0.background != nil }
        task = Task(priority: .userInitiated) { [weak self] in
            // Wait for a pause in typing.
            try? await Task.sleep(for: .milliseconds(200))
            var found: [SearchHit] = []
            var anyText = false
            var shown = 0
            var lastUpdate = ContinuousClock.now
            for page in pages {
                guard !Task.isCancelled else { return }
                let r = await text.search(page, for: q, firstID: found.count, limit: Self.limit - found.count)
                guard !Task.isCancelled else { return }
                anyText = anyText || r.hasText
                found += r.hits
                // The first result at once, the others in batches.
                if found.count > shown, shown == 0 || ContinuousClock.now - lastUpdate > .milliseconds(100) {
                    self?.show(found)
                    shown = found.count
                    lastUpdate = .now
                }
                if found.count >= Self.limit { break }
            }
            guard let self else { return }
            self.show(found)
            self.hasNoText = !anyText
            self.isSearching = false
        }
    }

    private func show(_ found: [SearchHit]) {
        if hits.count != found.count { hits = found }
        if current == nil, !found.isEmpty { current = 0 }
    }
}
