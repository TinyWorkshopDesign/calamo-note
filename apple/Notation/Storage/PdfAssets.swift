import CoreGraphics
import Foundation
import Metal

/// A page of an imported PDF as a notebook shows it.
struct DocumentPage {
    var ref: CGPDFPage
    /// Clockwise quarter turns, on top of the rotation set in the document.
    var turns: Int

    /// Size in points: crop box, turned.
    var size: CGSize {
        let box = ref.getBoxRect(.cropBox)
        let onSide = (abs(ref.rotationAngle) / 90 + Int32(turns)) % 2 == 1
        return onSide ? CGSize(width: box.height, height: box.width) : box.size
    }

    /// PDF page space to the page as shown (cropped and turned, origin at the
    /// bottom-left corner, `size` large).
    var toDisplay: CGAffineTransform {
        ref.getDrawingTransform(.cropBox, rect: CGRect(origin: .zero, size: size), rotate: Int32(turns * 90), preserveAspectRatio: true)
    }
}

/// Imported PDFs: copied once into the notebook package (`assets/<uuid>.pdf`),
/// opened on demand and drawn under the ink.
enum PdfAssets {
    static let directory = "assets"

    struct Imported {
        /// Package-relative path.
        var path: String
        /// Page sizes in points (crop box, rotation applied), one per document page.
        var sizes: [CGSize]
    }

    // MARK: - Import

    /// Copies a PDF into the package and reads its page sizes. Can wait for a
    /// file provider or for sync: call off the main thread.
    static func importPDF(from source: URL, into package: URL) throws -> Imported {
        let accessing = source.startAccessingSecurityScopedResource()
        defer { if accessing { source.stopAccessingSecurityScopedResource() } }
        let path = "\(directory)/\(UUID().uuidString).pdf"
        guard let dest = assetURL(path, in: package) else { throw CoreError(message: loc("The PDF could not be read.")) }
        var coordinationError: NSError?
        var result: Result<Imported, Error> = .failure(CoreError(message: loc("The PDF could not be read.")))
        NSFileCoordinator().coordinate(readingItemAt: source, options: .withoutChanges,
                                       writingItemAt: dest, options: .forReplacing,
                                       error: &coordinationError) { source, _ in
            result = Result {
                let sizes = try pageSizes(of: source)
                try store(source, as: path, in: package)
                return Imported(path: path, sizes: sizes)
            }
        }
        if let coordinationError { throw coordinationError }
        return try result.get()
    }

    /// Copies a file into a package, encrypted if it is a secure one.
    static func store(_ source: URL, as path: String, in package: URL) throws {
        if try Core.isSecure(package) { return try Core.addDocument(source, as: path, to: package) }
        guard let dest = assetURL(path, in: package) else { throw CoreError(message: loc("The PDF could not be read.")) }
        try FileManager.default.createDirectory(at: dest.deletingLastPathComponent(), withIntermediateDirectories: true)
        // A clone when both are on the same volume: no data is copied.
        try FileManager.default.copyItem(at: source, to: dest)
    }

    /// Validated URL for an asset strictly inside `<package>/assets/`, rejecting
    /// traversal components and symlinks.
    static func assetURL(_ path: String, in package: URL) -> URL? {
        let parts = path.split(separator: "/", omittingEmptySubsequences: false)
        guard parts.count == 2, parts[0] == directory else { return nil }
        let name = String(parts[1])
        guard !name.isEmpty, name != ".", name != "..", !name.hasPrefix("."), !name.contains("\\"), !name.contains("\0") else { return nil }
        // Standardizing a file URL can resolve the link before we inspect it.
        // Missing components are allowed for a new import.
        func accepts(_ item: URL, type: FileAttributeType) -> Bool {
            do {
                let attributes = try FileManager.default.attributesOfItem(atPath: item.path)
                return attributes[.type] as? FileAttributeType == type
            } catch CocoaError.fileReadNoSuchFile {
                return true
            } catch {
                return false
            }
        }
        let base = package.appendingPathComponent(directory, isDirectory: true)
        let url = base.appendingPathComponent(name, isDirectory: false)
        guard url.deletingLastPathComponent() == base,
              accepts(base, type: .typeDirectory), accepts(url, type: .typeRegular) else { return nil }
        return url
    }

    /// A document of a package, read from its file, or from memory if it is secure; nil
    /// also if it can not be told which.
    static func open<Document>(_ path: String, in package: URL, file: (URL) -> Document?, data: (Data) -> Document?) -> Document? {
        guard let isSecure = try? Core.isSecure(package) else { return nil }
        if isSecure { return Core.document(path, in: package).flatMap(data) }
        return assetURL(path, in: package).flatMap(file)
    }

    /// Removes an imported file that no page refers to (the import was abandoned).
    static func discard(_ imported: Imported, in package: URL) {
        guard let url = assetURL(imported.path, in: package) else { return }
        try? FileManager.default.removeItem(at: url)
    }

    private static func pageSizes(of url: URL) throws -> [CGSize] {
        guard let doc = CGPDFDocument(url as CFURL) else {
            throw CoreError(message: loc("This file is not a readable PDF."))
        }
        guard doc.isUnlocked else {
            throw CoreError(message: loc("This PDF is protected with a password."))
        }
        guard doc.numberOfPages > 0 else {
            throw CoreError(message: loc("This PDF has no pages."))
        }
        // One size per page, so that sizes and page numbers stay aligned.
        return (1...doc.numberOfPages).map { n in
            autoreleasepool {
                let size = doc.page(at: n).map { DocumentPage(ref: $0, turns: 0).size } ?? .zero
                return size.width > 0 && size.height > 0 ? size : PaperInfo.a4.size
            }
        }
    }

    // MARK: - Open documents

    /// Few documents stay open: each keeps its parsed fonts and images.
    private static let cache: NSCache<NSString, CGPDFDocument> = {
        let c = NSCache<NSString, CGPDFDocument>()
        c.countLimit = 3
        return c
    }()

    /// The page for a background, or nil if its document is missing or not
    /// downloaded yet (the download is requested; this never waits for it).
    static func page(package: URL, background: BackgroundInfo) -> DocumentPage? {
        document(background.asset, in: package)?.page(at: background.page + 1)
            .map { DocumentPage(ref: $0, turns: background.turns) }
    }

    /// Closes the documents, those of secure notebooks too.
    static func closeAll() { cache.removeAllObjects() }

    private static func document(_ path: String, in package: URL) -> CGPDFDocument? {
        guard let url = assetURL(path, in: package) else { return nil }
        let key = url.path as NSString
        if let d = cache.object(forKey: key) { return d }
        let values = try? url.resourceValues(forKeys: [.isUbiquitousItemKey, .ubiquitousItemDownloadingStatusKey])
        if values?.isUbiquitousItem == true, values?.ubiquitousItemDownloadingStatus == .notDownloaded {
            try? FileManager.default.startDownloadingUbiquitousItem(at: url)
            return nil
        }
        let opened = open(path, in: package, file: { CGPDFDocument($0 as CFURL) },
                          data: { CGDataProvider(data: $0 as CFData).flatMap { CGPDFDocument($0) } })
        guard let d = opened else { return nil }
        cache.setObject(d, forKey: key)
        return d
    }

    // MARK: - Drawing

    /// Canvas, thumbnails and export draw the same documents from different threads.
    private static let drawLock = NSLock()

    /// Draws a PDF page centered in `size`, as large as fits without distortion,
    /// in a context whose origin is bottom-left (Core Graphics bitmap and PDF
    /// contexts).
    static func draw(_ page: DocumentPage, size: CGSize, in ctx: CGContext) {
        let natural = page.size
        guard natural.width > 0, natural.height > 0 else { return }
        drawLock.lock()
        defer { drawLock.unlock() }
        ctx.saveGState()
        ctx.concatenate(fit(natural, in: size))
        ctx.concatenate(page.toDisplay)
        ctx.clip(to: page.ref.getBoxRect(.cropBox))
        ctx.drawPDFPage(page.ref)
        ctx.restoreGState()
    }

    /// Centers `natural` in `size`, as large as fits (origin at either corner).
    static func fit(_ natural: CGSize, in size: CGSize) -> CGAffineTransform {
        let scale = min(size.width / natural.width, size.height / natural.height)
        return CGAffineTransform(a: scale, b: 0, c: 0, d: scale, tx: (size.width - natural.width * scale) / 2,
                                 ty: (size.height - natural.height * scale) / 2)
    }

    static func cgColor(_ rgba: UInt32) -> CGColor {
        CGColor(srgbRed: CGFloat(rgba >> 24 & 0xFF) / 255, green: CGFloat(rgba >> 16 & 0xFF) / 255,
                blue: CGFloat(rgba >> 8 & 0xFF) / 255, alpha: 1)
    }

    /// BGRA bitmap context.
    static func bitmap(width: Int, height: Int) -> CGContext? {
        CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                  space: CGColorSpace(name: CGColorSpace.sRGB)!,
                  bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
    }

    /// Part of a page on its paper, as a texture. `region` is in page points
    /// from the top-left corner; only those pixels are allocated and drawn.
    static func texture(_ page: DocumentPage,paper: PaperInfo, region: CGRect, width: Int, height: Int, device: MTLDevice) -> MTLTexture? {
        guard width > 0, height > 0, width <= 16384, height <= 16384,
              let ctx = bitmap(width: width, height: height)
        else { return nil }
        ctx.setFillColor(cgColor(paper.color))
        ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        ctx.interpolationQuality = .medium
        ctx.scaleBy(x: CGFloat(width) / region.width, y: CGFloat(height) / region.height)
        ctx.translateBy(x: -region.minX, y: region.maxY - paper.height)
        draw(page, size: paper.size, in: ctx)
        return texture(of: ctx, device: device)
    }

    /// What was drawn in a context from `bitmap`.
    static func texture(of ctx: CGContext, device: MTLDevice) -> MTLTexture? {
        ctx.flush()
        let width = ctx.width, height = ctx.height
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: Renderer.colorFormat, width: width, height: height, mipmapped: false)
        d.storageMode = .shared
        d.usage = .shaderRead
        guard let pixels = ctx.data, let texture = device.makeTexture(descriptor: d) else { return nil }
        texture.replace(region: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0, withBytes: pixels, bytesPerRow: ctx.bytesPerRow)
        return texture
    }
}
