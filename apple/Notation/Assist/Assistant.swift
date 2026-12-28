import Foundation
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// What assistants can do with the notebooks, the same for Siri and for the AI apps of
/// the Mac: find, read, make new ones and add text. Nothing that is there is changed or
/// deleted, and secure notebooks do not exist for them: `NotebookStore.notebooks` has none.
@MainActor
struct Assistant {
    static let siriKey = "notation.assist.siri"
    static let serverKey = "notation.assist.server"
    static var allowsSiri: Bool { UserDefaults.standard.bool(forKey: siriKey) }

    let store: NotebookStore
    init(_ store: NotebookStore = .shared) { self.store = store }

    struct Hit {
        var notebook: NotebookSummary
        /// From 1; nil: the title.
        var page: Int?
        var text: String
    }

    /// Waits for the notebooks to be read: the app can have been started just for this.
    func ready() async throws {
        store.start()
        for _ in 0..<200 where !store.isLoaded && store.missingFolder == nil { try await Task.sleep(for: .milliseconds(50)) }
        guard store.isLoaded else { throw CoreError(message: loc("The folder of the notebooks can not be reached now.")) }
        if isService { await store.catchUp() }
    }

    func notebook(_ id: String) async throws -> NotebookSummary {
        try await ready()
        guard var nb = store.notebooks.first(where: { $0.info.id == id }) else { throw CoreError(message: loc("There is no notebook with this id.")) }
        // The list can be a moment behind what was just added.
        if let open = store.openSession, open.url == nb.url { open.flush() }
        if let now = Core.summary(at: nb.url) { nb.info = now }
        return nb
    }

    /// Those whose title has every word of `query`, in a folder or in those inside it; the last changed first.
    func notebooks(matching query: String = "", in folder: String = "") async throws -> [NotebookSummary] {
        try await ready()
        let titles = LibrarySearch()
        titles.query = query
        let place = NotebookFolder(path: folder, color: "", symbol: "")
        return store.notebooks.filter { nb in
            (folder.isEmpty || place.contains(nb.info.folder)) && (query.isEmpty || titles.matches(nb.title))
        }
    }

    /// Titles, then what is written, typed, printed or scanned. Pages never read before take
    /// a while: after `wait` it answers with what was found, and `isComplete` is false.
    func search(_ query: String, limit: Int, wait: Duration = .seconds(20)) async throws -> (hits: [Hit], isComplete: Bool) {
        let titled = try await notebooks(matching: query)
        var hits = titled.map { Hit(notebook: $0, page: nil, text: $0.title) }
        let search = LibrarySearch()
        search.query = query
        search.start(in: store.notebooks)
        let end = ContinuousClock.now + wait
        while search.isSearching, ContinuousClock.now < end, !Task.isCancelled { try? await Task.sleep(for: .milliseconds(100)) }
        let isComplete = !search.isSearching
        search.pause()
        let byURL = Dictionary(store.notebooks.map { ($0.url, $0) }, uniquingKeysWith: { a, _ in a })
        for found in search.found {
            guard let nb = byURL[found.url] else { continue }
            hits += found.matches.map { Hit(notebook: nb, page: $0.page, text: $0.before + $0.match + $0.after) }
        }
        return (Array(hits.prefix(limit)), isComplete && hits.count <= limit)
    }

    /// Text of some pages (from 1). Handwriting is read with the system's recognition.
    func text(of nb: NotebookSummary, pages: ClosedRange<Int>) async -> [(number: Int, text: String)] {
        var out: [(Int, String)] = []
        for (i, page) in nb.info.pages.enumerated() where pages.contains(i + 1) {
            if Task.isCancelled { break }
            var parts = page.tables.map(\.plainText) + page.texts.map(\.text)
            if page.ink != 0, let writing = await HandwritingReader.shared.read(page, in: nb.url) {
                let lines = writing.lines.compactMap { $0.readings.first?.text }
                if !lines.isEmpty { parts.append(lines.joined(separator: "\n")) }
            }
            if let bg = page.background, let text = await DocumentIndex.shared.pageText(package: nb.url, background: bg) { parts.append(text) }
            out.append((i + 1, parts.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }.joined(separator: "\n\n")))
        }
        await HandwritingReader.shared.closeNotebook()
        return out
    }

    /// A page as it looks, as JPEG.
    func picture(of nb: NotebookSummary, page number: Int) async -> Data? {
        guard nb.info.pages.indices.contains(number - 1) else { return nil }
        let page = nb.info.pages[number - 1], url = nb.url
        return await Task.detached(priority: .userInitiated) {
            guard let core = try? CoreNotebook.open(at: url, device: Thumbnails.readerDevice) else { return nil }
            return Thumbnails.shared.render(core, page: page, package: url, pixelWidth: 1200, imageScale: 1)?.jpegData(compressionQuality: 0.8)
        }.value
    }

    // MARK: - Adding

    func create(title: String, text: String, folder: String) async throws -> NotebookSummary {
        try await ready()
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        // One of the folders there are, or a new one.
        var place = ""
        for name in folder.split(separator: "/").map(String.init) {
            guard NotebookFolder.depth(place) < NotebookFolder.maxDepth, let path = store.addFolder(name, in: place) else { break }
            place = path
        }
        guard let url = store.create(title: title.isEmpty ? loc("Untitled") : title, template: .blank, cover: CoverDraft.next, folder: place) else {
            throw CoreError(message: store.lastError ?? loc("The notebook could not be made."))
        }
        CoverDraft.advance()
        for _ in 0..<100 {
            if let nb = store.notebooks.first(where: { $0.url == url }) {
                guard !text.isEmpty else { return nb }
                try add(text, to: nb)
                var written = nb
                if let info = Core.summary(at: url) { written.info = info }
                return written
            }
            try await Task.sleep(for: .milliseconds(50))
        }
        throw CoreError(message: loc("The notebook was made, but it is not in the list yet."))
    }

    /// Adds text after everything there is; returns the pages it is on (from 1).
    @discardableResult
    func add(_ text: String, to nb: NotebookSummary, onNewPage: Bool = false) throws -> ClosedRange<Int> {
        let text = text.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .newlines)
        guard !text.isEmpty else { throw CoreError(message: loc("There is no text to add.")) }
        guard text.utf16.count <= 200_000 else { throw CoreError(message: loc("The text is too long: add it in parts.")) }
        var used: ClosedRange<Int>?
        try store.change(nb) { core in
            var left = Substring(text)
            var isFirst = true
            while !left.isEmpty {
                guard var page = core.info.pages.last else { throw CoreError(message: loc("The notebook has no pages.")) }
                let margin = min(48, page.paper.width * 0.1)
                // Under other text, but never over what is written or printed.
                let isFree = page.strokeCount == 0 && page.background == nil
                var y = margin
                if isFree, let lowest = (page.texts.flatMap(\.corners) + page.tables.flatMap(\.corners)).map(\.y).max() { y = max(y, lowest + 16) }
                func box(_ s: Substring) -> TextBoxInfo {
                    var b = TextBoxInfo(page: page.id, origin: CGPoint(x: margin, y: y), size: CGSize(width: page.paper.width - 2 * margin, height: 0),
                                        text: String(s), style: TextStyle(size: 14))
                    b.size.height = TextLayout(b).used.height
                    return b
                }
                let room = page.paper.height - margin
                var part = Self.start(of: left) { box($0).size.height + y <= room }
                if !isFree || (isFirst && onNewPage && page.isWritten) || part.isEmpty {
                    guard let id = core.addPage(after: page.id, template: nil), let new = core.info.pages.first(where: { $0.id == id }) else {
                        throw CoreError(message: loc("A page could not be added."))
                    }
                    (page, y) = (new, margin)
                    part = Self.start(of: left) { box($0).size.height + y <= room }
                    // A page smaller than a line: all of it, whatever it looks like.
                    if part.isEmpty { part = left }
                }
                guard core.addText(box(part)) != nil else { throw CoreError(message: loc("The text could not be added.")) }
                left = left[part.endIndex...].drop { $0 == "\n" || $0 == " " }
                isFirst = false
                let number = core.info.pages.count
                used = (used?.lowerBound ?? number)...number
            }
        }
        return used ?? 1...1
    }

    /// As much of a text as fits, up to the end of a line or at least of a word.
    private static func start(of text: Substring, fits: (Substring) -> Bool) -> Substring {
        if fits(text) { return text }
        func longest(_ ends: [Substring.Index]) -> Substring? {
            var (low, high) = (0, ends.count)
            while low < high {
                let mid = (low + high) / 2
                if fits(text[..<ends[mid]]) { low = mid + 1 } else { high = mid }
            }
            return low > 0 ? text[..<ends[low - 1]] : nil
        }
        let lines = longest(text.indices.filter { text[$0] == "\n" })
        // Rather a line cut in two than a page left half empty.
        if let lines, lines.count > 400 { return lines }
        return longest(text.indices.filter { text[$0].isWhitespace }) ?? lines ?? longest(Array(text.indices.dropFirst())) ?? text[..<text.startIndex]
    }
}
