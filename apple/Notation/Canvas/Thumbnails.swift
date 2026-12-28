import Metal
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// Renders the first page of a notebook to an image with the same meshes and
/// renderer as the canvas, offscreen.
final class Thumbnails: @unchecked Sendable {
    static let shared = Thumbnails()
    /// Device id used to open notebooks read-only for the list (never written).
    static let readerDevice = "thumbnail-reader"
    /// Thumbnail width in pixels (cards are at most 220 pt wide at 2x).
    static let pixelWidth = 440

    private let lock = NSLock()
    private let renderer = Renderer()
    private var backgrounds: [String: GPUMesh] = [:]

    /// Changes whenever the picture in the list can look different.
    static func key(_ info: NotebookInfo) -> String {
        // The first page takes the place of a design this version does not know.
        if info.cover.isPhoto || Covers.design(info.cover.design) != nil { return "cover|\(info.cover.json)|\(info.title)" }
        guard let p = info.pages.first else { return "empty" }
        return "\(p.id)|\(p.template.rawValue)|\(p.strokeCount)|\(info.modified)|\(info.pages.count)|\(p.paper.width)x\(p.paper.height)|\(p.paper.color)"
    }

    /// Picture of a notebook for the list: its cover, or the first page.
    /// `complete` is false while a file it needs is not there. Thread safe; call off the main thread.
    func picture(_ nb: CoreNotebook, info: NotebookInfo, package: URL, width: Int = pixelWidth, allowFirstPage: Bool = true) -> (image: UIImage?, isCover: Bool, complete: Bool) {
        var complete = true
        if !info.cover.isFirstPage {
            let photo = info.cover.asset.map { package.appendingPathComponent($0) }
            let title = info.title.isEmpty ? loc("Untitled") : info.title
            if let cg = Covers.image(info.cover, title: title, notebook: info.id, photo: photo, width: width) {
                return (UIImage(cgImage: cg, scale: 2, orientation: .up), true, true)
            }
            // A design of a newer version, or a photo not downloaded yet: the first page meanwhile.
            complete = !info.cover.isPhoto
        }
        guard allowFirstPage else { return (nil, false, complete) }
        // Document not downloaded yet: draw it again at the next refresh.
        if let bg = info.pages.first?.background, PdfAssets.page(package: package, background: bg) == nil { complete = false }
        return (render(nb, info: info, package: package, width: width), false, complete)
    }

    /// First page of a notebook, for the list. Thread safe; call off the main thread.
    func render(_ nb: CoreNotebook, info: NotebookInfo, package: URL, width: Int = pixelWidth) -> UIImage? {
        guard let page = info.pages.first else { return nil }
        return render(nb, page: page, package: package, pixelWidth: width, imageScale: 2)
    }

    /// A page drawn offscreen with the canvas renderer, `pixelWidth` wide.
    /// `imageScale` sets the UIImage point size (pixels / scale). Thread safe.
    func render(_ nb: CoreNotebook, page: PageInfo, package: URL, pixelWidth w: Int, imageScale: CGFloat) -> UIImage? {
        guard let cg = renderCGImage(nb, page: page, package: package, pixelWidth: w) else { return nil }
        return UIImage(cgImage: cg, scale: imageScale, orientation: .up)
    }

    /// The whole page: paper (or imported document page) and ink.
    func renderCGImage(_ nb: CoreNotebook, page: PageInfo, package: URL, pixelWidth w: Int) -> CGImage? {
        guard let bg = page.background else { return renderInk(nb, page: page, pixelWidth: w, transparent: false) }
        guard let paper = Self.paperImage(package: package, background: bg, paper: page.paper, pixelWidth: w) else { return nil }
        return addInk(nb, page: page, to: paper)
    }

    /// An imported document page on its paper, without ink. Thread safe.
    static func paperImage(package: URL, background: BackgroundInfo, paper: PaperInfo, pixelWidth w: Int) -> CGImage? {
        let h = max(1, Int((CGFloat(w) * paper.height / paper.width).rounded()))
        guard let ctx = PdfAssets.bitmap(width: w, height: h) else { return nil }
        let size = CGSize(width: w, height: h)
        ctx.setFillColor(PdfAssets.cgColor(paper.color))
        ctx.fill(CGRect(origin: .zero, size: size))
        guard let pdfPage = PdfAssets.page(package: package, background: background) else { return nil }
        PdfAssets.draw(pdfPage, size: size, in: ctx)
        return ctx.makeImage()
    }

    /// The page's text and ink over `image`; pages with nothing written cost nothing.
    func addInk(_ nb: CoreNotebook, page: PageInfo, to image: CGImage) -> CGImage? {
        guard page.isWritten else { return image }
        guard let ctx = PdfAssets.bitmap(width: image.width, height: image.height) else { return nil }
        let rect = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        ctx.draw(image, in: rect)
        guard let ink = renderInk(nb, page: page, pixelWidth: image.width, transparent: true) else { return nil }
        ctx.draw(ink, in: rect)
        return ctx.makeImage()
    }

    /// The page's tables, text and ink with the canvas renderer: on its paper, or on a
    /// transparent background (premultiplied alpha) to lay over a document.
    func renderInk(_ nb: CoreNotebook, page: PageInfo, pixelWidth w: Int, transparent: Bool, texts: Bool = true) -> CGImage? {
        render(page, ink: nb.pageMesh(page.id), pixelWidth: w, transparent: transparent, texts: texts)
    }

    /// The same as `renderCGImage` with the ink already taken from the notebook, which is being
    /// written: only that has to be done where it is used. Call off the main thread.
    func render(page: PageInfo, ink: CoreMesh, package: URL, pixelWidth w: Int) -> CGImage? {
        guard let bg = page.background else { return render(page, ink: ink, pixelWidth: w, transparent: false, texts: true) }
        guard let paper = Self.paperImage(package: package, background: bg, paper: page.paper, pixelWidth: w) else { return nil }
        guard page.isWritten, let written = render(page, ink: ink, pixelWidth: w, transparent: true, texts: true),
              let ctx = PdfAssets.bitmap(width: paper.width, height: paper.height) else { return paper }
        for image in [paper, written] { ctx.draw(image, in: CGRect(x: 0, y: 0, width: paper.width, height: paper.height)) }
        return ctx.makeImage()
    }

    /// A stroke with the canvas renderer, on nothing: a sample of a tool. `scale`: pixels per point.
    func sample(_ samples: [InkSample], style: InkStyle, size: CGSize, scale: CGFloat) -> CGImage? {
        lock.lock()
        defer { lock.unlock() }
        let w = max(1, Int(size.width * scale)), h = max(1, Int(size.height * scale))
        guard let renderer, let ink = GPUMesh(Core.strokeMesh(samples, style: style), device: renderer.device) else { return nil }
        return draw(width: w, height: h, transparent: true, with: renderer) { $0.draw(ink, scale: Float(scale), offset: .zero, ink: true) }
    }

    /// The paper alone, with its ruling.
    func renderPaper(page: PageInfo, pixelWidth w: Int) -> CGImage? {
        render(page, ink: nil, pixelWidth: w, transparent: false, texts: false)
    }

    private func render(_ page: PageInfo, ink: CoreMesh?, pixelWidth w: Int, transparent: Bool, texts: Bool) -> CGImage? {
        lock.lock()
        defer { lock.unlock() }
        guard let renderer else { return nil }
        let device = renderer.device
        let paper = page.paper
        let h = max(1, Int((CGFloat(w) * paper.height / paper.width).rounded()))
        return draw(width: w, height: h, transparent: transparent, with: renderer) { frame in
            let scale = Float(CGFloat(w) / paper.width)
            let key = "\(page.template.rawValue)-\(paper.width)x\(paper.height)-\(paper.color)-\(paper.spacing)"
            if backgrounds[key] == nil {
                backgrounds[key] = GPUMesh(Core.paperMesh(page.template, paper), device: device)
            }
            if !transparent, let t = backgrounds[key] {
                frame.draw(t, scale: scale, offset: .zero, ink: false)
            }
            if texts, !page.texts.isEmpty || !page.tables.isEmpty {
                let rect = CGRect(origin: .zero, size: paper.size)
                let texture = TextDrawing.texture(region: rect, width: w, height: h, device: device) {
                    TableDrawing.draw(page.tables, paper: page.paper.color, in: $0)
                    TextDrawing.draw(page.texts, in: $0)
                }
                if let texture { frame.drawTexture(texture, rect: rect, at: PagePlacement(scale: scale, offset: .zero), overlay: true) }
            }
            if let ink, let ink = GPUMesh(ink, device: device) {
                frame.draw(ink, scale: scale, offset: .zero, ink: true)
            }
        }
    }

    private func draw(width w: Int, height h: Int, transparent: Bool, with renderer: Renderer, _ content: (Renderer.Frame) -> Void) -> CGImage? {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: Renderer.colorFormat, width: w, height: h, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        guard let target = renderer.device.makeTexture(descriptor: d),
              let frame = renderer.beginFrame(target: target, drawable: nil,
                                              clear: transparent ? MTLClearColor(red: 0, green: 0, blue: 0, alpha: 0)
                                                                 : MTLClearColor(red: 1, green: 1, blue: 1, alpha: 1))
        else { return nil }
        content(frame)
        frame.commitAndWait()

        var bytes = [UInt8](repeating: 0, count: w * h * 4)
        target.getBytes(&bytes, bytesPerRow: w * 4, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0)
        let info = CGBitmapInfo.byteOrder32Little.rawValue
            | (transparent ? CGImageAlphaInfo.premultipliedFirst.rawValue : CGImageAlphaInfo.noneSkipFirst.rawValue)
        guard let provider = CGDataProvider(data: Data(bytes) as CFData) else { return nil }
        return CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: w * 4,
                       space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: info),
                       provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }
}
