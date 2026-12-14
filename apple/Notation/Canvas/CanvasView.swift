import Metal
import QuartzCore
import UIKit

enum ToolKind: String, CaseIterable {
    case pen, pencil, highlighter, eraser, lasso
}

/// Strokes copied with the lasso, as core JSON; kept on the system pasteboard
/// under a private type so they can be pasted into another notebook.
enum InkClipboard {
    static let pasteboardType = "design.tinyworkshop.notation.strokes"

    static var json: String? {
        get { UIPasteboard.general.data(forPasteboardType: pasteboardType).flatMap { String(data: $0, encoding: .utf8) } }
        set {
            if let newValue { UIPasteboard.general.setData(Data(newValue.utf8), forPasteboardType: pasteboardType) }
        }
    }

    static var hasContent: Bool { UIPasteboard.general.contains(pasteboardTypes: [pasteboardType]) }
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
    /// Where the lasso selection is on screen (canvas coordinates); nil when
    /// there is none or it is being dragged.
    func canvasView(_ canvas: CanvasView, selectionFrameChanged frame: CGRect?)
    /// A lasso tap on empty paper: offer Paste there (nil hides the offer).
    func canvasView(_ canvas: CanvasView, offerPasteAt point: CGPoint?)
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

/// Bottom strip of the zoom window: forwards Pencil input to the canvas
/// (mapped to the target box on the page) and holds the move buttons.
private final class ZoomPanelView: UIView {
    weak var canvas: CanvasView?
    let buttons = UIStackView()

    init(canvas: CanvasView) {
        self.canvas = canvas
        super.init(frame: .zero)
        backgroundColor = .clear
        isMultipleTouchEnabled = true
        let top = UIView()
        top.backgroundColor = UIColor.separator
        top.translatesAutoresizingMaskIntoConstraints = false
        addSubview(top)
        buttons.axis = .vertical
        buttons.spacing = 8
        buttons.translatesAutoresizingMaskIntoConstraints = false
        addSubview(buttons)
        for (symbol, label, action) in [("arrow.left", "Move left", #selector(CanvasView.zoomMoveLeft)),
                                         ("arrow.right", "Move right", #selector(CanvasView.zoomMoveRight)),
                                         ("return", "New line", #selector(CanvasView.zoomNewLine))] {
            var config = UIButton.Configuration.gray()
            config.image = UIImage(systemName: symbol)
            config.cornerStyle = .capsule
            let b = UIButton(configuration: config)
            b.accessibilityLabel = label
            b.addTarget(canvas, action: action, for: .touchUpInside)
            buttons.addArrangedSubview(b)
        }
        NSLayoutConstraint.activate([
            top.topAnchor.constraint(equalTo: topAnchor),
            top.leadingAnchor.constraint(equalTo: leadingAnchor),
            top.trailingAnchor.constraint(equalTo: trailingAnchor),
            top.heightAnchor.constraint(equalToConstant: 1),
            buttons.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),
            buttons.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { canvas?.inputBegan(touches, event, fromPanel: true) }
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
    var fingerDraws: Bool { UserDefaults.standard.bool(forKey: PencilSettings.fingerDrawsKey) }

    /// With finger drawing on, one finger draws and two fingers scroll.
    @objc private func settingsChanged() {
        let n = fingerDraws ? 2 : 1
        if scrollView.panGestureRecognizer.minimumNumberOfTouches != n {
            scrollView.panGestureRecognizer.minimumNumberOfTouches = n
        }
    }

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

    private enum SelectionDrag {
        case move
        case scale(anchor: CGPoint)
        case rotate(center: CGPoint)
    }

    private enum Gesture {
        case ink(page: Int)
        case erase(page: Int, last: CGPoint, partial: Bool, radius: CGFloat)
        case lasso(page: Int, points: [CGPoint])
        case transform(page: Int, drag: SelectionDrag, start: CGPoint)
    }

    // Lasso selection (the strokes live in the core).
    private var selectionPage: Int?
    private var selectionMesh: GPUMesh?
    private var selectionDirty = true
    private var selectionDragging = false
    private var lassoPath: (page: Int, points: [CGPoint])?
    /// Hovering Pencil: page and page point.
    private var hoverPoint: (page: Int, point: CGPoint)?
    private weak var activeTouch: UITouch?
    private var gesture: Gesture?

    // Zoom window: write large in a bottom panel, ink lands in a target box.
    static let zoomPanelHeight: CGFloat = 220
    /// Panel magnification relative to the page shown at fit-to-width.
    static let zoomFactor: CGFloat = 3
    private lazy var zoomPanel = ZoomPanelView(canvas: self)
    private(set) var zoomWindowOn = false
    /// Target box: page index and rectangle in page coordinates.
    private var zoomTarget = (page: 0, rect: CGRect.zero)
    /// The active gesture comes from the zoom panel.
    private var inputFromPanel = false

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

        NotificationCenter.default.addObserver(self, selector: #selector(settingsChanged),
                                               name: UserDefaults.didChangeNotification, object: nil)
        settingsChanged()

        // Pencil hover (and pointer hover): preview where and what the tool will draw.
        let hover = UIHoverGestureRecognizer(target: self, action: #selector(hovered(_:)))
        scrollView.addGestureRecognizer(hover)

        zoomPanel.isHidden = true
        addSubview(zoomPanel)
        // With the zoom window open, a one-finger tap on the page moves the target there.
        let targetTap = UITapGestureRecognizer(target: self, action: #selector(zoomTargetTap(_:)))
        targetTap.allowedTouchTypes = fingers
        scrollView.addGestureRecognizer(targetTap)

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
        refreshSelection()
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
        zoomPanel.frame = CGRect(x: 0, y: bounds.height - Self.zoomPanelHeight, width: bounds.width, height: Self.zoomPanelHeight)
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
        // Room to scroll the page above the zoom panel.
        let inset = UIEdgeInsets(top: 0, left: dx, bottom: zoomWindowOn ? Self.zoomPanelHeight : 0, right: dx)
        if scrollView.contentInset != inset { scrollView.contentInset = inset }
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { contentView }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        centerContent()
        render()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        render()
        reportSelectionFrame()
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
            if selectionPage == i {
                if selectionDirty {
                    selectionMesh = GPUMesh(session.core.selectionMesh(), device: renderer.device)
                    selectionDirty = false
                }
                if let m = selectionMesh { frame.draw(m, scale: scale, offset: off, ink: true) }
            }
        }
        frame.resetScissor()
        if let sp = selectionPage, sp < pages.count,
           let outline = GPUMesh(session.core.selectionOutlineMesh(zoom: z), device: renderer.device) {
            frame.draw(outline, scale: scale, offset: offset(sp), ink: false)
        }
        if let lasso = lassoPath, lasso.points.count > 1, lasso.page < pages.count,
           let path = GPUMesh(Core.polylineMesh(lasso.points + [lasso.points[0]], width: 1.5 / z, dash: 6 / z, gap: 4 / z,
                                                color: 0x5A5A5ECC), device: renderer.device) {
            frame.draw(path, scale: scale, offset: offset(lasso.page), ink: false)
        }
        if let h = hoverPoint, gesture == nil, h.page < pages.count, let preview = hoverPreview(at: h.point) {
            frame.draw(preview, scale: scale, offset: offset(h.page), ink: false)
        }
        if zoomWindowOn, zoomTarget.page < pages.count {
            let r = zoomTarget.rect
            let box = [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY),
                       CGPoint(x: r.minX, y: r.maxY), CGPoint(x: r.minX, y: r.minY)]
            if let m = GPUMesh(Core.polylineMesh(box, width: 1.5 / z, dash: 6 / z, gap: 4 / z, color: 0x0A84FFFF), device: renderer.device) {
                frame.draw(m, scale: scale, offset: offset(zoomTarget.page), ink: false)
            }
        }
        if let cursor = eraserCursor, cursor.page < pages.count, !inputFromPanel,
           let ring = GPUMesh(Core.ringMesh(x: Float(cursor.point.x), y: Float(cursor.point.y), radius: Float(cursor.radius),
                                            width: Float(1.5 / z), color: 0x5A5A5EFF), device: renderer.device) {
            frame.draw(ring, scale: scale, offset: offset(cursor.page), ink: false)
        }
        if zoomWindowOn { renderZoomPanel(frame, session: session, contentScale: s) }
        frame.commit()
    }

    /// The zoom panel: the target box of the page, magnified, at the bottom.
    private func renderZoomPanel(_ frame: Renderer.Frame, session: NotebookSession, contentScale s: CGFloat) {
        let i = zoomTarget.page
        guard i < pages.count else { return }
        let pr = zoomPanel.frame
        frame.setScissor(x: Double(pr.minX * s), y: Double(pr.minY * s), width: Double(pr.width * s), height: Double(pr.height * s))
        // Background behind the page.
        if let bg = GPUMesh(Core.polylineMesh([CGPoint(x: pr.minX, y: pr.midY), CGPoint(x: pr.maxX, y: pr.midY)],
                                              width: pr.height, dash: 0, gap: 0, color: 0xE8E8EBFF), device: renderer.device) {
            frame.draw(bg, scale: Float(s), offset: .zero, ink: false)
        }
        let mag = zoomMagnification
        let origin = zoomTarget.rect.origin
        let scale = Float(mag * s)
        let off = SIMD2<Float>(Float((pr.minX - origin.x * mag) * s), Float((pr.minY - origin.y * mag) * s))
        let page = pages[i]
        if templateMeshes[page.template] == nil {
            templateMeshes[page.template] = GPUMesh(Core.templateMesh(page.template), device: renderer.device)
        }
        if pageMeshes[page.id]?.revision != page.revision {
            pageMeshes[page.id] = (page.revision, GPUMesh(session.core.pageMesh(page.id), device: renderer.device))
        }
        if let t = templateMeshes[page.template] { frame.draw(t, scale: scale, offset: off, ink: false) }
        // Ink stays inside the page within the panel.
        let pageRect = CGRect(x: pr.minX - origin.x * mag, y: pr.minY - origin.y * mag,
                              width: Core.pageWidth * mag, height: Core.pageHeight * mag).intersection(pr)
        if pageRect.isNull { return }
        frame.setScissor(x: Double(pageRect.minX * s), y: Double(pageRect.minY * s),
                         width: Double(pageRect.width * s), height: Double(pageRect.height * s))
        if let mesh = pageMeshes[pages[i].id]?.mesh { frame.draw(mesh, scale: scale, offset: off, ink: true) }
        if activePage == i, let active = activeMesh { frame.draw(active, scale: scale, offset: off, ink: true) }
        frame.resetScissor()
        if let cursor = eraserCursor, inputFromPanel, cursor.page == i,
           let ring = GPUMesh(Core.ringMesh(x: Float(cursor.point.x), y: Float(cursor.point.y), radius: Float(cursor.radius),
                                            width: Float(1.5 / mag), color: 0x5A5A5EFF), device: renderer.device) {
            frame.draw(ring, scale: scale, offset: off, ink: false)
        }
    }

    // MARK: - Zoom window

    /// Screen points per page point in the zoom panel.
    private var zoomMagnification: CGFloat { fitZoom * Self.zoomFactor }

    func setZoomWindow(_ on: Bool) {
        guard on != zoomWindowOn else { return }
        zoomWindowOn = on
        zoomPanel.isHidden = !on
        if on {
            let size = CGSize(width: (bounds.width - 70) / zoomMagnification, height: Self.zoomPanelHeight / zoomMagnification)
            let page = max(0, min(shownPage, pages.count - 1))
            zoomTarget = (page, CGRect(origin: CGPoint(x: 30, y: 3 * 26 - size.height * 0.6), size: size))
            revealZoomTarget()
        }
        centerContent()
        setNeedsRender()
    }

    @objc fileprivate func zoomMoveLeft() { moveZoomTarget(dx: -0.65) }
    @objc fileprivate func zoomMoveRight() { moveZoomTarget(dx: 0.65) }

    @objc fileprivate func zoomNewLine() {
        var r = zoomTarget.rect
        r.origin.x = 30
        r.origin.y += 26
        if r.maxY > Core.pageHeight - 10, zoomTarget.page + 1 < pages.count {
            zoomTarget.page += 1
            r.origin.y = 3 * 26 - r.height * 0.6
        }
        r.origin.y = min(r.origin.y, Core.pageHeight - r.height)
        zoomTarget.rect = r
        revealZoomTarget()
        setNeedsRender()
    }

    /// Moves the box by a fraction of its width; past the right edge, wraps to a new line.
    private func moveZoomTarget(dx: CGFloat) {
        var r = zoomTarget.rect
        r.origin.x += r.width * dx
        if r.maxX > Core.pageWidth - 10 {
            zoomNewLine()
            return
        }
        r.origin.x = max(0, r.origin.x)
        zoomTarget.rect = r
        revealZoomTarget()
        setNeedsRender()
    }

    @objc private func zoomTargetTap(_ g: UITapGestureRecognizer) {
        guard zoomWindowOn else { return }
        let doc = g.location(in: contentView)
        guard let page = pageIndex(at: doc) else { return }
        let o = pageOrigin(page)
        var r = zoomTarget.rect
        r.origin = CGPoint(x: min(max(0, doc.x - o.x - r.width * 0.1), Core.pageWidth - r.width),
                           y: min(max(0, doc.y - o.y - r.height * 0.6), Core.pageHeight - r.height))
        zoomTarget = (page, r)
        setNeedsRender()
    }

    /// Keeps the target box visible above the panel.
    private func revealZoomTarget() {
        let o = pageOrigin(zoomTarget.page)
        let z = scrollView.zoomScale
        let r = zoomTarget.rect.offsetBy(dx: o.x, dy: o.y)
        let rect = CGRect(x: r.minX * z, y: r.minY * z, width: r.width * z, height: r.height * z).insetBy(dx: 0, dy: -40)
        scrollView.scrollRectToVisible(rect, animated: true)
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
        if inputFromPanel {
            let p = t.preciseLocation(in: zoomPanel)
            let m = zoomMagnification
            return CGPoint(x: zoomTarget.rect.minX + p.x / m, y: zoomTarget.rect.minY + p.y / m)
        }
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

    fileprivate func inputBegan(_ touches: Set<UITouch>, _ event: UIEvent?, fromPanel: Bool = false) {
        guard activeTouch == nil, let session, let t = touches.first(where: accepts) else { return }
        let tool = currentTool()
        let core = session.core
        inputFromPanel = fromPanel
        if fromPanel {
            guard tool.kind != .lasso, zoomTarget.page < pages.count else { return }
            beginGesture(tool, core: core, touch: t, page: zoomTarget.page)
            guard gesture != nil else { return }
        } else if tool.kind == .lasso, let drag = selectionDrag(for: t) {
            gesture = .transform(page: drag.page, drag: drag.drag, start: drag.start)
            selectionDragging = true
            delegate?.canvasView(self, selectionFrameChanged: nil)
        } else {
            guard let page = pageIndex(at: t.preciseLocation(in: contentView)) else {
                if tool.kind == .lasso { clearSelection() }
                return
            }
            beginGesture(tool, core: core, touch: t, page: page)
            guard gesture != nil else { return }
        }
        activeTouch = t
        // A resting palm or finger must not scroll the page while the Pencil is down.
        scrollView.panGestureRecognizer.isEnabled = false
        scrollView.pinchGestureRecognizer?.isEnabled = false
        ingest(t, event)
    }

    /// Screen points per page point where the current input happens.
    private var inputZoom: CGFloat { inputFromPanel ? zoomMagnification : scrollView.zoomScale }

    private func beginGesture(_ tool: ToolSelection, core: CoreNotebook, touch t: UITouch, page: Int) {
        delegate?.canvasView(self, offerPasteAt: nil)
        switch tool.kind {
        case .pen, .pencil, .highlighter:
            var style = tool.kind == .pen ? tool.penStyle : tool.kind == .pencil ? tool.pencilStyle : tool.highlighterStyle
            // Presets are sizes on screen: zoomed in, the stroke is finer on the
            // page, so details can be corrected precisely.
            style.width /= Float(inputZoom / fitZoom)
            guard core.beginStroke(page: pages[page].id, style: style) else { return }
            gesture = .ink(page: page)
            activePage = page
            holdAnchor = t.preciseLocation(in: self)
            lastMoveTime = t.timestamp
            snapTried = false
        case .eraser:
            core.beginGroup()
            let p = pagePoint(t, page: page)
            gesture = .erase(page: page, last: p, partial: tool.eraserPartial, radius: tool.eraserRadius / inputZoom)
        case .lasso:
            clearSelection()
            gesture = .lasso(page: page, points: [pagePoint(t, page: page)])
        }
    }

    fileprivate func inputMoved(_ touches: Set<UITouch>, _ event: UIEvent?) {
        guard let t = activeTouch, touches.contains(t) else { return }
        ingest(t, event)
    }

    fileprivate func inputEnded(_ touches: Set<UITouch>, _ event: UIEvent?, cancelled: Bool) {
        guard let t = activeTouch, touches.contains(t), let session else { return }
        ingest(t, event, predict: false)
        switch gesture {
        case .ink(let page):
            // A cancelled touch (system gesture) still keeps what was drawn.
            session.core.endStroke()
            activeMesh = nil
            activePage = nil
            // Zoom window: writing near the right edge moves the box on.
            if inputFromPanel {
                let end = pagePoint(t, page: page)
                let r = zoomTarget.rect
                if end.x > r.maxX - r.width * 0.2 { moveZoomTarget(dx: 0.65) }
            }
        case .erase:
            session.core.endGroup()
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                self.delegate?.canvasViewDidFinishErasing(self)
            }
            eraserCursor = nil
        case .lasso(let page, let points):
            lassoPath = nil
            let length = zip(points, points.dropFirst()).reduce(0) { $0 + hypot($1.1.x - $1.0.x, $1.1.y - $1.0.y) }
            if length * scrollView.zoomScale < 6 {
                // A tap: offer to paste here.
                if InkClipboard.hasContent { delegate?.canvasView(self, offerPasteAt: t.preciseLocation(in: self)) }
            } else if session.core.selectLasso(page: pages[page].id, points: points) > 0 {
                playSnapHaptic(at: t.preciseLocation(in: self))
            }
            refreshSelection()
        case .transform:
            session.core.commitSelection()
            selectionDragging = false
            refreshSelection()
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
        case .lasso(let page, var points):
            let minStep = 1 / scrollView.zoomScale
            for c in coalesced {
                let p = pagePoint(c, page: page)
                if let last = points.last, hypot(p.x - last.x, p.y - last.y) < minStep { continue }
                points.append(p)
            }
            self.gesture = .lasso(page: page, points: points)
            lassoPath = (page, points)
        case .transform(let page, let drag, let start):
            let p = pagePoint(coalesced.last ?? t, page: page)
            session.core.setSelectionTransform(Self.transform(drag, from: start, to: p))
            selectionDirty = true
        }
        render()
    }

    // MARK: - Hover

    @objc private func hovered(_ g: UIHoverGestureRecognizer) {
        let enabled = UserDefaults.standard.object(forKey: PencilSettings.hoverKey) as? Bool ?? true
        switch g.state {
        case .began, .changed:
            let doc = g.location(in: contentView)
            if enabled, let page = pageIndex(at: doc) {
                let o = pageOrigin(page)
                hoverPoint = (page, CGPoint(x: doc.x - o.x, y: doc.y - o.y))
            } else {
                hoverPoint = nil
            }
        default:
            hoverPoint = nil
        }
        setNeedsRender()
    }

    /// Eraser: its outline. Ink tools: a dot the size and color of the tip.
    private func hoverPreview(at p: CGPoint) -> GPUMesh? {
        let tool = currentTool()
        let z = scrollView.zoomScale
        let mesh: CoreMesh
        switch tool.kind {
        case .eraser:
            mesh = Core.ringMesh(x: Float(p.x), y: Float(p.y), radius: Float(tool.eraserRadius / z),
                                 width: Float(1.5 / z), color: 0x5A5A5EFF)
        case .lasso:
            return nil
        case .pen, .pencil, .highlighter:
            let style = tool.kind == .pen ? tool.penStyle : tool.kind == .pencil ? tool.pencilStyle : tool.highlighterStyle
            let width = CGFloat(style.width) / (z / fitZoom)
            let r = Float(max(width * 0.5, 1 / z))
            // A ring as wide as its radius is a filled disc.
            mesh = Core.ringMesh(x: Float(p.x), y: Float(p.y), radius: r * 0.5, width: r,
                                 color: (style.color & 0xFFFFFF00) | 0x99)
        }
        return GPUMesh(mesh, device: renderer.device)
    }

    // MARK: - Selection

    /// Which part of the selection frame the touch grabs, if any.
    private func selectionDrag(for t: UITouch) -> (page: Int, drag: SelectionDrag, start: CGPoint)? {
        guard let sp = selectionPage, sp < pages.count, let b = session?.core.selectionBounds else { return nil }
        let z = scrollView.zoomScale
        let p = pagePoint(t, page: sp)
        let pad = Core.selectionPadding / z
        let r = b.insetBy(dx: -pad, dy: -pad)
        let reach = Core.handleRadius * 2.2 / z
        let near = { (q: CGPoint) in hypot(p.x - q.x, p.y - q.y) < reach }
        let rotateHandle = CGPoint(x: r.midX, y: r.minY - Core.rotateHandleOffset / z)
        let corners = [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.minY),
                       CGPoint(x: r.maxX, y: r.maxY), CGPoint(x: r.minX, y: r.maxY)]
        if near(rotateHandle) { return (sp, .rotate(center: CGPoint(x: r.midX, y: r.midY)), p) }
        if let i = corners.firstIndex(where: near) { return (sp, .scale(anchor: corners[(i + 2) % 4]), p) }
        if r.contains(p) { return (sp, .move, p) }
        return nil
    }

    private static func transform(_ drag: SelectionDrag, from start: CGPoint, to p: CGPoint) -> CGAffineTransform {
        switch drag {
        case .move:
            return CGAffineTransform(translationX: p.x - start.x, y: p.y - start.y)
        case .scale(let a):
            let d0 = max(hypot(start.x - a.x, start.y - a.y), 0.01)
            let s = max(0.05, hypot(p.x - a.x, p.y - a.y) / d0)
            return CGAffineTransform(a: s, b: 0, c: 0, d: s, tx: a.x * (1 - s), ty: a.y * (1 - s))
        case .rotate(let c):
            var angle = atan2(p.y - c.y, p.x - c.x) - atan2(start.y - c.y, start.x - c.x)
            // Snap to 15° steps when close.
            let step = CGFloat.pi / 12
            if abs(angle - (angle / step).rounded() * step) < 0.05 { angle = (angle / step).rounded() * step }
            let (cs, sn) = (cos(angle), sin(angle))
            return CGAffineTransform(a: cs, b: sn, c: -sn, d: cs, tx: c.x - cs * c.x + sn * c.y, ty: c.y - sn * c.x - cs * c.y)
        }
    }

    /// Syncs with the core's selection (after lasso, edits, undo...).
    private func refreshSelection() {
        guard let session else { return }
        let id = session.core.selectionPage
        let index = id.flatMap { id in pages.firstIndex { $0.id == id } }
        for i in [selectionPage, index].compactMap({ $0 }) where i < pages.count {
            pageMeshes.removeValue(forKey: pages[i].id)
        }
        selectionPage = index
        selectionDirty = true
        reportSelectionFrame()
        setNeedsRender()
    }

    private func reportSelectionFrame() {
        guard !selectionDragging else { return }
        guard let sp = selectionPage, sp < pages.count, let b = session?.core.selectionBounds else {
            delegate?.canvasView(self, selectionFrameChanged: nil)
            return
        }
        let z = scrollView.zoomScale
        let o = pageOrigin(sp)
        let v = viewOrigin
        let pad = Core.selectionPadding
        let rect = CGRect(x: (o.x + b.minX) * z + v.x - pad, y: (o.y + b.minY) * z + v.y - pad,
                          width: b.width * z + 2 * pad, height: b.height * z + 2 * pad)
        delegate?.canvasView(self, selectionFrameChanged: rect)
    }

    func clearSelection() {
        guard let session, selectionPage != nil else { return }
        session.core.clearSelection()
        refreshSelection()
    }

    private func selectionEdited() {
        session?.didEdit()
        pages = session?.info.pages ?? pages
        refreshSelection()
        render()
    }

    func deleteSelection() {
        if session?.core.deleteSelection() == true { selectionEdited() }
    }

    func copySelection() {
        if let json = session?.core.copySelection() { InkClipboard.json = json }
    }

    func cutSelection() {
        copySelection()
        deleteSelection()
    }

    func duplicateSelection() {
        guard let session, let sp = selectionPage, let json = session.core.copySelection(),
              let b = session.core.selectionBounds else { return }
        session.core.paste(json: json, page: pages[sp].id, at: CGPoint(x: b.midX + 20, y: b.midY + 20))
        selectionEdited()
    }

    func recolorSelection(_ rgba: UInt32) {
        if session?.core.recolorSelection(rgba) == true { selectionEdited() }
    }

    /// Pastes the clipboard centred at a canvas point.
    func paste(at canvasPoint: CGPoint) {
        guard let session, let json = InkClipboard.json else { return }
        let doc = CGPoint(x: (canvasPoint.x - viewOrigin.x) / scrollView.zoomScale,
                          y: (canvasPoint.y - viewOrigin.y) / scrollView.zoomScale)
        guard let page = pageIndex(at: doc) else { return }
        let o = pageOrigin(page)
        session.core.clearSelection()
        session.core.paste(json: json, page: pages[page].id, at: CGPoint(x: doc.x - o.x, y: doc.y - o.y))
        selectionEdited()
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
        // Dashed and dotted lines.
        stroke(InkStyle(tool: .pen, color: 0x1E4FD8FF, width: 2, dash: .dashed), 300) { u in (60 + u * 240, 815 + 4 * sin(u * 6), 0.15, 1.1) }
        stroke(InkStyle(tool: .pen, color: 0xD2281EFF, width: 2.5, dash: .dotted), 300) { u in (320 + u * 240, 815 + 4 * sin(u * 6), 0.15, 1.1) }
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
        if UserDefaults.standard.bool(forKey: "selftestLasso") {
            // Lasso the green shapes, rotate them 15°, keep them selected.
            let lasso = [CGPoint(x: 425, y: 425), CGPoint(x: 580, y: 425), CGPoint(x: 580, y: 625), CGPoint(x: 425, y: 625)]
            _ = core.selectLasso(page: page, points: lasso)
            if let b = core.selectionBounds {
                let a = CGFloat.pi / 12, c = CGPoint(x: b.midX, y: b.midY)
                core.setSelectionTransform(CGAffineTransform(a: cos(a), b: sin(a), c: -sin(a), d: cos(a),
                                                             tx: c.x - cos(a) * c.x + sin(a) * c.y,
                                                             ty: c.y - sin(a) * c.x - cos(a) * c.y))
                core.commitSelection()
            }
            selectionEdited()
        }
    }
}
