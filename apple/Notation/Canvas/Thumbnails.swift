import Metal
import UIKit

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
    private var templates: [PageTemplate: GPUMesh] = [:]

    /// Changes whenever the first page can look different.
    static func key(_ info: NotebookInfo) -> String {
        guard let p = info.pages.first else { return "empty" }
        return "\(p.id)|\(p.template.rawValue)|\(p.strokeCount)|\(info.modified)|\(info.pages.count)"
    }

    /// Thread safe; call off the main thread.
    func render(_ nb: CoreNotebook, info: NotebookInfo) -> UIImage? {
        guard let page = info.pages.first else { return nil }
        lock.lock()
        defer { lock.unlock() }
        guard let renderer else { return nil }
        let device = renderer.device
        let w = Self.pixelWidth
        let h = Int((CGFloat(w) * Core.pageHeight / Core.pageWidth).rounded())
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: Renderer.colorFormat, width: w, height: h, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        guard let target = device.makeTexture(descriptor: d),
              let frame = renderer.beginFrame(target: target, drawable: nil, clear: MTLClearColor(red: 1, green: 1, blue: 1, alpha: 1))
        else { return nil }
        let scale = Float(CGFloat(w) / Core.pageWidth)
        if templates[page.template] == nil {
            templates[page.template] = GPUMesh(Core.templateMesh(page.template), device: device)
        }
        if let t = templates[page.template] {
            frame.draw(t, scale: scale, offset: .zero, ink: false)
        }
        if let ink = GPUMesh(nb.pageMesh(page.id), device: device) {
            frame.draw(ink, scale: scale, offset: .zero, ink: true)
        }
        frame.commitAndWait()

        var bytes = [UInt8](repeating: 0, count: w * h * 4)
        target.getBytes(&bytes, bytesPerRow: w * 4, from: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0)
        let info = CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.noneSkipFirst.rawValue
        guard let provider = CGDataProvider(data: Data(bytes) as CFData),
              let cg = CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: w * 4,
                               space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGBitmapInfo(rawValue: info),
                               provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { return nil }
        return UIImage(cgImage: cg, scale: 2, orientation: .up)
    }
}
