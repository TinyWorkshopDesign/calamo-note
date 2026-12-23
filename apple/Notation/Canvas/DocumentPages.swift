import Metal
import QuartzCore
import UIKit

/// Textures of the imported document pages on the canvas.
///
/// Every page near the view has one `base` texture of the whole page, at the
/// resolution of fit-to-width. When zoomed in past it, and only once the view is
/// at rest, a `detail` texture covers just the visible part at the exact screen
/// resolution. Memory is therefore bounded by the screen, not by the zoom or the
/// length of the document.
///
/// One rasterization runs at a time and the next one is chosen when it ends, from
/// what is visible then: pages flicked past are never queued up.
final class DocumentPages {
    /// A page in or next to the view.
    struct Item {
        var page: PageInfo
        /// Pixels per point at fit-to-width.
        var fitScale: CGFloat
        /// Pixels per point now, and the page's top-left corner in view pixels.
        var scale: CGFloat
        var origin: CGPoint
        var isVisible: Bool
    }

    struct Raster {
        var paper: PaperInfo
        /// Quarter turns of the page when it was drawn.
        var turns: Int
        /// Covered area in page points.
        var rect: CGRect
        /// Pixels per point.
        var scale: CGFloat
        var texture: MTLTexture
    }

    /// Largest base texture, in pixels (4 bytes each).
    private static let basePixels: CGFloat = 6_000_000
    /// Wait before asking again for a document that is not there yet.
    private static let retryDelay: TimeInterval = 3

    private struct Job {
        var id: String
        var background: BackgroundInfo
        var isDetail: Bool
        var paper: PaperInfo
        var rect: CGRect
        var scale: CGFloat
        var width: Int
        var height: Int
    }

    private let device: MTLDevice
    private let queue = DispatchQueue(label: "notation.pdf-raster", qos: .userInitiated)
    private var base: [String: Raster] = [:]
    private var detail: [String: Raster] = [:]
    private var retryAfter: [String: CFTimeInterval] = [:]
    private var isBusy = false
    /// Incremented by `reset`; results of older jobs are dropped.
    private var generation = 0
    /// Called on the main thread when there is something new to draw.
    var onChange: (() -> Void)?

    init(device: MTLDevice) { self.device = device }

    func reset() {
        generation += 1
        base.removeAll()
        detail.removeAll()
        retryAfter.removeAll()
        isBusy = false
    }

    /// What to draw for a page, in order. The base can be from before the page was
    /// turned (`turns`): it is shown turned until the new one is ready.
    func rasters(for page: PageInfo) -> [Raster] {
        [base[page.id], detail[page.id]].compactMap { $0 }
    }

    /// Drops what is no longer needed and starts the most useful missing raster.
    /// `items` are the pages to keep, most important first.
    func update(_ items: [Item], viewport: CGSize, atRest: Bool, package: URL) {
        let keep = Set(items.map(\.page.id))
        if base.keys.contains(where: { !keep.contains($0) }) { base = base.filter { keep.contains($0.key) } }
        for id in detail.keys {
            guard let item = items.first(where: { $0.page.id == id }), item.isVisible,
                  detail[id]?.paper == item.page.paper, detail[id]?.turns == item.page.background?.turns, needsDetail(item)
            else {
                detail[id] = nil
                continue
            }
        }
        guard !isBusy, let job = nextJob(items, viewport: viewport, atRest: atRest) else { return }
        start(job, package: package)
    }

    private func baseScale(_ item: Item) -> CGFloat {
        let p = item.page.paper
        // Zoomed out many pages are in view: a quarter of the memory each.
        let scale = item.scale < item.fitScale * 0.45 ? item.fitScale / 2 : item.fitScale
        return min(scale, (Self.basePixels / (p.width * p.height)).squareRoot())
    }

    private func needsDetail(_ item: Item) -> Bool { item.scale > baseScale(item) * 1.1 }

    private func nextJob(_ items: [Item], viewport: CGSize, atRest: Bool) -> Job? {
        let now = CACurrentMediaTime()
        let ready = items.filter { $0.page.background != nil && (retryAfter[$0.page.id] ?? 0) <= now }
        // Neighbours are prepared only when nothing is moving.
        for item in ready where item.isVisible || atRest {
            let p = item.page.paper, s = baseScale(item)
            if let have = base[item.page.id], have.paper == p, have.turns == item.page.background?.turns, abs(have.scale - s) < s * 0.1 { continue }
            return Job(id: item.page.id, background: item.page.background!, isDetail: false, paper: p,
                       rect: CGRect(origin: .zero, size: p.size), scale: s,
                       width: max(1, Int((p.width * s).rounded())), height: max(1, Int((p.height * s).rounded())))
        }
        guard atRest else { return nil }
        for item in ready where item.isVisible && needsDetail(item) {
            // Whole view pixels inside the page, so that texels and pixels coincide.
            let p = item.page.paper, o = item.origin, s = item.scale
            let x0 = max(0, o.x).rounded(.up), y0 = max(0, o.y).rounded(.up)
            let x1 = min(viewport.width, o.x + p.width * s).rounded(.down)
            let y1 = min(viewport.height, o.y + p.height * s).rounded(.down)
            guard x1 > x0, y1 > y0 else { continue }
            let rect = CGRect(x: (x0 - o.x) / s, y: (y0 - o.y) / s, width: (x1 - x0) / s, height: (y1 - y0) / s)
            if let have = detail[item.page.id], abs(have.scale - s) < s * 0.001,
               have.rect.insetBy(dx: -0.5 / s, dy: -0.5 / s).contains(rect) { continue }
            return Job(id: item.page.id, background: item.page.background!, isDetail: true, paper: p,
                       rect: rect, scale: s, width: Int(x1 - x0), height: Int(y1 - y0))
        }
        return nil
    }

    private func start(_ job: Job, package: URL) {
        isBusy = true
        let device = device, generation = generation
        queue.async { [weak self] in
            let texture: MTLTexture? = autoreleasepool {
                PdfAssets.page(package: package, background: job.background).flatMap {
                    PdfAssets.texture($0, paper: job.paper, region: job.rect, width: job.width, height: job.height, device: device)
                }
            }
            DispatchQueue.main.async {
                guard let self, self.generation == generation else { return }
                self.isBusy = false
                if let texture {
                    let raster = Raster(paper: job.paper, turns: job.background.turns, rect: job.rect, scale: job.scale, texture: texture)
                    if job.isDetail { self.detail[job.id] = raster } else { self.base[job.id] = raster }
                    self.retryAfter[job.id] = nil
                } else {
                    // Not synced yet, or unreadable: look again a little later.
                    self.retryAfter[job.id] = CACurrentMediaTime() + Self.retryDelay
                    DispatchQueue.main.asyncAfter(deadline: .now() + Self.retryDelay + 0.05) { self.onChange?() }
                }
                self.onChange?()
            }
        }
    }
}
