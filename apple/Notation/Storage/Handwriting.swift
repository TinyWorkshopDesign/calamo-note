import CoreGraphics
import Foundation
import Vision

/// Handwriting of a page as text, in several readings: a word that one gets wrong
/// is often right in another, and a search looks in all of them.
struct PageWriting: Codable {
    struct Line: Codable {
        /// `InkLine.key` of what was read.
        var key: UInt64
        /// The best first; the words' places are on the page as shown.
        var readings: [ScannedText]
    }

    /// `PageInfo.ink` of what was read.
    var ink: UInt64
    var languages: [String]
    /// From the top of the page.
    var lines: [Line]

    var isEmpty: Bool { lines.allSatisfy { $0.readings.isEmpty } }

    /// Occurrences on `page`. A place found in several readings counts once.
    func search(_ query: String, on page: PageInfo, limit: Int) -> [SearchHit] {
        var hits: [SearchHit] = []
        func add(_ id: String, _ range: NSRange, in text: NSString, _ rects: [CGRect]) {
            let around = DocumentText.context(of: range, in: text)
            hits.append(SearchHit(id: "\(page.id)#w\(id)", pageID: page.id, turns: page.turns, rects: rects, pageSize: page.paper.size,
                                  before: around.before, match: text.substring(with: range), after: around.after))
        }
        // The best readings one after the other: for the text around, and what goes on in the next line.
        var starts: [Int] = [], joined = ""
        for line in lines {
            starts.append((joined as NSString).length)
            if let best = line.readings.first { joined += best.text + " " }
        }
        let whole = joined as NSString
        for (i, line) in lines.enumerated() {
            var found: [CGRect] = []
            for (n, reading) in line.readings.enumerated() {
                let text = reading.text as NSString
                for r in DocumentText.occurrences(of: query, in: text, limit: limit) {
                    guard hits.count < limit else { return hits }
                    let rects = reading.rects(for: r)
                    guard let place = rects.first, !found.contains(where: { Self.isSame($0, place) }) else { continue }
                    found.append(place)
                    let id = "\(line.key)-\(n)-\(r.location)"
                    if n == 0 {
                        add(id, NSRange(location: starts[i] + r.location, length: r.length), in: whole, rects)
                    } else {
                        add(id, r, in: text, rects)
                    }
                }
            }
        }
        guard query.contains(where: \.isWhitespace) else { return hits }
        for r in DocumentText.occurrences(of: query, in: whole, limit: limit) where hits.count < limit {
            var rects: [CGRect] = []
            for (i, line) in lines.enumerated() {
                guard let best = line.readings.first,
                      let part = r.intersection(NSRange(location: starts[i], length: (best.text as NSString).length)), part.length > 0 else { continue }
                rects += best.rects(for: NSRange(location: part.location - starts[i], length: part.length))
            }
            if rects.count > 1 { add("-\(r.location)", r, in: whole, rects) }
        }
        return hits
    }

    private static func isSame(_ a: CGRect, _ b: CGRect) -> Bool {
        min(a.maxX, b.maxX) - max(a.minX, b.minX) > min(a.width, b.width) * 0.5
    }
}

/// Reads handwriting with the system's on-device text recognition, line by line, at
/// low priority. Like that of scans, the text is kept in the caches folder of this
/// device; when a page changes only its new lines are read.
actor HandwritingReader {
    static let shared = HandwritingReader()

    private final class Known {
        let writing: PageWriting
        init(_ writing: PageWriting) { self.writing = writing }
    }

    private let known = NSCache<NSString, Known>()
    private var reading: [String: Task<PageWriting, Never>] = [:]
    /// The last notebook read from the library.
    private var opened: (package: URL, core: CoreNotebook)?
    private static let queue = DispatchQueue(label: "notation.handwriting", qos: .utility)

    private init() { known.countLimit = 400 }

    /// What was read before, if the page has not changed since.
    func known(_ page: PageInfo, of notebook: String, isSecure: Bool = false) -> PageWriting? {
        guard let last = last(page.id, of: notebook, isSecure: isSecure), last.ink == page.ink, last.languages == Self.languages else { return nil }
        return last
    }

    private func last(_ page: String, of notebook: String, isSecure: Bool) -> PageWriting? {
        let key = "\(isSecure)/\(notebook)/\(page)" as NSString
        if let k = known.object(forKey: key) { return k.writing }
        guard !isSecure, let url = Self.file(page, of: notebook),
              let data = try? Data(contentsOf: url),
              let writing = try? JSONDecoder().decode(PageWriting.self, from: data) else { return nil }
        known.setObject(Known(writing), forKey: key)
        return writing
    }

    /// Reads a page whose lines are given. It is finished once started, also if the
    /// search that asked for it is cancelled.
    func read(_ page: PageInfo, lines: [InkLine], of notebook: String, isSecure: Bool = false) async -> PageWriting {
        if let ready = known(page, of: notebook, isSecure: isSecure) { return ready }
        let id = "\(isSecure)/\(notebook)/\(page.id)/\(page.ink)"
        if let task = reading[id] { return await task.value }
        let before = last(page.id, of: notebook, isSecure: isSecure).flatMap { $0.languages == Self.languages ? $0 : nil }
        let task = Task { await Self.read(lines, ink: page.ink, before: before) }
        reading[id] = task
        let writing = await task.value
        reading[id] = nil
        known.setObject(Known(writing), forKey: "\(isSecure)/\(notebook)/\(page.id)" as NSString)
        // Text of secure notebooks stays in memory, until they are locked.
        if isSecure { return writing }
        if let file = Self.file(page.id, of: notebook), let data = try? JSONEncoder().encode(writing) {
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try? data.write(to: file, options: .atomic)
        }
        return writing
    }

    /// Reads a page of a notebook that is not open; nil if it is not there any more, or
    /// can not be read now.
    func read(_ page: PageInfo, in package: URL) async -> PageWriting? {
        if opened?.package != package || opened?.core.info.pages.first(where: { $0.id == page.id })?.ink != page.ink {
            opened = (try? CoreNotebook.open(at: package, device: Thumbnails.readerDevice)).map { (package, $0) }
        }
        guard let core = opened?.core, let now = core.info.pages.first(where: { $0.id == page.id }) else { return nil }
        // Text of a secure notebook must not get to the caches folder.
        guard let isSecure = try? Core.isSecure(package) else { return nil }
        return await read(now, lines: core.inkLines(now.id), of: core.info.id, isSecure: isSecure)
    }

    /// Forgets what is only in memory.
    func forgetMemory() { known.removeAllObjects() }

    /// Frees the notebook kept open for the next page.
    func closeNotebook() { opened = nil }

    // MARK: - Files

    private static func isValidName(_ name: String) -> Bool {
        !name.isEmpty && name != "." && name != ".." && !name.hasPrefix(".") && !name.contains("/") && !name.contains("\\") && !name.contains("\0")
    }

    private static func directory(_ notebook: String) -> URL? {
        let safe = notebook.replacingOccurrences(of: "/", with: "-")
        guard isValidName(safe) else { return nil }
        return FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("handwriting-1", isDirectory: true)
            .appendingPathComponent(safe, isDirectory: true)
    }

    private static func file(_ page: String, of notebook: String) -> URL? {
        guard isValidName(page), let dir = directory(notebook) else { return nil }
        return dir.appendingPathComponent("\(page).json")
    }

    /// Forgets the text of a deleted notebook.
    static func forget(notebook: String) {
        guard let dir = directory(notebook) else { return }
        try? FileManager.default.removeItem(at: dir)
    }

    // MARK: - Recognition

    private static let languages = ScanReader.languages(for: request())
    /// Height of letters in the image and width of the pen, in pixels. Each way of
    /// drawing a line gets different words right.
    private static let ways: [(height: CGFloat, pen: CGFloat)] = [(44, 4), (80, 7), (80, 14)]
    private static let maxWidth: CGFloat = 6000

    private static func request() -> VNRecognizeTextRequest {
        let r = VNRecognizeTextRequest()
        r.recognitionLevel = .accurate
        r.usesLanguageCorrection = true
        r.automaticallyDetectsLanguage = true
        return r
    }

    private static func read(_ lines: [InkLine], ink: UInt64, before: PageWriting?) async -> PageWriting {
        let old = Dictionary((before?.lines ?? []).map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
        return await withCheckedContinuation { done in
            queue.async {
                let read = lines.map { line in old[line.key] ?? .init(key: line.key, readings: autoreleasepool { readings(of: line) }) }
                done.resume(returning: PageWriting(ink: ink, languages: languages, lines: read))
            }
        }
    }

    private static func readings(of line: InkLine) -> [ScannedText] {
        var byWay: [[ScannedText]] = []
        for way in ways {
            guard let (image, region) = draw(line, height: way.height, pen: way.pen) else { continue }
            let request = request()
            request.recognitionLanguages = languages
            guard (try? VNImageRequestHandler(cgImage: image).perform([request])) != nil else { continue }
            // Words far apart come as separate pieces.
            let pieces = (request.results ?? []).sorted { $0.boundingBox.minX < $1.boundingBox.minX }.map { ($0.topCandidates(3), $0.boundingBox) }
            byWay.append((0..<3).map { rank in
                var text = ScannedText(text: "", words: [], lines: [0])
                for (candidates, box) in pieces {
                    guard let c = candidates.indices.contains(rank) ? candidates[rank] : candidates.first else { continue }
                    text.add(c, box: box, in: region)
                }
                return text
            })
        }
        // The first guesses of every way, then the second ones...
        var seen: Set<String> = []
        return (0..<3).flatMap { rank in byWay.map { $0[rank] } }.filter { !$0.text.isEmpty && seen.insert($0.text).inserted }
    }

    /// A line in black on white with a pen of constant width, and the part of the page it shows.
    private static func draw(_ line: InkLine, height: CGFloat, pen: CGFloat) -> (CGImage, CGRect)? {
        let points = line.strokes.joined()
        guard let first = points.first, line.height > 0 else { return nil }
        var region = CGRect(origin: first, size: .zero)
        for p in points { region = region.union(CGRect(origin: p, size: .zero)) }
        region = region.insetBy(dx: -line.height * 1.1, dy: -line.height * 1.1)
        let scale = min(height / line.height, maxWidth / region.width)
        // Gray is all recognition needs, at a quarter of the memory.
        guard let ctx = CGContext(data: nil, width: Int(region.width * scale), height: Int(region.height * scale), bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return nil }
        ctx.setFillColor(gray: 1, alpha: 1)
        ctx.fill(CGRect(x: 0, y: 0, width: ctx.width, height: ctx.height))
        ctx.translateBy(x: 0, y: CGFloat(ctx.height))
        ctx.scaleBy(x: scale, y: -scale)
        ctx.translateBy(x: -region.minX, y: -region.minY)
        ctx.setStrokeColor(gray: 0, alpha: 1)
        ctx.setLineWidth(pen / height * line.height)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        for stroke in line.strokes {
            guard let start = stroke.first else { continue }
            ctx.move(to: start)
            // A dot is a line to itself.
            for p in stroke.count == 1 ? stroke[...] : stroke.dropFirst() { ctx.addLine(to: p) }
            ctx.strokePath()
        }
        return ctx.makeImage().map { ($0, region) }
    }
}
