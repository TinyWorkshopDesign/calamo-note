import Metal
import QuartzCore
import UIKit

enum ToolKind: String, CaseIterable {
    case pen, pencil, highlighter, eraser
}

/// What the Pencil does right now.
struct ToolSelection: Equatable {
    var kind: ToolKind
    var penStyle: InkStyle
    var pencilStyle: InkStyle
    var highlighterStyle: InkStyle
    var eraserPartial: Bool
    /// Eraser radius in screen points (independent of zoom).
    var eraserRadius: CGFloat
}

@MainActor protocol CanvasViewDelegate: AnyObject {
    func canvasView(_ canvas: CanvasView, didShowPage index: Int)
    /// A Pencil double tap or squeeze; `location` is where the Pencil hovers
    /// (canvas coordinates), if known.
    /// Returns true if it did something (the Pencil Pro then gives haptic feedback).
    func canvasView(_ canvas: CanvasView, didReceive gesture: PencilGesture, at location: CGPoint?) -> Bool
    /// The Pencil lifted after erasing.
    func canvasViewDidFinishErasing(_ canvas: CanvasView)
}

private final class MetalLayerView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
}

/// Zoomed content of the scroll view, in document points. It receives the
/// Pencil touches (the scroll view's gestures only take finger touches).
private final class InkInputView: UIView {
    weak var canvas: CanvasView?
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { canvas?.inputBegan(touches, event) }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { canvas?.inputMoved(touches, event) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { canvas?.inputEnded(touches, event, cancelled: false) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { canvas?.inputEnded(touches, event, cancelled: true) }
}

private final class WeakDisplayLinkTarget: NSObject {
    weak var canvas: CanvasView?
    init(_ canvas: CanvasView) { self.canvas = canvas }
    @objc func tick(_ link: CADisplayLink) { canvas?.tick() }
}

/// The notebook canvas: pages stacked vertically in a scroll view (fingers pan
/// and pinch), drawn with Metal behind it; the Pencil draws and erases.
final class CanvasView: UIView, UIScrollViewDelegate, UIPencilInteractionDelegate {
    static let pageGap: CGFloat = 24
    static let sideMargin: CGFloat = 24
    static let clearColor = MTLClearColor(red: 0.91, green: 0.91, blue: 0.92, alpha: 1)

    weak var delegate: CanvasViewDelegate?
    var currentTool: () -> ToolSelection = {
        ToolSelection(kind: .pen, penStyle: InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2),
                      pencilStyle: InkStyle(tool: .pencil, color: 0x38383CFF, width: 2.4),
                      highlighterStyle: InkStyle(tool: .highlighter, color: 0xFFD60A66, width: 14),
                      eraserPartial: true, eraserRadius: 10)
    }
    /// Debug: let finger touches draw (for the simulator, which has no Pencil).
    var fingerDraws = UserDefaults.standard.bool(forKey: "fingerDraws")

    private let renderer: Renderer
    private let metalView = MetalLayerView()
    private let scrollView = UIScrollView()
    private let contentView = InkInputView()
    private var displayLink: CADisplayLink?
    private var needsRender = true

    private(set) var session: NotebookSession?
    private var pages: [PageInfo] = []
    private var templateMeshes: [PageTemplate: GPUMesh] = [:]
    private var pageMeshes: [String: (revision: UInt64, mesh: GPUMesh?)] = [:]
    private var activeMesh: GPUMesh?
    private var activePage: Int?
    private var eraserCursor: (page: Int, point: CGPoint, radius: CGFloat)?
    private var shownPage = -1
    private var fitZoom: CGFloat = 1

    private enum Gesture {
        case ink(page: Int)
        case erase(page: Int, last: CGPoint, partial: Bool, radius: CGFloat)
    }
    private weak var activeTouch: UITouch?
    private var gesture: Gesture?

    // Hold to snap: the Pencil resting still at the end of a stroke.
    static let holdDuration: CFTimeInterval = 0.55
    /// Movement (screen points) that still counts as holding still.
    static let holdTolerance: CGFloat = 3
    private var holdAnchor = CGPoint.zero
    private var lastMoveTime: CFTimeInterval = 0
    private var snapTried = false

    override init(frame: CGRect) {
        guard let renderer = Renderer() else { fatalError("Metal is not available") }
        self.renderer = renderer
        super.init(frame: frame)
        backgroundColor = UIColor(red: 0.91, green: 0.91, blue: 0.92, alpha: 1)

        let ml = metalView.metalLayer
        ml.device = renderer.device
        ml.pixelFormat = Renderer.colorFormat
        ml.framebufferOnly = true
        ml.isOpaque = true
        ml.maximumDrawableCount = 3
        metalView.isUserInteractionEnabled = false
        addSubview(metalView)

        scrollView.delegate = self
        scrollView.backgroundColor = .clear
        scrollView.delaysContentTouches = false
        scrollView.showsHorizontalScrollIndicator = false
        scrollView.contentInsetAdjustmentBehavior = .never
        scrollView.decelerationRate = .normal
        // Only fingers scroll and zoom; the Pencil goes to the content view.
        let fingers = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        scrollView.panGestureRecognizer.allowedTouchTypes = fingers
        scrollView.pinchGestureRecognizer?.allowedTouchTypes = fingers
        addSubview(scrollView)

        contentView.canvas = self
        contentView.backgroundColor = .clear
        contentView.isMultipleTouchEnabled = true
        scrollView.addSubview(contentView)

        let pencil = UIPencilInteraction()
        pencil.delegate = self
        addInteraction(pencil)

        // Two-finger tap undoes, three-finger tap redoes.
        for (count, action) in [(2, #selector(undoTap)), (3, #selector(redoTap))] {
            let tap = UITapGestureRecognizer(target: self, action: action)
            tap.numberOfTouchesRequired = count
            tap.allowedTouchTypes = fingers
            scrollView.addGestureRecognizer(tap)
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    deinit { displayLink?.invalidate() }

    // MARK: - Document

    func attach(_ session: NotebookSession) {
        self.session = session
        pageMeshes.removeAll()
        documentChanged()
    }

    /// Re-reads pages from the session (after undo, sync, page changes...).
    func documentChanged() {
        guard let session else { return }
        let old = pages.count
        pages = session.info.pages
        if pages.count != old { updateContentSize() }
        let live = Set(pages.map(\.id))
        pageMeshes = pageMeshes.filter { live.contains($0.key) }
        setNeedsRender()
        reportShownPage()
    }

    private var documentSize: CGSize {
        CGSize(width: Core.pageWidth + 2 * Self.sideMargin,
               height: Self.pageGap + CGFloat(max(pages.count, 1)) * (Core.pageHeight + Self.pageGap))
    }

    private func pageOrigin(_ i: Int) -> CGPoint {
        CGPoint(x: Self.sideMargin, y: Self.pageGap + CGFloat(i) * (Core.pageHeight + Self.pageGap))
    }

    private func pageIndex(at p: CGPoint) -> Int? {
        let i = Int(floor((p.y - Self.pageGap) / (Core.pageHeight + Self.pageGap)))
        guard i >= 0, i < pages.count else { return nil }
        let o = pageOrigin(i)
        guard p.x >= o.x, p.x <= o.x + Core.pageWidth, p.y >= o.y, p.y <= o.y + Core.pageHeight else { return nil }
        return i
    }

    /// Scrolls so page `index` starts at the top.
    func scrollToPage(_ index: Int, animated: Bool) {
        guard index >= 0, index < pages.count else { return }
        let z = scrollView.zoomScale
        var y = (pageOrigin(index).y - Self.pageGap / 2) * z
        y = min(y, max(0, scrollView.contentSize.height - scrollView.bounds.height))
        scrollView.setContentOffset(CGPoint(x: scrollView.contentOffset.x, y: y), animated: animated)
    }

    // MARK: - Layout

    override func layoutSubviews() {
        super.layoutSubviews()
        metalView.frame = bounds
        scrollView.frame = bounds
        let scale = window?.screen.nativeScale ?? UIScreen.main.nativeScale
        metalView.metalLayer.contentsScale = scale
        let size = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        if metalView.metalLayer.drawableSize != size {
            metalView.metalLayer.drawableSize = size
        }
        let newFit = bounds.width / documentSize.width
        if contentView.bounds.size == .zero {
            updateContentSize()
            fitZoom = newFit
            scrollView.minimumZoomScale = newFit * 0.5
            scrollView.maximumZoomScale = newFit * 6
            scrollView.zoomScale = newFit
        } else if abs(newFit - fitZoom) > 0.0001 {
            let relative = scrollView.zoomScale / fitZoom
            fitZoom = newFit
            scrollView.minimumZoomScale = newFit * 0.5
            scrollView.maximumZoomScale = newFit * 6
            scrollView.zoomScale = newFit * relative
        }
        centerContent()
        setNeedsRender()
    }

    private func updateContentSize() {
        let z = scrollView.zoomScale
        let size = documentSize
        contentView.transform = .identity
        contentView.frame = CGRect(origin: .zero, size: size)
        contentView.transform = CGAffineTransform(scaleX: z, y: z)
        contentView.frame.origin = .zero
        scrollView.contentSize = CGSize(width: size.width * z, height: size.height * z)
        centerContent()
    }

    private func centerContent() {
        let dx = max(0, (scrollView.bounds.width - scrollView.contentSize.width) / 2)
        let inset = UIEdgeInsets(top: 0, left: dx, bottom: 0, right: dx)
        if scrollView.contentInset != inset { scrollView.contentInset = inset }
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { contentView }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        centerContent()
        render()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        render()
        reportShownPage()
    }

    private func reportShownPage() {
        let z = scrollView.zoomScale
        let centerY = (scrollView.contentOffset.y + scrollView.bounds.height / 2) / z
        let i = max(0, min(pages.count - 1, Int(floor((centerY - Self.pageGap / 2) / (Core.pageHeight + Self.pageGap)))))
        if i != shownPage {
            shownPage = i
            delegate?.canvasView(self, didShowPage: i)
        }
    }

    // MARK: - Rendering

    override func didMoveToWindow() {
        super.didMoveToWindow()
        displayLink?.invalidate()
        displayLink = nil
        guard window != nil else { return }
        let link = CADisplayLink(target: WeakDisplayLinkTarget(self), selector: #selector(WeakDisplayLinkTarget.tick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        displayLink = link
        setNeedsRender()
    }

    func setNeedsRender() {
        needsRender = true
    }

    fileprivate func tick() {
        checkHold()
        if needsRender { render() }
    }

    /// Document point -> canvas point: p * zoom + origin.
    private var viewOrigin: CGPoint {
        CGPoint(x: contentView.frame.minX - scrollView.contentOffset.x,
                y: contentView.frame.minY - scrollView.contentOffset.y)
    }

    private func render() {
        guard window != nil, bounds.width > 0, !pages.isEmpty, let session else { return }
        guard let drawable = metalView.metalLayer.nextDrawable(),
              let frame = renderer.beginFrame(drawable: drawable, clear: Self.clearColor)
        else {
            needsRender = true
            return
        }
        needsRender = false
        let z = scrollView.zoomScale
        let s = metalView.metalLayer.contentsScale
        let origin = viewOrigin
        let visible = CGRect(x: -origin.x / z, y: -origin.y / z, width: bounds.width / z, height: bounds.height / z)
        let visiblePages = pages.indices.filter { i in
            let o = pageOrigin(i)
            return CGRect(x: o.x, y: o.y, width: Core.pageWidth, height: Core.pageHeight).insetBy(dx: -2, dy: -2).intersects(visible)
        }
        let scale = Float(z * s)
        func offset(_ i: Int) -> SIMD2<Float> {
            let o = pageOrigin(i)
            return SIMD2(Float((o.x * z + origin.x) * s), Float((o.y * z + origin.y) * s))
        }

        for i in visiblePages {
            let template = pages[i].template
            if templateMeshes[template] == nil {
                templateMeshes[template] = GPUMesh(Core.templateMesh(template), device: renderer.device)
            }
            if let mesh = templateMeshes[template] {
                frame.draw(mesh, scale: scale, offset: offset(i), ink: false)
            }
        }
        for i in visiblePages {
            let page = pages[i]
            let off = offset(i)
            frame.setScissor(x: Double(off.x), y: Double(off.y),
                             width: Double(Core.pageWidth * z * s), height: Double(Core.pageHeight * z * s))
            if pageMeshes[page.id]?.revision != page.revision {
                pageMeshes[page.id] = (page.revision, GPUMesh(session.core.pageMesh(page.id), device: renderer.device))
            }
            if let mesh = pageMeshes[page.id]?.mesh {
                frame.draw(mesh, scale: scale, offset: off, ink: true)
            }
            if activePage == i, let active = activeMesh {
                frame.draw(active, scale: scale, offset: off, ink: true)
            }
        }
        frame.resetScissor()
        if let cursor = eraserCursor, cursor.page < pages.count,
           let ring = GPUMesh(Core.ringMesh(x: Float(cursor.point.x), y: Float(cursor.point.y), radius: Float(cursor.radius),
                                            width: Float(1.5 / z), color: 0x5A5A5EFF), device: renderer.device) {
            frame.draw(ring, scale: scale, offset: offset(cursor.page), ink: false)
        }
        frame.commit()
    }

    /// Pencil held still at the end of a stroke: try to snap it to a shape.
    private func checkHold() {
        guard case .ink = gesture, !snapTried, let session,
              CACurrentMediaTime() - lastMoveTime > Self.holdDuration,
              UserDefaults.standard.object(forKey: PencilSettings.shapesKey) as? Bool ?? true
        else { return }
        snapTried = true
        if session.core.snapStroke() {
            activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
            playSnapHaptic(at: holdAnchor)
            render()
        }
    }

    // MARK: - Pencil input

    private func accepts(_ t: UITouch) -> Bool {
        t.type == .pencil || (fingerDraws && t.type == .direct)
    }

    private func pagePoint(_ t: UITouch, page: Int) -> CGPoint {
        let p = t.preciseLocation(in: contentView)
        let o = pageOrigin(page)
        return CGPoint(x: p.x - o.x, y: p.y - o.y)
    }

    private func sample(_ t: UITouch, page: Int) -> InkSample {
        let p = pagePoint(t, page: page)
        let isPencil = t.type == .pencil
        let pressure: Float = isPencil && t.maximumPossibleForce > 0 ? Float(t.force / t.maximumPossibleForce) : 0.12
        return InkSample(x: Float(p.x), y: Float(p.y), pressure: pressure,
                         altitude: isPencil ? Float(t.altitudeAngle) : .pi / 2,
                         azimuth: isPencil ? Float(t.azimuthAngle(in: contentView)) : 0,
                         timestamp: t.timestamp)
    }

    fileprivate func inputBegan(_ touches: Set<UITouch>, _ event: UIEvent?) {
        guard activeTouch == nil, let session, let t = touches.first(where: accepts),
              let page = pageIndex(at: t.preciseLocation(in: contentView)) else { return }
        let tool = currentTool()
        let core = session.core
        switch tool.kind {
        case .pen, .pencil, .highlighter:
            var style = tool.kind == .pen ? tool.penStyle : tool.kind == .pencil ? tool.pencilStyle : tool.highlighterStyle
            // Presets are sizes on screen: zoomed in, the stroke is finer on the
            // page, so details can be corrected precisely.
            style.width /= Float(scrollView.zoomScale / fitZoom)
            guard core.beginStroke(page: pages[page].id, style: style) else { return }
            gesture = .ink(page: page)
            activePage = page
            holdAnchor = t.preciseLocation(in: self)
            lastMoveTime = t.timestamp
            snapTried = false
        case .eraser:
            core.beginGroup()
            let p = pagePoint(t, page: page)
            gesture = .erase(page: page, last: p, partial: tool.eraserPartial, radius: tool.eraserRadius / scrollView.zoomScale)
        }
        activeTouch = t
        // A resting palm or finger must not scroll the page while the Pencil is down.
        scrollView.panGestureRecognizer.isEnabled = false
        scrollView.pinchGestureRecognizer?.isEnabled = false
        ingest(t, event)
    }

    fileprivate func inputMoved(_ touches: Set<UITouch>, _ event: UIEvent?) {
        guard let t = activeTouch, touches.contains(t) else { return }
        ingest(t, event)
    }

    fileprivate func inputEnded(_ touches: Set<UITouch>, _ event: UIEvent?, cancelled: Bool) {
        guard let t = activeTouch, touches.contains(t), let session else { return }
        ingest(t, event, predict: false)
        switch gesture {
        case .ink:
            // A cancelled touch (system gesture) still keeps what was drawn.
            session.core.endStroke()
            activeMesh = nil
            activePage = nil
        case .erase:
            session.core.endGroup()
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.delegate?.canvasViewDidFinishErasing(self)
            }
            eraserCursor = nil
        case nil:
            break
        }
        gesture = nil
        activeTouch = nil
        scrollView.panGestureRecognizer.isEnabled = true
        scrollView.pinchGestureRecognizer?.isEnabled = true
        session.didEdit()
        pages = session.info.pages
        render()
    }

    private func ingest(_ t: UITouch, _ event: UIEvent?, predict: Bool = true) {
        guard let session, let gesture else { return }
        var coalesced = event?.coalescedTouches(for: t) ?? []
        if coalesced.isEmpty { coalesced = [t] }
        switch gesture {
        case .ink(let page):
            for c in coalesced {
                let p = c.preciseLocation(in: self)
                if hypot(p.x - holdAnchor.x, p.y - holdAnchor.y) > Self.holdTolerance {
                    holdAnchor = p
                    lastMoveTime = c.timestamp
                }
            }
            session.core.addSamples(coalesced.map { sample($0, page: page) })
            let predicted = predict ? (event?.predictedTouches(for: t) ?? []) : []
            session.core.setPredicted(predicted.map { sample($0, page: page) })
            activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
        case .erase(let page, var last, let partial, let radius):
            var changed = false
            let id = pages[page].id
            for c in coalesced {
                let p = pagePoint(c, page: page)
                changed = session.core.erase(page: id, from: last, to: p, radius: radius, partial: partial) || changed
                last = p
            }
            self.gesture = .erase(page: page, last: last, partial: partial, radius: radius)
            eraserCursor = (page, last, radius)
            if changed {
                session.refreshInfo()
                pages = session.info.pages
            }
        }
        render()
    }

    // MARK: - Pencil double tap and squeeze

    @objc private func undoTap() { session?.undo() }
    @objc private func redoTap() { session?.redo() }

    /// Pencil Pro haptics (no effect on other Pencils).
    private lazy var feedback = UICanvasFeedbackGenerator(view: self)

    /// A tool or mode changed.
    func playToolHaptic(at point: CGPoint?) {
        feedback.pathCompleted(at: point ?? CGPoint(x: bounds.midX, y: bounds.midY))
    }

    /// Something snapped (shape, straight line).
    func playSnapHaptic(at point: CGPoint) {
        feedback.alignmentOccurred(at: point)
    }

    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveTap tap: UIPencilInteraction.Tap) {
        let at = tap.hoverPose?.location
        if delegate?.canvasView(self, didReceive: .doubleTap, at: at) == true { playToolHaptic(at: at) }
    }

    func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze) {
        let gesture: PencilGesture
        switch squeeze.phase {
        case .began: gesture = .squeezeBegan
        case .ended: gesture = .squeeze
        case .cancelled: gesture = .squeezeCancelled
        default: return
        }
        let at = squeeze.hoverPose?.location
        if delegate?.canvasView(self, didReceive: gesture, at: at) == true { playToolHaptic(at: at) }
    }

    // MARK: - Self test

    /// Launch with `-selftest YES`: draws synthetic handwriting-like strokes
    /// (pressure in the range measured on a real Pencil), a highlighter and a
    /// partial erase through the same core calls the Pencil uses.
    func drawSelfTest() {
        guard let session, !pages.isEmpty else { return }
        let core = session.core
        let page = pages[0].id
        let pen = InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2)
        var t = 0.0
        var azimuth = 0.0
        func stroke(_ style: InkStyle, _ n: Int, snap: Bool = false, _ f: (Double) -> (Double, Double, Double, Double)) {
            _ = core.beginStroke(page: page, style: style)
            var samples: [InkSample] = []
            for i in 0...n {
                let u = Double(i) / Double(n)
                let (x, y, p, alt) = f(u)
                t += 1.0 / 240
                samples.append(InkSample(x: Float(x), y: Float(y), pressure: Float(p), altitude: Float(alt), azimuth: Float(azimuth), timestamp: t))
            }
            core.addSamples(samples)
            if snap { _ = core.snapStroke() }
            core.endStroke()
        }
        // Cursive-like loops: pressure 0.01...0.23 with tapered ends.
        for row in 0..<4 {
            let y0 = 110.0 + Double(row) * 52
            stroke(pen, 480) { u in
                let x = 60 + u * 470 + 10 * sin(u * 70)
                let y = y0 - 14 * abs(sin(u * 35)) + 4 * cos(u * 70)
                let p = 0.01 + 0.22 * pow(sin(Double.pi * u), 0.6) * (0.75 + 0.25 * sin(u * 23))
                return (x, y, p, 1.05)
            }
        }
        // Pressure ramp, then tilt ramp.
        stroke(pen, 300) { u in (60 + u * 470, 340, 0.01 + 0.3 * u, 1.3) }
        stroke(InkStyle(tool: .pen, color: 0x1E4FD8FF, width: 2), 300) { u in (60 + u * 470, 380, 0.15, 1.5 - 1.1 * u) }
        stroke(InkStyle(tool: .pen, color: 0xD2281EFF, width: 3.5), 200) { u in
            (300 + 90 * cos(u * 2 * .pi * 1.5), 520 + 90 * sin(u * 2 * .pi * 1.5) * (1 - 0.4 * u), 0.05 + 0.15 * u, 1.2)
        }
        // Highlighter over the first line; ink must stay on top.
        stroke(InkStyle(tool: .highlighter, color: 0xFFD60A66, width: 14), 200) { u in (50 + u * 300, 104, 0.5, 1.2) }
        stroke(InkStyle(tool: .highlighter, color: 0x34C75966, width: 20), 200) { u in (250 + u * 250, 158 + 6 * sin(u * 9), 0.5, 1.2) }
        // One line per pen type and the pencil (light, firm, then tilted shading).
        let types: [(InkTool, UInt32, Float)] = [(.ballpoint, 0x1E4FD8FF, 2), (.fountain, 0x1C1C1EFF, 2.4),
                                                 (.brush, 0x1C1C1EFF, 2), (.pencil, 0x38383CFF, 2.4)]
        for (row, (tool, color, width)) in types.enumerated() {
            let y0 = 655.0 + Double(row) * 42
            stroke(InkStyle(tool: tool, color: color, width: width), 360) { u in
                let x = 60 + u * 300 + 10 * sin(u * 50)
                let y = y0 - 12 * abs(sin(u * 25)) + 4 * cos(u * 50)
                let p = 0.01 + 0.22 * pow(sin(Double.pi * u), 0.6) * (0.75 + 0.25 * sin(u * 23))
                return (x, y, p, 1.05)
            }
        }
        // Shading with the Pencil held flat, barrel towards the lower right
        // (right hand): the lead's contact ellipse makes wide, light strokes.
        azimuth = .pi / 4
        stroke(InkStyle(tool: .pencil, color: 0x38383CFF, width: 2.4), 400) { u in
            let x = 400 + u * 130
            let y = 660 + 120 * abs(sin(u * 10 * .pi / 2))
            return (x, y, 0.12, 0.3)
        }
        azimuth = 0
        // Hand-drawn rectangle and circle, snapped as after holding the Pencil still.
        let green = InkStyle(tool: .pen, color: 0x1E8C3AFF, width: 2)
        stroke(green, 400, snap: true) { u in
            let c = [(440.0, 440.0), (562.0, 444.0), (559.0, 522.0), (442.0, 518.0)]
            let x = u * 4, i = min(Int(x), 3), f = x - Double(i)
            let (a, b) = (c[i], c[(i + 1) % 4])
            return (a.0 + (b.0 - a.0) * f + 1.2 * sin(u * 90), a.1 + (b.1 - a.1) * f + 1.2 * cos(u * 70), 0.15, 1.1)
        }
        stroke(green, 300, snap: true) { u in
            (500 + 36 * cos(u * 2 * .pi) + sin(u * 40), 575 + 33 * sin(u * 2 * .pi), 0.15, 1.1)
        }
        // Partial erase through the middle of the second and third line.
        core.beginGroup()
        _ = core.erase(page: page, from: CGPoint(x: 420, y: 140), to: CGPoint(x: 440, y: 270), radius: 8, partial: true)
        core.endGroup()
        session.didEdit()
        documentChanged()
    }
}
