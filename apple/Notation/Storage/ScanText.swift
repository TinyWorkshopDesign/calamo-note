import CoreGraphics
import Foundation
import Vision

/// Text read from the image of a scanned page.
struct ScannedText: Codable {
    /// Lines joined by spaces.
    var text: String
    /// Six numbers per word: offset and length in `text` (UTF-16), then x, y,
    /// width and height in tenths of a point from the top-left corner of the page.
    var words: [Int32]
    /// Offset in `text` of each line.
    var lines: [Int32]

    /// Adds recognized text after a space. `box`: where all of it is, in an image of
    /// `region` of the page.
    mutating func add(_ found: VNRecognizedText, box whole: CGRect, in region: CGRect) {
        if !text.isEmpty { text += " " }
        let before = text.utf16.count, s = found.string
        for word in s.split(separator: " ") {
            let box = (try? found.boundingBox(for: word.startIndex..<word.endIndex))?.boundingBox ?? whole
            words += [Int32(before + s.utf16.distance(from: s.startIndex, to: word.startIndex)), Int32(word.utf16.count)]
            words += [region.minX + box.minX * region.width, region.minY + (1 - box.maxY) * region.height, box.width * region.width, box.height * region.height]
                .map { Int32(($0 * 10).rounded()) }
        }
        text += s
    }

    /// Rectangles covering a range of `text`, one per line.
    func rects(for range: NSRange) -> [CGRect] {
        var byLine: [Int: CGRect] = [:]
        for i in stride(from: 0, to: words.count - 5, by: 6) {
            let start = Int(words[i]), length = Int(words[i + 1])
            let from = max(range.location, start), to = min(NSMaxRange(range), start + length)
            guard from < to else { continue }
            var r = CGRect(x: Double(words[i + 2]) / 10, y: Double(words[i + 3]) / 10,
                           width: Double(words[i + 4]) / 10, height: Double(words[i + 5]) / 10)
            if to - from < length, r.width > r.height {
                // Part of a word: characters are taken as equally wide.
                let w = r.width / Double(length)
                r = CGRect(x: r.minX + w * Double(from - start), y: r.minY, width: w * Double(to - from), height: r.height)
            }
            let line = lines.lastIndex { $0 <= words[i] } ?? 0
            byLine[line] = byLine[line].map { $0.union(r) } ?? r
        }
        return byLine.sorted { $0.key < $1.key }.map(\.value)
    }
}

/// Reads scanned pages with the system's on-device text recognition, one at a
/// time at low priority. Results are kept in the caches folder of this device:
/// they can always be made again, so they are not part of the notebook.
enum ScanReader {
    private static let queue = DispatchQueue(label: "notation.scan-text", qos: .utility)
    /// Enough for small print (200 dpi on A4) without large bitmaps.
    private static let dpi: CGFloat = 200
    private static let maxPixels: CGFloat = 5_000_000

    /// Imported files never change and have unique names, so the name is enough.
    private static func directory(asset: String) -> URL? {
        let name = ((asset as NSString).lastPathComponent as NSString).deletingPathExtension
        guard !name.isEmpty, name != ".", name != "..", !name.hasPrefix("."), !name.contains("/"), !name.contains("\\"), !name.contains("\0") else { return nil }
        return FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("scan-text-1", isDirectory: true)
            .appendingPathComponent(name, isDirectory: true)
    }

    /// A page is read again once turned: text on its side is not recognized.
    private static func file(_ bg: BackgroundInfo) -> URL? {
        directory(asset: bg.asset)?.appendingPathComponent(bg.turns == 0 ? "\(bg.page).json" : "\(bg.page)-\(bg.turns * 90).json")
    }

    /// What was read before, if anything.
    static func cached(_ bg: BackgroundInfo) -> ScannedText? {
        guard let url = file(bg), let data = try? Data(contentsOf: url) else { return nil }
        return try? JSONDecoder().decode(ScannedText.self, from: data)
    }

    /// Forgets the text of a deleted document.
    static func forget(asset: String) {
        guard let dir = directory(asset: asset) else { return }
        try? FileManager.default.removeItem(at: dir)
    }

    /// Reads a page and keeps the result, but not of secure notebooks; nil if the document is missing or
    /// recognition failed (it can be tried again).
    static func read(package: URL, background bg: BackgroundInfo) async -> ScannedText? {
        await withCheckedContinuation { done in
            queue.async {
                let result = autoreleasepool { recognize(package: package, background: bg) }
                if let result, let identity = Core.identify(package), identity.vault == nil,
                   let url = file(bg), let data = try? JSONEncoder().encode(result) {
                    try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                    try? data.write(to: url, options: .atomic)
                }
                done.resume(returning: result)
            }
        }
    }

    /// The system's languages first, then English; others are detected.
    static func languages(for request: VNRecognizeTextRequest) -> [String] {
        let supported = (try? request.supportedRecognitionLanguages()) ?? []
        var out: [String] = []
        for wanted in Locale.preferredLanguages + ["en-US"] {
            let code = wanted.prefix(2)
            if let match = supported.first(where: { $0 == wanted }) ?? supported.first(where: { $0.hasPrefix(code) }), !out.contains(match) {
                out.append(match)
            }
        }
        return out
    }

    private static func recognize(package: URL, background bg: BackgroundInfo) -> ScannedText? {
        guard let page = PdfAssets.page(package: package, background: bg) else { return nil }
        let size = page.size
        guard size.width > 0, size.height > 0 else { return ScannedText(text: "", words: [], lines: []) }
        let scale = min(dpi / 72, (maxPixels / (size.width * size.height)).squareRoot())
        let pixels = CGSize(width: (size.width * scale).rounded(.up), height: (size.height * scale).rounded(.up))
        // Gray is all recognition needs, at a quarter of the memory.
        guard let ctx = CGContext(data: nil, width: Int(pixels.width), height: Int(pixels.height), bitsPerComponent: 8, bytesPerRow: 0,
                                  space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
        else { return nil }
        ctx.setFillColor(gray: 1, alpha: 1)
        ctx.fill(CGRect(origin: .zero, size: pixels))
        ctx.interpolationQuality = .high
        PdfAssets.draw(page, size: pixels, in: ctx)
        guard let image = ctx.makeImage() else { return nil }

        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.usesLanguageCorrection = true
        request.automaticallyDetectsLanguage = true
        request.recognitionLanguages = languages(for: request)
        do { try VNImageRequestHandler(cgImage: image).perform([request]) } catch { return nil }

        var out = ScannedText(text: "", words: [], lines: [])
        for line in request.results ?? [] {
            guard let best = line.topCandidates(1).first, !best.string.isEmpty else { continue }
            out.lines.append(Int32(out.text.isEmpty ? 0 : out.text.utf16.count + 1))
            out.add(best, box: line.boundingBox, in: CGRect(origin: .zero, size: size))
        }
        return out
    }
}
