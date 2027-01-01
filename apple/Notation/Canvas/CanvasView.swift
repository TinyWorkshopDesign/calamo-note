import Metal
import QuartzCore
import UIKit

enum ToolKind: String, CaseIterable {
    case pen, pencil, highlighter, eraser, lasso, text, table
    /// The arrow of the mouse.
    case select
}

/// Strokes and text boxes copied with the lasso, as core JSON; kept on the system pasteboard
/// under a private type so they can be pasted into another notebook.
enum InkClipboard {
    static let pasteboardType = "design.tinyworkshop.notation.strokes"

    /// Another one in tests, that must not take what the person copied.
    static var board = UIPasteboard.general
    private static var secureChangeCount: Int?

    static var json: String? {
        get { InkClipboard.board.data(forPasteboardType: pasteboardType).flatMap { String(data: $0, encoding: .utf8) } }
        set {
            if let newValue { put(newValue, isSecure: false) }
        }
    }

    static func put(_ json: String, isSecure: Bool) {
        let data = Data(json.utf8)
        if isSecure {
            InkClipboard.board.setItems([[pasteboardType: data]], options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
            secureChangeCount = InkClipboard.board.changeCount
        } else {
            InkClipboard.board.setData(data, forPasteboardType: pasteboardType)
            secureChangeCount = nil
        }
    }

    static func clearSecure() {
        if let count = secureChangeCount, InkClipboard.board.changeCount == count {
            InkClipboard.board.items = []
        }
        secureChangeCount = nil
    }

    static var hasContent: Bool { InkClipboard.board.contains(pasteboardTypes: [pasteboardType]) }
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
    /// For new text boxes.
    var textStyle = TextStyle()
}

/// How much room the table in use needs around the page.
enum TableState {
    case none, open, typing
    /// Typing, and cells can be taken.
    case formula
    var isTyping: Bool { self == .typing || self == .formula }
}

@MainActor protocol CanvasViewDelegate: AnyObject {
    func canvasView(_ canvas: CanvasView, didShowPage index: Int)
    /// A Pencil double tap or squeeze; `location` is where the Pencil hovers
    /// (canvas coordinates), if known.
    /// Returns true if it did something (the Pencil Pro then gives haptic feedback).
    func canvasView(_ canvas: CanvasView, didReceive gesture: PencilGesture, at location: CGPoint?) -> Bool
    /// The Pencil lifted after erasing.
    func canvasViewDidFinishErasing(_ canvas: CanvasView)
    /// The title above the first page was tapped.
    func canvasViewDidTapTitle(_ canvas: CanvasView)
    /// Drawing, scrolling, zooming or a tap started on the canvas.
    func canvasViewWasTouched(_ canvas: CanvasView)
    /// Where the lasso selection is on screen (canvas coordinates); nil when
    /// there is none or it is being dragged.
    func canvasView(_ canvas: CanvasView, selectionFrameChanged frame: CGRect?)
    /// A lasso tap on empty paper: offer Paste there (nil hides the offer).
    func canvasView(_ canvas: CanvasView, offerPasteAt point: CGPoint?)
    /// Hide Ruler was chosen in the ruler's menu.
    func canvasViewDidHideRuler(_ canvas: CanvasView)
    /// How the text being written (at the cursor) or selected looks; nil without any.
    func canvasView(_ canvas: CanvasView, textLookChanged look: TextLook?)
    /// A text box is being written.
    func canvasViewDidBeginText(_ canvas: CanvasView)
    func canvasViewDidEndText(_ canvas: CanvasView)
    /// A double click with the arrow opens a text box: the text tool is needed.
    func canvasViewWillWriteWithArrow(_ canvas: CanvasView)
    /// A right click selects: the arrow is needed.
    func canvasViewWillSelectWithArrow(_ canvas: CanvasView)
    /// A table is opened: its tool is needed.
    func canvasViewWillOpenTable(_ canvas: CanvasView)
    /// A table was opened, or closed, or its keyboard came or went.
    func canvasView(_ canvas: CanvasView, tableChanged state: TableState)
}

private final class MetalLayerView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    /// Called once before what changed goes to the screen, however many changes there were.
    var onLayout: () -> Void = {}

    override func layoutSubviews() {
        super.layoutSubviews()
        onLayout()
    }
}

/// Zoomed content of the scroll view, in document points. It receives the touches
/// of the mouse and of fingers that draw; those of the Pencil come from `PencilInput`.
private final class InkInputView: UIView {
    weak var canvas: CanvasView?

    /// The cells of the tables, which are only drawn, before what is really there.
    override var accessibilityElements: [Any]? {
        get { canvas?.tableElements.map { $0 + subviews.filter { !$0.isHidden } } }
        set {}
    }

    private func others(_ touches: Set<UITouch>) -> Set<UITouch>? {
        let others = touches.filter { $0.type != .pencil }
        return others.isEmpty ? nil : others
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = others(touches) { canvas?.inputBegan(t, event) }
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = others(touches) { canvas?.inputMoved(t, event) }
    }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = others(touches) { canvas?.inputEnded(t, event, cancelled: false) }
    }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let t = others(touches) { canvas?.inputEnded(t, event, cancelled: true) }
        canvas?.pencilTaken(touches)
    }
}

private final class WeakDisplayLinkTarget: NSObject {
    weak var canvas: CanvasView?
    init(_ canvas: CanvasView) { self.canvas = canvas }
    @objc func tick(_ link: CADisplayLink) { canvas?.tick() }
}

/// The notebook canvas: pages stacked vertically in a scroll view (fingers pan
/// and pinch), drawn with Metal behind it; the Pencil draws and erases.
final class CanvasView: UIView, TextEditing, UIScrollViewDelegate, UIPencilInteractionDelegate, UIGestureRecognizerDelegate {
    static let pageGap: CGFloat = 24
    static let sideMargin: CGFloat = 24
    /// Around the pages, and of the title.
    var deskColor = UIColor.systemGray6 { didSet { if deskColor != oldValue { updateDeskColor() } } }
    var titleColor = UIColor.label { didSet { if titleColor != oldValue { updateTitle() } } }
    /// White paper is drawn so, here and not in the notebook (0xRRGGBB); nil: white.
    var paperTone: UInt32? { didSet { if paperTone != oldValue { setNeedsRender() } } }
    /// The Pencil, or what stands for it, is on the page.
    var isDrawing: Bool { gesture != nil }
    private var clearColor = MTLClearColor()

    weak var delegate: CanvasViewDelegate?
    var currentTool: () -> ToolSelection = {
        ToolSelection(kind: .pen, penStyle: InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2),
                      pencilStyle: InkStyle(tool: .pencil, color: 0x38383CFF, width: 2.4),
                      highlighterStyle: InkStyle(tool: .highlighter, color: 0xFFD60A66, width: 14),
                      eraserPartial: true, eraserRadius: 10)
    }
    /// Not in a table, where fingers scroll and choose cells.
    var fingerDraws: Bool { PencilSettings.fingerDraws && currentTool().kind != .table }

    /// The mouse of an iPhone touches like a finger: with the arrow it selects.
    private var fingerSelects: Bool { traitCollection.userInterfaceIdiom == .phone && currentTool().kind == .select }

    /// When one finger draws or selects, two fingers scroll.
    @objc func settingsChanged() {
        let n = fingerDraws || fingerSelects ? 2 : 1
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
    /// Page backgrounds by template and paper.
    private var templateMeshes: [String: GPUMesh] = [:]
    /// Page rectangles in document points (pages can differ in size).
    private var pageFrames: [CGRect] = []
    /// Imported document pages (PDF) under the ink.
    private let documentPages: DocumentPages
    private let textRasters: TextRasters
    private let tableRasters: TableRasters
    private struct ViewportState: Equatable {
        var scale: CGFloat
        var origin: SIMD2<Float>
        var size: CGSize
    }
    private var viewportState: ViewportState?
    private var viewportChangedAt: CFTimeInterval = 0
    /// No scrolling or zooming for `restDelay`.
    private var viewportAtRest = false
    private static let restDelay: CFTimeInterval = 0.12
    private var pageMeshes: [String: (revision: UInt64, mesh: GPUMesh?)] = [:]
    private var activeMesh: GPUMesh?
    private var activePage: Int?
    private var eraserCursor: (page: Int, point: CGPoint, radius: CGFloat)?
    private var shownPage = -1
    private var fitZoom: CGFloat = 1
    /// Relative to fit-to-width: from several pages at once to small details.
    private static let zoomRange: ClosedRange<CGFloat> = 0.2...12
    /// Screen points per page point at fit-to-width (size presets are drawn at this scale).
    var fitScale: CGFloat { fitZoom }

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
        /// The text tool: a tap, or a drag of the text box where it started.
        case text(page: Int, start: CGPoint, box: TextBoxInfo?)
        /// The arrow from an empty place: an area to select.
        case area(page: Int, start: CGPoint, end: CGPoint, extends: Bool)
        /// The table tool: a tap or an area of cells or, from an empty place, a new table.
        case table(page: Int, start: CGPoint, id: String?, from: TablePlace?, moved: Bool)
    }

    /// The arrow is down on something: what a click there does, until it moves.
    private var click: (page: Int, point: CGPoint)?
    /// Screen points a click can move by.
    private static let clickSlack: CGFloat = 3
    /// How far from ink a click still takes it, in screen points.
    private var clickReach: CGFloat { (isMac ? 4 : 8) / scrollView.zoomScale }

    // Text boxes.
    private var editor: TextBoxEditor?
    /// A text box dragged with the text tool, where it is now.
    private var draggedText: TextBoxInfo?
    private var textSaveScheduled = false
    /// Height of the view covered by the keyboard.
    private var keyboardHeight: CGFloat = 0

    // Lasso selection (the strokes live in the core).
    private var selectionPage: Int?
    private var selectionMesh: GPUMesh?
    private var selectionDirty = true
    private var selectionDragging = false
    private var selectedTexts: Set<String> = []
    private var selectedTables: Set<String> = []
    /// Of the selection, until it is committed.
    private var selectionTransform = CGAffineTransform.identity
    private var lassoPath: (page: Int, points: [CGPoint])?
    /// Hovering Pencil: page and page point.
    private var hoverPoint: (page: Int, point: CGPoint)?
    /// The same in the view, also outside the pages.
    private var pointer: CGPoint?
    #if PENCIL_DIAGNOSTICS
    private var pencilStroke: NotebookSession.PencilStroke?
    // Transient only, to include the segment between coalesced batches.
    private var previousPencilPoint: CGPoint?
    private var pencilProbe: PencilProbe?
    private var hoverMS: Int?
    /// When the system took the Pencil from the view, the path until then and the recognizers there.
    private var taken: (ms: Int, length: Double, recognizers: [NotebookSession.PencilRecognizer])?

    private func pencilTakenFromView(_ t: UITouch) {
        guard let pencilStroke, taken == nil else { return }
        taken = (PencilTrace.ms(t.timestamp - touchBeganAt), pencilStroke.inputLength, pencilRecognizers(t))
    }
    /// Why the contact that is beginning has no ink, if it ends up without.
    private var noInk = PencilTrace.NoInk.refused
    /// The last finger or palm on the canvas. A scroll cancels its touches too.
    private var lastDirect: (time: TimeInterval, cancelled: Bool)?

    /// Where the last contact of the Pencil ended, in the window.
    private var previousPencil: (time: TimeInterval, point: CGPoint)?

    private func gap(_ t: UITouch) -> PencilTrace.Gap {
        let p = t.preciseLocation(in: nil)
        return .init(previousMS: previousPencil.map { PencilTrace.ms(t.timestamp - $0.time) },
                     distance: previousPencil.map { PencilTrace.int(hypot(p.x - $0.point.x, p.y - $0.point.y)) },
                     directMS: lastDirect.map { PencilTrace.ms(t.timestamp - $0.time) })
    }

    private func noteDirect(_ touches: Set<UITouch>, cancelled: Bool = false) {
        for t in touches where t.type == .direct { lastDirect = (t.timestamp, cancelled) }
    }

    private func directTouches(_ event: UIEvent?) -> [UITouch] {
        (event?.allTouches ?? []).filter { $0.type == .direct && $0.phase != .ended && $0.phase != .cancelled }
    }

    private func beginProbe(_ t: UITouch, _ event: UIEvent?, session: NotebookSession) {
        let start = PencilTrace.Start(
            sinceLaunchMS: PencilTrace.ms(t.timestamp - PencilTraceRecorder.shared.launchedAt),
            sinceOpenMS: PencilTrace.ms(t.timestamp - session.openedAt),
            contact: session.pencilCounts.began, backgrounds: session.pencilCounts.backgrounds ?? 0,
            edges: edges(t),
            zoom: (Double(scrollView.zoomScale / max(fitZoom, 0.0001)) * 100).rounded() / 100,
            zooming: scrollView.isZooming, dragging: scrollView.isDragging, gap: gap(t))
        var probe = PencilProbe(start: start, recognizers: (pencilStroke?.recognizersAtStart ?? []).map(\.label))
        probe.direct.atStart = directTouches(event).count
        if let lastDirect {
            probe.direct.sinceLastMS = PencilTrace.ms(t.timestamp - lastDirect.time)
            probe.direct.lastWasCancelled = lastDirect.cancelled
        }
        probe.place = place()
        pencilProbe = probe
    }

    /// From the left, top, right and bottom of the window.
    private func edges(_ t: UITouch) -> [Int] {
        let p = t.preciseLocation(in: nil), area = t.window?.bounds ?? .zero
        return [p.x, p.y, area.width - p.x, area.height - p.y].map { PencilTrace.int(Double($0)) }
    }

    private func place() -> PencilTrace.Place {
        guard let window, let scene = window.windowScene else { return .init() }
        let frame = window.convert(window.bounds, to: scene.screen.coordinateSpace), screen = scene.screen.bounds.size
        let whole = { (values: [CGFloat]) in values.map { PencilTrace.int(Double($0)) } }
        return .init(orientation: scene.effectiveGeometry.interfaceOrientation.rawValue,
                     window: whole([frame.minX, frame.minY, frame.width, frame.height]), screen: whole([screen.width, screen.height]),
                     fullScreen: whole([frame.width, frame.height]) == whole([screen.width, screen.height]), deferred: deferredEdges())
    }

    /// After a Pencil contact was handled.
    private func noteWithoutInk(_ t: UITouch, _ event: UIEvent?) {
        guard let session, !session.isSecure, pencilProbe?.start.contact != session.pencilCounts.began else { return }
        PencilTraceRecorder.shared.noInk(noInk, visit: session.traceVisit, number: session.pencilCounts.began,
                                         edges: edges(t), place: place(), direct: directTouches(event).count, gap: gap(t))
    }

    /// Of the view controller UIKit asks: from the root of the window to what covers it,
    /// then down its children.
    private func deferredEdges() -> Int {
        guard var c = window?.rootViewController else { return -1 }
        while let next = c.presentedViewController, !next.isBeingDismissed { c = next }
        while let next = c.childForScreenEdgesDeferringSystemGestures { c = next }
        return Int(c.preferredScreenEdgesDeferringSystemGestures.rawValue)
    }

    private func endProbe(_ stroke: NotebookSession.PencilStroke, _ t: UITouch, _ event: UIEvent?, session: NotebookSession) {
        guard var probe = pencilProbe else { return }
        probe.direct.atEnd = directTouches(event).count
        let hundredths = { (value: Double) in (value * 100).rounded() / 100 }
        PencilTraceRecorder.shared.finished(
            PencilTrace.Stroke(tool: stroke.tool, durationMS: stroke.durationMS, samples: stroke.samples, moves: stroke.moves,
                               inputLength: hundredths(stroke.inputLength), committedLength: stroke.committedLength.map(hundredths),
                               earlyLength: hundredths(probe.earlyLength), hoverMS: hoverMS, cancelled: stroke.cancelled,
                               snapped: stroke.snapped, direct: stroke.directContact, stale: probe.stale,
                               takenMS: taken?.ms, takenLength: taken.map { hundredths($0.length) }),
            probe: probe, visit: session.traceVisit, began: touchBeganAt, ended: t.timestamp,
            recognizersAtEnd: (stroke.recognizersAtEnd ?? []).map(\.label), inactive: stroke.inactiveAtEnd, detached: stroke.detachedAtEnd)
    }

    // Inspect only the recognizers UIKit associates with this contact. Class names
    // are diagnostic labels only. Never record instance descriptions or view text.
    private func pencilRecognizers(_ touch: UITouch) -> [NotebookSession.PencilRecognizer] {
        (touch.gestureRecognizers ?? []).map { g in
            let category: String
            if g === scrollView.panGestureRecognizer { category = "pan" }
            else if g === scrollView.pinchGestureRecognizer { category = "pinch" }
            else if fingerShortcuts.contains(g) { category = "fingerShortcut" }
            else if g is UIHoverGestureRecognizer { category = "hover" }
            else { category = "other" }

            let scope: String
            if let owner = g.view {
                if owner === contentView { scope = "content" }
                else if owner === ruler { scope = "ruler" }
                else if owner === scrollView { scope = "scroll" }
                else if owner === self { scope = "canvas" }
                else if owner is UIWindow { scope = "window" }
                else if self.isDescendant(of: owner) { scope = "ancestor" }
                else if owner.isDescendant(of: self) { scope = "descendant" }
                else { scope = "other" }
            } else { scope = "detached" }

            let state: String
            switch g.state {
            case .possible: state = "possible"
            case .began: state = "began"
            case .changed: state = "changed"
            case .ended: state = "ended"
            case .cancelled: state = "cancelled"
            case .failed: state = "failed"
            @unknown default: state = "unknown"
            }
            return NotebookSession.PencilRecognizer(
                className: String(describing: type(of: g)), scope: scope, category: category, state: state,
                cancelsTouchesInView: g.cancelsTouchesInView,
                pencilListed: g.allowedTouchTypes.contains(NSNumber(value: UITouch.TouchType.pencil.rawValue)))
        }
    }
    #endif
    private weak var activeTouch: UITouch?
    private var fingerShortcuts: [UIGestureRecognizer] = []
    private var touchBeganAt: TimeInterval = 0
    private var contactSamples = ContactSamples()
    /// A second finger this soon after the first one means scrolling, not writing.
    private static let secondFingerDelay: TimeInterval = 0.3
    private var gesture: Gesture?
    /// The eraser took something away since it touched the page.
    private var hasErased = false

    // Hold to snap: the Pencil resting still at the end of a stroke.
    static let holdDuration: CFTimeInterval = 0.55
    /// Movement (screen points) that still counts as holding still.
    static let holdTolerance: CGFloat = 3
    private var holdAnchor = CGPoint.zero
    // A coalesced batch may already be older than holdDuration at delivery.
    // Count stillness from receipt, or snapping can freeze a line halfway through.
    private var lastMotionReceived: CFTimeInterval = 0
    private var snapTried = false

    private let ruler = RulerView()
    /// Edge of the ruler that the stroke follows (document points), and where on it it started.
    private var inkGuide: (line: InkGuide, start: CGPoint)?

    override init(frame: CGRect) {
        guard let renderer = Renderer() else { fatalError("Metal is not available") }
        self.renderer = renderer
        documentPages = DocumentPages(device: renderer.device)
        textRasters = TextRasters(device: renderer.device)
        tableRasters = TableRasters(device: renderer.device)
        super.init(frame: frame)
        documentPages.onChange = { [weak self] in self?.setNeedsRender() }
        updateDeskColor()

        let ml = metalView.metalLayer
        ml.device = renderer.device
        ml.pixelFormat = Renderer.colorFormat
        ml.framebufferOnly = true
        ml.isOpaque = true
        ml.maximumDrawableCount = 3
        metalView.isUserInteractionEnabled = false
        metalView.onLayout = { [weak self] in if let self, needsRender { render() } }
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
        contentView.addGestureRecognizer(pencilInput())
        scrollView.addSubview(contentView)

        titleButton.addAction(UIAction { [weak self] _ in
            guard let self else { return }
            delegate?.canvasViewDidTapTitle(self)
        }, for: .touchUpInside)
        titleButton.accessibilityHint = loc("Renames the notebook")
        scrollView.addSubview(titleButton)

        let pencil = UIPencilInteraction()
        pencil.delegate = self
        addInteraction(pencil)

        NotificationCenter.default.addObserver(self, selector: #selector(settingsChanged),
                                               name: UserDefaults.didChangeNotification, object: nil)
        settingsChanged()

        // Pencil hover (and pointer hover): preview where and what the tool will draw.
        let hover = UIHoverGestureRecognizer(target: self, action: #selector(hovered(_:)))
        scrollView.addGestureRecognizer(hover)

        let mouse = UIHoverGestureRecognizer(target: self, action: #selector(mouseMoved(_:)))
        mouse.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
        scrollView.addGestureRecognizer(mouse)

        // Two-finger tap undoes, three-finger tap redoes.
        for (count, action) in [(2, #selector(undoTap)), (3, #selector(redoTap))] {
            let tap = UITapGestureRecognizer(target: self, action: action)
            tap.numberOfTouchesRequired = count
            tap.allowedTouchTypes = fingers
            fingerShortcuts.append(tap)
            scrollView.addGestureRecognizer(tap)
        }

        let touch = UITapGestureRecognizer(target: self, action: #selector(fingerTapped(_:)))
        touch.cancelsTouchesInView = false
        // The Pencil and the mouse go to the content view.
        touch.allowedTouchTypes = fingers
        fingerShortcuts.append(touch)
        scrollView.addGestureRecognizer(touch)

        // Imported pages are turned with two fingers, or from the menu of a right
        // click. (No context menu interaction: its long press would get in the way
        // of the Pencil held still.)
        let turn = UIRotationGestureRecognizer(target: self, action: #selector(turned(_:)))
        turn.allowedTouchTypes = fingers
        turn.delegate = self
        // On the Mac only from the menu: a pinch on the trackpad easily turns too.
        turn.isEnabled = !isMac
        if !isMac { fingerShortcuts.append(turn) }
        scrollView.addGestureRecognizer(turn)
        let click = UITapGestureRecognizer(target: self, action: #selector(secondaryClick(_:)))
        click.buttonMaskRequired = .secondary
        click.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)]
        scrollView.addGestureRecognizer(click)

        // Cells, from the one in use or for a formula. Anywhere else a finger scrolls.
        let cells = UIPanGestureRecognizer(target: self, action: #selector(cellsDragged(_:)))
        cells.allowedTouchTypes = fingers
        cells.maximumNumberOfTouches = 1
        cells.delegate = self
        cellPan = cells
        scrollView.addGestureRecognizer(cells)
        scrollView.panGestureRecognizer.require(toFail: cells)

        setUpRuler()
        NotificationCenter.default.addObserver(self, selector: #selector(keyboardMoved(_:)),
                                               name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(sceneLeft(_:)),
                                               name: UIScene.willDeactivateNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    deinit { displayLink?.invalidate() }

    // MARK: - Document

    func attach(_ session: NotebookSession) {
        self.session = session
        session.textEditing = self
        pageMeshes.removeAll()
        documentPages.reset()
        textRasters.removeAll()
        tableRasters.removeAll()
        documentChanged()
    }

    // MARK: - Search results

    private var searchHits: [String: [SearchHit]] = [:]
    private var currentHit: SearchHit.ID?
    /// Highlights of the pages drawn so far, with the page revision they were made for.
    private var searchMeshes: [String: (revision: UInt64, mesh: GPUMesh?)] = [:]

    /// Highlights occurrences over the imported pages, `current` more strongly.
    func showSearch(_ hits: [SearchHit], current: SearchHit.ID?) {
        guard !(hits.isEmpty && searchHits.isEmpty) else { return }
        searchHits = Dictionary(grouping: hits, by: \.pageID)
        currentHit = current
        searchMeshes.removeAll()
        setNeedsRender()
    }

    private func searchMesh(_ page: PageInfo) -> GPUMesh? {
        guard let hits = searchHits[page.id] else { return nil }
        if let m = searchMeshes[page.id], m.revision == page.revision { return m.mesh }
        let rects = hits.flatMap { hit in
            hit.rects(on: page).map { (rect: $0.insetBy(dx: -1, dy: -1), color: hit.id == currentHit ? UInt32(0xFF8A0080) : 0xFFD60A59) }
        }
        let mesh = GPUMesh(rects: rects, device: renderer.device)
        searchMeshes[page.id] = (page.revision, mesh)
        return mesh
    }

    /// Scrolls to an occurrence unless it is already well in view.
    func reveal(_ hit: SearchHit) {
        guard let i = pages.firstIndex(where: { $0.id == hit.pageID }), let onPage = hit.rects(on: pages[i]).first else { return }
        let z = scrollView.zoomScale, view = scrollView.bounds.size
        let o = pageOrigin(i)
        let r = CGRect(x: (o.x + onPage.minX) * z, y: (o.y + onPage.minY) * z, width: onPage.width * z, height: onPage.height * z)
        let now = scrollView.contentOffset
        // The lower part may be under the keyboard.
        let clear = CGRect(x: now.x, y: now.y + topInset + 20, width: view.width, height: view.height * 0.5 - topInset)
        guard !clear.contains(r) else { return }
        wasMoved = true
        var target = CGPoint(x: now.x, y: r.midY - max(view.height * 0.25, topInset + 40))
        if r.minX < now.x || r.maxX > now.x + view.width { target.x = r.midX - view.width / 2 }
        target = reachable(target)
        // Far away, jump: animating over many pages would only show them blank.
        scrollView.setContentOffset(target, animated: abs(target.y - now.y) < view.height * 2)
    }

    /// Re-reads pages from the session (after undo, sync, page changes...).
    func documentChanged() {
        guard let session else { return }
        let before = shownPages(), anchor = scrollAnchor(), zoom = scrollView.zoomScale
        pages = session.info.pages
        let frames = Self.layoutPages(pages)
        if frames != pageFrames {
            pageFrames = frames
            updateContentSize()
            setNeedsLayout()
            if let anchor, let i = pages.firstIndex(where: { $0.id == anchor.id }) {
                layoutIfNeeded()  // the fit-to-width zoom may change
                keep(anchor, on: i)
            }
        }
        settleTurnedPages(before, zoom: zoom)
        checkEditedText()
        tables?.refresh()
        updateTable()
        let live = Set(pages.map(\.id))
        pageMeshes = pageMeshes.filter { live.contains($0.key) }
        refreshSelection()
        setNeedsRender()
        reportShownPage()
    }

    /// Center of a page in the view.
    private func pageCenter(_ i: Int) -> CGPoint {
        let f = pageFrames[i], z = scrollView.zoomScale, o = viewOrigin
        return CGPoint(x: f.midX * z + o.x, y: f.midY * z + o.y)
    }

    /// A point of a page (from its center, in page points) and where it is in the view.
    private struct ScrollAnchor {
        var id: String
        var turns: Int
        var point: CGPoint
        var position: CGPoint
    }

    /// The center of the page in view or, zoomed in too far to see it, what is in
    /// the middle of the view.
    private func scrollAnchor() -> ScrollAnchor? {
        guard bounds.width > 0, pages.indices.contains(shownPage), pageFrames.count == pages.count else { return nil }
        let page = pages[shownPage], c = pageCenter(shownPage)
        var out = ScrollAnchor(id: page.id, turns: page.background?.turns ?? 0, point: .zero, position: c)
        if !bounds.contains(c) {
            let z = scrollView.zoomScale
            out.position = CGPoint(x: bounds.midX, y: bounds.midY)
            out.point = CGPoint(x: (bounds.midX - c.x) / z, y: (bounds.midY - c.y) / z)
        }
        return out
    }

    /// Scrolls so that the anchor is where it was, as far as the content allows.
    private func keep(_ anchor: ScrollAnchor, on i: Int) {
        wasMoved = true
        var p = anchor.point
        for _ in 0..<(((pages[i].background?.turns ?? 0) - anchor.turns + 4) % 4) { p = CGPoint(x: -p.y, y: p.x) }
        let z = scrollView.zoomScale, c = pageCenter(i), now = scrollView.contentOffset
        let offset = reachable(CGPoint(x: now.x + c.x + p.x * z - anchor.position.x, y: now.y + c.y + p.y * z - anchor.position.y))
        if abs(offset.x - now.x) > 0.5 || abs(offset.y - now.y) > 0.5 { scrollView.contentOffset = offset }
    }

    // MARK: - Turning pages

    /// How a page is drawn while it is being turned, on top of its rotation.
    private struct PageTurn {
        /// Clockwise.
        var angle: CGFloat = 0
        var scale: CGFloat = 1
        /// Of the page's center, in view points.
        var shift = CGPoint.zero
        /// When it started moving to its place; nil while fingers turn it.
        var settlingSince: CFTimeInterval?
    }

    private var pageTurns: [String: PageTurn] = [:]
    private static let settleDuration: CFTimeInterval = 0.3

    /// The page fingers are turning, and by how many quarter turns if they lift now.
    private var turningPage: (id: String, quarters: Int)?
    /// Zoom and position when two fingers started to turn; nil if they are zooming.
    private var turnStart: (zoom: CGFloat, offset: CGPoint)?
    /// Fingers that pinch also turn a little: it only counts from this angle.
    private static let turnThreshold: CGFloat = 20 * .pi / 180

    /// Two fingers turning: the imported page under them follows, then goes to the
    /// nearest quarter turn.
    @objc private func turned(_ g: UIRotationGestureRecognizer) {
        turn(g.state, angle: g.rotation, velocity: g.velocity, at: g.location(in: contentView))
    }

    private func turn(_ state: UIGestureRecognizer.State, angle raw: CGFloat, velocity: CGFloat, at point: CGPoint) {
        switch state {
        case .began:
            turnStart = (scrollView.zoomScale, scrollView.contentOffset)
        case .changed:
            if turningPage == nil { beginTurning(raw, at: point) }
            guard let turning = turningPage else { return }
            let start = Self.turnThreshold
            // Catches up with the fingers over the first degrees.
            let lag = start * max(0, 1 - (abs(raw) - start) / start)
            pageTurns[turning.id] = PageTurn(angle: raw < 0 ? min(0, raw + lag) : max(0, raw - lag))
            let quarters = Self.quarterTurns(raw)
            if quarters != turning.quarters {
                turningPage?.quarters = quarters
                turnFeedback.selectionChanged()
            }
            setNeedsRender()
        case .ended:
            endTurning(quarters: Self.quarterTurns(raw + velocity * 0.08))
        default:
            endTurning(quarters: 0)
        }
    }

    private lazy var turnFeedback = UISelectionFeedbackGenerator(view: self)

    /// A bit less than half way is enough to turn the page.
    private static func quarterTurns(_ angle: CGFloat) -> Int {
        let q = Int((abs(angle) / (.pi / 2) + 0.55).rounded(.down))
        return angle < 0 ? -q : q
    }

    private func beginTurning(_ angle: CGFloat, at point: CGPoint) {
        guard let start = turnStart, abs(angle) > Self.turnThreshold else { return }
        // The first clear movement decides: this one is a zoom.
        guard gesture == nil, (0.75...1.35).contains(scrollView.zoomScale / start.zoom) else {
            turnStart = nil
            return
        }
        guard let i = pageIndex(at: point), pages[i].background != nil else { return }
        // The page stays where it is: take back the little zoom and scroll so far.
        scrollView.panGestureRecognizer.isEnabled = false
        scrollView.pinchGestureRecognizer?.isEnabled = false
        scrollView.zoomScale = start.zoom
        scrollView.contentOffset = start.offset
        clearSelection()
        finishText()
        turningPage = (pages[i].id, 0)
        turnFeedback.prepare()
    }

    private func endTurning(quarters: Int) {
        turnStart = nil
        guard let turning = turningPage else { return }
        turningPage = nil
        scrollView.panGestureRecognizer.isEnabled = true
        scrollView.pinchGestureRecognizer?.isEnabled = true
        if quarters % 4 != 0, let session {
            session.rotatePage(turning.id, by: quarters)  // comes back in documentChanged
        } else {
            pageTurns[turning.id]?.angle.formRemainder(dividingBy: 2 * .pi)
            pageTurns[turning.id]?.settlingSince = CACurrentMediaTime()
        }
        setNeedsRender()
    }

    /// Pages in view with their rotation and center.
    private func shownPages() -> [(id: String, turns: Int, center: CGPoint)] {
        guard bounds.width > 0, pageFrames.count == pages.count else { return [] }
        let z = scrollView.zoomScale, o = viewOrigin
        let visible = CGRect(x: -o.x / z, y: -o.y / z, width: bounds.width / z, height: bounds.height / z)
        return pages.indices.filter { pageFrames[$0].intersects(visible) }.compactMap { i in
            pages[i].background.map { (pages[i].id, $0.turns, pageCenter(i)) }
        }
    }

    /// Pages turned since `before`, by fingers, a menu, undo or another device, are
    /// drawn as they were and move to their new place.
    private func settleTurnedPages(_ before: [(id: String, turns: Int, center: CGPoint)], zoom: CGFloat) {
        for old in before {
            guard let i = pages.firstIndex(where: { $0.id == old.id }), let turns = pages[i].background?.turns, turns != old.turns else { continue }
            var turn = pageTurns[old.id] ?? PageTurn()
            turn.angle = (turn.angle - CGFloat(turns - old.turns) * .pi / 2).remainder(dividingBy: 2 * .pi)
            turn.scale *= zoom / scrollView.zoomScale
            let c = pageCenter(i)
            turn.shift = CGPoint(x: old.center.x + turn.shift.x - c.x, y: old.center.y + turn.shift.y - c.y)
            turn.settlingSince = CACurrentMediaTime()
            pageTurns[old.id] = UIAccessibility.isReduceMotionEnabled ? nil : turn
        }
    }

    /// Turns as drawn now; those that are over are dropped.
    private func currentTurns() -> [String: PageTurn] {
        guard !pageTurns.isEmpty else { return [:] }
        let now = CACurrentMediaTime()
        pageTurns = pageTurns.filter { $0.value.settlingSince.map { now - $0 < Self.settleDuration } ?? true }
        return pageTurns.mapValues { t in
            guard let since = t.settlingSince else { return t }
            let left = pow(1 - (now - since) / Self.settleDuration, 3)
            return PageTurn(angle: t.angle * left, scale: 1 + (t.scale - 1) * left, shift: CGPoint(x: t.shift.x * left, y: t.shift.y * left))
        }
    }

    // MARK: - Menu of the right click

    /// Anchors the menu shown where the mouse was clicked.
    private lazy var menuAnchor: UIButton = {
        let b = UIButton(frame: .zero)
        b.showsMenuAsPrimaryAction = true
        b.preferredMenuElementOrder = .fixed
        b.isAccessibilityElement = false
        addSubview(b)
        sendSubviewToBack(b)
        return b
    }()

    /// The text being written has a menu of its own.
    @objc private func secondaryClick(_ g: UITapGestureRecognizer) {
        if let editor, editor.point(inside: g.location(in: editor), with: nil) { return }
        let p = g.location(in: self)
        if let tableOverlay, let at = tableOverlay.line(at: g.location(in: tableOverlay)) { return showLineMenu(columns: at.columns, at.line, at: p) }
        if currentTool().kind == .table, showCellMenu(at: p) { return }
        showMenu(at: p)
    }

    /// For what is there: a text box, a table or, with the tools that select, a stroke; else
    /// the page.
    private func showMenu(at point: CGPoint) {
        let doc = convert(point, to: contentView)
        guard let i = pageIndex(at: doc) else { return }
        finishText()
        let p = CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y)
        let text = text(at: p, page: i), selects = [.lasso, .select].contains(currentTool().kind)
        let table = text == nil ? table(at: p, page: i) : nil
        var groups: [UIMenu] = []
        if text != nil || table != nil || selects, takeForMenu(p, page: i, text: text, table: table) {
            groups = selectionMenu(text: text, table: table, at: doc)
        } else {
            if selects { clearSelection() }
            if canPasteHere {
                groups.append(UIMenu(options: .displayInline, children: [
                    UIAction(title: loc("Paste"), image: UIImage(systemName: "doc.on.clipboard")) { [weak self] _ in self?.pasteFromMenu(at: point) }]))
            }
            groups += rotationMenus(page: i)
        }
        if !groups.isEmpty { showMenu(UIMenu(children: groups), at: point) }
    }

    /// Selects what is at `p`, unless it is in the selection already.
    private func takeForMenu(_ p: CGPoint, page: Int, text: TextBoxInfo?, table: TableInfo?) -> Bool {
        guard let core = session?.core else { return false }
        if let text, selectionPage == page, selectedTexts.contains(text.id) { return true }
        if text == nil, table.map({ selectedTables.contains($0.id) }) ?? true, selectionPage == page, core.selectionBounds?.contains(p) == true { return true }
        if text != nil || table != nil, ![.lasso, .select].contains(currentTool().kind) { delegate?.canvasViewWillSelectWithArrow(self) }
        clearSelection()
        guard core.select(at: p, radius: clickReach, page: pages[page].id, extend: false) else { return false }
        refreshSelection()
        return true
    }

    private func pasteFromMenu(at point: CGPoint) {
        // Only the tools that select show what was pasted, to move it.
        if ![.lasso, .select].contains(currentTool().kind) { delegate?.canvasViewWillSelectWithArrow(self) }
        paste(at: point)
    }

    private func selectionMenu(text: TextBoxInfo?, table: TableInfo?, at doc: CGPoint) -> [UIMenu] {
        func item(_ title: String, _ symbol: String, _ attributes: UIMenuElement.Attributes = [], _ run: @escaping (CanvasView) -> Void) -> UIAction {
            UIAction(title: title, image: UIImage(systemName: symbol), attributes: attributes) { [weak self] _ in if let self { run(self) } }
        }
        let edits = UIMenu(options: .displayInline, children: [
            item(loc("Cut"), "scissors") { $0.cutSelection() }, item(loc("Copy"), "doc.on.doc") { $0.copySelection() },
            item(loc("Duplicate"), "plus.square.on.square") { $0.duplicateSelection() },
            item(loc("Delete"), "trash", .destructive) { $0.deleteSelection() }])
        edits.preferredElementSize = .small
        var groups = [edits]
        if text != nil, selectedTexts.count == 1 {
            groups.append(UIMenu(options: .displayInline, children: [item(loc("Edit Text"), "character.cursor.ibeam") { _ = $0.openText(at: doc) }]))
        }
        if let table, selectedTables == [table.id] {
            groups.append(UIMenu(options: .displayInline, children: [
                item(loc("Edit Table"), "tablecells") { _ = $0.openTable(at: doc) }, item(loc("Rename…"), "character.cursor.ibeam") { $0.askTableName(table) }]))
        }
        if let look = selectedLook {
            groups.append(UIMenu(options: .displayInline, children: TextFormatMenu.items(look).map { $0.element { [weak self] in self?.format($0) } }))
        }
        return groups
    }

    /// For imported pages.
    private func rotationMenus(page i: Int) -> [UIMenu] {
        guard pages[i].background != nil, let session else { return [] }
        let id = pages[i].id
        func items(whole: Bool) -> [UIAction] {
            [(loc("Rotate Right"), "rotate.right", 1), (loc("Rotate Left"), "rotate.left", -1)].map { title, symbol, quarters in
                UIAction(title: title, image: UIImage(systemName: symbol)) { [weak session] _ in
                    session?.rotatePage(id, by: quarters, wholeDocument: whole)
                }
            }
        }
        var groups = [UIMenu(title: loc("Page \(i + 1)"), options: .displayInline, children: items(whole: false))]
        let count = session.documentPageCount(pages[i])
        if count > 1 { groups.append(UIMenu(title: loc("All \(count) Pages of This PDF"), options: .displayInline, children: items(whole: true))) }
        return groups
    }

    private func showMenu(_ menu: UIMenu, at point: CGPoint) {
        menuAnchor.frame = CGRect(origin: point, size: CGSize(width: 1, height: 1))
        menuAnchor.menu = menu
        menuAnchor.performPrimaryAction()
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        g !== cellPan || takesCells(from: touch)
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        g is UIRotationGestureRecognizer && (other === scrollView.pinchGestureRecognizer || other === scrollView.panGestureRecognizer)
    }

    // MARK: - Ruler

    var showsRuler = false {
        didSet {
            guard showsRuler != oldValue else { return }
            ruler.isHidden = !showsRuler
            ruler.scale = scrollView.zoomScale
            ruler.setNeedsDisplay()
            hoverPoint = nil
            setNeedsLayout()
        }
    }

    func turnRuler(toDegrees degrees: CGFloat) { ruler.setAngle(degrees: degrees) }

    private func setUpRuler() {
        ruler.isHidden = true
        ruler.addGestureRecognizer(pencilInput())
        ruler.onTaken = { [weak self] in self?.pencilTaken($0) }
        ruler.onGrab = { [weak self] in
            guard let self else { return }
            delegate?.canvasViewWasTouched(self)
        }
        ruler.onSnap = { [weak self] in self?.playSnapHaptic(at: $0) }
        ruler.onMenu = { [weak self] in self?.showRulerMenu(at: $0) }
        let hover = UIHoverGestureRecognizer(target: self, action: #selector(hovered(_:)))
        hover.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.pencil.rawValue)]
        ruler.addGestureRecognizer(hover)
        addSubview(ruler)
    }

    private func showRulerMenu(at point: CGPoint) {
        let angles = [0, 30, 45, 60, 90, 120, 135, 150].map { degrees in
            UIAction(title: "\(degrees)°") { [weak self] _ in self?.turnRuler(toDegrees: CGFloat(degrees)) }
        }
        let hide = UIAction(title: loc("Hide Ruler"), image: UIImage(systemName: "eye.slash")) { [weak self] _ in
            guard let self else { return }
            delegate?.canvasViewDidHideRuler(self)
        }
        showMenu(UIMenu(children: [UIMenu(title: loc("Angle"), options: .displayInline, children: angles),
                                   UIMenu(options: .displayInline, children: [hide])]), at: point)
    }

    /// The edge of the ruler near a point of the view, `clearance` page points
    /// outside it, in document points.
    private func rulerGuide(at p: CGPoint, clearance: CGFloat) -> InkGuide? {
        let z = scrollView.zoomScale, o = viewOrigin
        guard var line = ruler.guide(at: p, clearance: clearance * z) else { return nil }
        line.point = CGPoint(x: (line.point.x - o.x) / z, y: (line.point.y - o.y) / z)
        return line
    }

    // MARK: - Under the bars

    /// Height covered by the bars at the top: the document starts below it and
    /// scrolls under them.
    var topInset: CGFloat = 0 {
        didSet {
            guard topInset != oldValue else { return }
            setNeedsLayout()
            showCursorAfterLayout()
        }
    }

    /// Covered by the tools at the other edges, inside the safe area.
    var toolInsets = UIEdgeInsets.zero {
        didSet {
            guard toolInsets != oldValue else { return }
            setNeedsLayout()
            showCursorAfterLayout()
        }
    }
    /// Covered at the bottom, by the tools and the keyboard they stand on.
    private var bottomInset: CGFloat {
        toolInsets.bottom + (keyboardHeight > 0 ? keyboardHeight : toolInsets.bottom > 0 ? safeAreaInsets.bottom : 0)
    }

    /// Written above the first page, always at the same size; empty: nothing.
    var title = "" {
        didSet { if title != oldValue { updateTitle() } }
    }
    var titleFont = UIFont.systemFont(ofSize: 24, weight: .heavy) {
        didSet { if titleFont != oldValue { updateTitle() } }
    }

    private func updateTitle() {
        titleSize = nil
        titleButton.isHidden = title.isEmpty
        var c = UIButton.Configuration.plain()
        c.attributedTitle = AttributedString(title, attributes: AttributeContainer([.font: titleFont]))
        c.titleLineBreakMode = .byTruncatingTail
        c.baseForegroundColor = titleColor
        c.contentInsets = NSDirectionalEdgeInsets(top: 4, leading: 2, bottom: 4, trailing: 8)
        titleButton.configuration = c
        placeTitle()
    }
    private let titleButton = UIButton()
    private var titleSize: CGSize?

    private func placeTitle() {
        guard let first = pageFrames.first, bounds.width > 0 else { return }
        let z = scrollView.zoomScale
        let size = titleSize ?? titleButton.sizeThatFits(CGSize(width: CGFloat.greatestFiniteMagnitude, height: 40))
        titleSize = size
        // Zoomed in, it stays in view when the page's edge is not.
        let x = max(first.minX * z, scrollView.contentOffset.x + sides.left + 24)
        titleButton.frame = CGRect(x: x, y: first.minY * z - size.height,
                                   width: min(size.width, bounds.width - sides.left - sides.right - 48), height: size.height)
    }

    private func updateDeskColor() {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0
        backgroundColor = deskColor
        deskColor.resolvedColor(with: traitCollection).getRed(&r, green: &g, blue: &b, alpha: nil)
        clearColor = MTLClearColor(red: r, green: g, blue: b, alpha: 1)
        setNeedsRender()
    }

    // MARK: - Page layout

    /// Pages stacked vertically, centered horizontally on the widest one.
    private static func layoutPages(_ pages: [PageInfo]) -> [CGRect] {
        let maxWidth = pages.map(\.paper.width).max() ?? Core.pageWidth
        var y = pageGap
        return pages.map { p in
            let r = CGRect(x: sideMargin + (maxWidth - p.paper.width) / 2, y: y, width: p.paper.width, height: p.paper.height)
            y += p.paper.height + pageGap
            return r
        }
    }

    private var documentSize: CGSize {
        let maxWidth = pageFrames.map(\.width).max() ?? Core.pageWidth
        return CGSize(width: maxWidth + 2 * Self.sideMargin,
                      height: (pageFrames.last?.maxY ?? Core.pageHeight + Self.pageGap) + Self.pageGap)
    }

    private func pageOrigin(_ i: Int) -> CGPoint {
        pageFrames.indices.contains(i) ? pageFrames[i].origin : CGPoint(x: Self.sideMargin, y: Self.pageGap)
    }

    private func pageSize(_ i: Int) -> CGSize {
        pageFrames.indices.contains(i) ? pageFrames[i].size : CGSize(width: Core.pageWidth, height: Core.pageHeight)
    }

    /// The page at a height of the canvas, or the one above.
    func page(near p: CGPoint) -> Int? {
        let y = contentView.convert(p, from: self).y
        return pageFrames.lastIndex { $0.minY <= y } ?? (pageFrames.isEmpty ? nil : 0)
    }

    private func pageIndex(at p: CGPoint) -> Int? {
        pageFrames.firstIndex { $0.contains(p) }
    }

    /// Scrolls so page `index` starts at the top.
    func scrollToPage(_ index: Int, animated: Bool) {
        // With the whole document in view there is nowhere to go.
        guard index >= 0, index < pages.count, freeSpace.height == 0 else { return }
        wasMoved = true
        let z = scrollView.zoomScale
        let y = (pageOrigin(index).y - Self.pageGap / 2) * z - topInset
        scrollView.setContentOffset(reachable(CGPoint(x: scrollView.contentOffset.x, y: y)), animated: animated)
    }

    func zoom(by factor: CGFloat) {
        setZoom(relative: min(max(scrollView.zoomScale / fitZoom * factor, Self.zoomRange.lowerBound), Self.zoomRange.upperBound))
    }

    /// Zoom relative to fit-to-width, keeping the center of the view in place.
    func setZoom(relative: CGFloat) {
        wasMoved = true
        let half = CGPoint(x: bounds.width / 2, y: bounds.height / 2)
        let offset = scrollView.contentOffset, before = scrollView.zoomScale
        scrollView.zoomScale = fitZoom * relative
        let k = scrollView.zoomScale / before
        scrollView.contentOffset = reachable(CGPoint(x: (offset.x + half.x) * k - half.x, y: (offset.y + half.y) * k - half.y))
    }

    // MARK: - Layout

    override func layoutSubviews() {
        super.layoutSubviews()
        metalView.frame = bounds
        scrollView.frame = bounds
        let scale = window?.windowScene?.screen.nativeScale ?? traitCollection.displayScale
        metalView.metalLayer.contentsScale = scale
        let size = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        if metalView.metalLayer.drawableSize != size {
            metalView.metalLayer.drawableSize = size
        }
        let newFit = max(1, bounds.width - sides.left - sides.right) / documentSize.width
        if contentView.bounds.size == .zero {
            updateContentSize()
            fitZoom = newFit
            scrollView.minimumZoomScale = newFit * Self.zoomRange.lowerBound
            scrollView.maximumZoomScale = newFit * Self.zoomRange.upperBound
            scrollView.zoomScale = newFit
        } else if abs(newFit - fitZoom) > 0.0001 {
            let relative = scrollView.zoomScale / fitZoom
            fitZoom = newFit
            scrollView.minimumZoomScale = newFit * Self.zoomRange.lowerBound
            scrollView.maximumZoomScale = newFit * Self.zoomRange.upperBound
            scrollView.zoomScale = newFit * relative
        }
        updateInsets()
        ruler.area = CGRect(x: 0, y: topInset, width: bounds.width, height: max(0, bounds.height - topInset - bottomInset)).insetBy(dx: 32, dy: 32)
        ruler.fit(bounds.size)
        ruler.scale = scrollView.zoomScale
        if !wasMoved {
            // A short document opens in the middle of the room below the bars, a long one at its top.
            let y = max(topInset, (scrollView.bounds.height + topInset - bottomInset - scrollView.contentSize.height) / 2)
            scrollView.contentOffset = CGPoint(x: -freeSpace.width / 2 - sides.left, y: -y)
        }
        setNeedsRender()
    }

    /// The document was scrolled or zoomed since it was opened: it stays where it is.
    /// (While opening, the view can change size a few times.)
    private var wasMoved = false

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        wasMoved = true
        delegate?.canvasViewWasTouched(self)
        // To see more of the page, and to look for a cell in another.
        if isPhone, scrollView.isTracking { tables?.stopTyping() }
    }

    func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
        wasMoved = true
        delegate?.canvasViewWasTouched(self)
    }

    /// Only the Pencil hovers at a distance.
    @objc private func mouseMoved(_ g: UIHoverGestureRecognizer) {
        if g.zOffset == 0, g.state == .began || g.state == .changed { PointerDevice.shared.wasUsed() }
    }

    /// A finger also places text, and selects.
    @objc private func fingerTapped(_ g: UITapGestureRecognizer) {
        if let editor, editor.point(inside: g.location(in: editor), with: nil) { return }
        if let tableOverlay, tableOverlay.point(inside: g.location(in: tableOverlay), with: nil) { return }
        delegate?.canvasViewWasTouched(self)
        guard !isMac, !fingerDraws else { return }
        let p = g.location(in: contentView)
        switch currentTool().kind {
        case .text: textTapped(at: p)
        case .table: tableTapped(at: p, byHand: false)
        case .select where !fingerSelects:
            if let i = pageIndex(at: p) { clicked(CGPoint(x: p.x - pageOrigin(i).x, y: p.y - pageOrigin(i).y), page: i, extends: false) } else { clearSelection() }
        // A table that was cut waits for its place, whatever the tool.
        default: if hasCutTable, pageIndex(at: p) != nil { delegate?.canvasView(self, offerPasteAt: g.location(in: self)) }
        }
    }

    private func updateContentSize() {
        let z = scrollView.zoomScale
        let size = documentSize
        contentView.transform = .identity
        contentView.frame = CGRect(origin: .zero, size: size)
        contentView.transform = CGAffineTransform(scaleX: z, y: z)
        contentView.frame.origin = .zero
        scrollView.contentSize = CGSize(width: size.width * z, height: size.height * z)
        updateInsets()
    }

    /// Content smaller than the view can be moved anywhere inside it, and stays there.
    private func updateInsets() {
        placeTitle()
        defer { placeHandle() }
        let free = freeSpace
        // A long column of pages does not drift sideways while scrolling.
        scrollView.isDirectionalLockEnabled = free.width > 0 && free.height == 0
        let inset = UIEdgeInsets(top: max(free.height, topInset), left: free.width + sides.left,
                                 bottom: max(free.height, bottomInset), right: free.width + sides.right)
        guard scrollView.contentInset != inset else { return }
        scrollView.contentInset = inset
        // Under the fingers the scroll view takes care of the position.
        if !scrollView.isZooming, !scrollView.isDragging, !scrollView.isZoomBouncing {
            scrollView.contentOffset = reachable(scrollView.contentOffset)
        }
    }

    /// What an iPhone has at the sides: the cameras, and the bars of the system on the iPhone
    /// Duo. They can differ. The desk goes under them, pages at fit-to-width do not. The same for
    /// the tools at a side.
    private var sides: UIEdgeInsets {
        let safe = safeAreaInsets
        return UIEdgeInsets(top: safe.top, left: safe.left + toolInsets.left, bottom: safe.bottom, right: safe.right + toolInsets.right)
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        setNeedsLayout()
    }

    /// Room left in the view by content smaller than it, in each direction.
    private var freeSpace: CGSize {
        let w = scrollView.bounds.width - sides.left - sides.right - scrollView.contentSize.width, h = scrollView.bounds.height - scrollView.contentSize.height
        // Not a rounding error at fit-to-width.
        return CGSize(width: w > 0.5 ? w : 0, height: h > 0.5 ? h : 0)
    }

    /// The nearest scroll position the content allows.
    private func reachable(_ offset: CGPoint) -> CGPoint {
        let inset = scrollView.contentInset, view = scrollView.bounds.size, content = scrollView.contentSize
        return CGPoint(x: min(max(offset.x, -inset.left), max(-inset.left, content.width - view.width + inset.right)),
                       y: min(max(offset.y, -inset.top), max(-inset.top, content.height - view.height + inset.bottom)))
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { contentView }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        ruler.scale = scrollView.zoomScale
        editor?.zoom = scrollView.zoomScale
        if tableOverlay != nil { updateTable() }
        updateInsets()
        renderInput()
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        placeTitle()
        renderInput()
        reportSelectionFrame()
        placeHandle()
        reportCellFrame()
        reportShownPage()
    }

    private func reportShownPage() {
        let z = scrollView.zoomScale
        let centerY = (scrollView.contentOffset.y + scrollView.bounds.height / 2) / z
        let i = pageFrames.firstIndex { $0.maxY + Self.pageGap / 2 >= centerY } ?? max(0, pages.count - 1)
        if i != shownPage {
            shownPage = i
            tables?.shownPage = i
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
        // Copy, paste and the keys work before the first stroke.
        if isMac { becomeFirstResponder() }
    }

    func setNeedsRender() {
        needsRender = true
    }

    /// Shows what the input just changed, in this same frame. Once: a pinch reports the zoom
    /// and more than one scroll, and drawing each would wait for the screen every time. A mouse
    /// sends many events per frame: there the next one draws them all.
    private func renderInput() {
        setNeedsRender()
        if !isMac { metalView.setNeedsLayout() }
    }

    fileprivate func tick() {
        checkHold()
        if !viewportAtRest, CACurrentMediaTime() - viewportChangedAt > Self.restDelay {
            viewportAtRest = true
            needsRender = true
            editor?.sharpen(scrollView.zoomScale * metalView.metalLayer.contentsScale)
            tableOverlay?.sharpen(scrollView.zoomScale * metalView.metalLayer.contentsScale)
        }
        guard needsRender else { return }
        // Scrolling may follow in this frame.
        if isMac { render() } else { metalView.setNeedsLayout() }
    }

    /// Document point -> canvas point: p * zoom + origin.
    private var viewOrigin: CGPoint {
        CGPoint(x: contentView.frame.minX - scrollView.contentOffset.x,
                y: contentView.frame.minY - scrollView.contentOffset.y)
    }

    /// Times drawn, and seconds spent on the main thread for it (see `SmoothTest`).
    var renderStats: (count: Int, time: Double) = (0, 0)

    /// What `SmoothTest` does at every frame: scrolls, zooms and writes.
    func smoothSteps() -> [(String, (Int) -> Void)] {
        let relative = scrollView.zoomScale
        let top = scrollView.contentOffset
        return [
            ("scroll", { [scrollView] i in
                let y = top.y + 300 * (1 - cos(CGFloat(i) / 40))
                scrollView.contentOffset = CGPoint(x: top.x, y: y)
            }),
            ("zoom", { [weak self, scrollView] i in
                scrollView.setZoomScale(relative * (1.6 - 0.6 * cos(CGFloat(i) / 40)), animated: false)
                self?.setNeedsRender()
            }),
            ("write", { [weak self, scrollView] i in
                guard let self, let session, let page = pages.first else { return }
                if i <= 1 {
                    scrollView.zoomScale = relative
                    scrollView.contentOffset = top
                }
                if i % 60 == 1 {
                    _ = session.core.beginStroke(page: page.id, style: InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2))
                    activePage = 0
                }
                session.core.addSamples((0..<2).map { k in
                    let t = Double(i % 60) + Double(k) / 2
                    return InkSample(x: Float(60 + t * 6), y: Float(300 + 40 * sin(t / 3)), pressure: 0.12, altitude: .pi / 2, azimuth: 0, timestamp: t / 120)
                })
                activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
                if i % 60 == 59 {
                    session.core.cancelStroke()
                    activeMesh = nil
                    activePage = nil
                }
                renderInput()
            }),
        ]
    }

    private func pageMesh(_ page: PageInfo, _ session: NotebookSession) -> GPUMesh? {
        let source = session.core.pageMesh(page.id)
        let mesh = GPUMesh(source, device: renderer.device)
        #if PENCIL_DIAGNOSTICS
        if mesh == nil && !source.isEmpty { session.pencilCounts.missingPageMesh += 1 }
        #endif
        return mesh
    }

    private func render() {
        guard window != nil, bounds.width > 0, !pages.isEmpty, let session else { return }
        let start = CACurrentMediaTime()
        guard let drawable = metalView.metalLayer.nextDrawable(),
              let frame = renderer.beginFrame(drawable: drawable, clear: clearColor)
        else {
            needsRender = true
            return
        }
        needsRender = false
        defer { renderStats = (renderStats.count + 1, renderStats.time + CACurrentMediaTime() - start) }
        let z = scrollView.zoomScale
        let s = metalView.metalLayer.contentsScale
        let origin = viewOrigin
        let visible = CGRect(x: -origin.x / z, y: -origin.y / z, width: bounds.width / z, height: bounds.height / z)
        let visiblePages = pages.indices.filter { i in
            return pageFrames.indices.contains(i) && pageFrames[i].insetBy(dx: -2, dy: -2).intersects(visible)
        }
        let scale = Float(z * s)
        func offset(_ i: Int) -> SIMD2<Float> {
            let o = pageOrigin(i)
            return SIMD2(Float((o.x * z + origin.x) * s), Float((o.y * z + origin.y) * s))
        }

        let turns = currentTurns()
        if !turns.isEmpty { needsRender = true }
        func place(_ i: Int) -> PagePlacement {
            let flat = PagePlacement(scale: scale, offset: offset(i))
            guard let t = turns[pages[i].id] else { return flat }
            let size = pageSize(i), center = CGPoint(x: size.width / 2, y: size.height / 2)
            return flat.turned(by: t.angle, scale: t.scale, from: center,
                               to: CGPoint(x: center.x + t.shift.x / z, y: center.y + t.shift.y / z))
        }

        updateDocumentPages(visible: visiblePages, scale: z * s, screenScale: s, package: session.url, offset: offset)
        // Pages being turned go over their neighbours.
        let drawn = visiblePages.filter { turns[pages[$0].id] == nil } + visiblePages.filter { turns[pages[$0].id] != nil }
        for i in drawn {
            let page = pages[i], at = place(i)
            frame.resetScissor()
            if let mesh = backgroundMesh(page) {
                frame.draw(mesh, at: at, ink: false)
            }
            for r in documentPages.rasters(for: page) {
                let old = r.paper.size, now = pageSize(i)
                let quarters = (page.background?.turns ?? r.turns) - r.turns
                let rasterAt = quarters == 0 ? at : at.turned(by: CGFloat(quarters) * .pi / 2,
                                                              from: CGPoint(x: old.width / 2, y: old.height / 2),
                                                              to: CGPoint(x: now.width / 2, y: now.height / 2))
                frame.drawTexture(r.texture, rect: r.rect, at: rasterAt)
            }
            if turns[page.id] == nil {
                frame.setScissor(x: Double(at.offset.x), y: Double(at.offset.y),
                                 width: Double(pageSize(i).width * z * s), height: Double(pageSize(i).height * z * s))
            }
            // The paper of a table is its own: what is found in it is marked over it.
            for table in page.tables where !isLifted(table) { draw(table, on: page, in: frame, page: at, turned: turns[page.id] != nil) }
            if let mesh = searchMesh(page) {
                frame.draw(mesh, at: at, ink: false)
            }
            if pageMeshes[page.id]?.revision != page.revision {
                pageMeshes[page.id] = (page.revision, pageMesh(page, session))
            }
            // Under the ink, but what is selected goes over the page.
            for text in page.texts where !selectedTexts.contains(text.id) && text.id != editor?.box.id {
                draw(draggedText?.id == text.id ? draggedText! : text, in: frame, page: at, turned: turns[page.id] != nil)
            }
            if let mesh = pageMeshes[page.id]?.mesh {
                frame.draw(mesh, at: at, ink: true)
            }
            if let ghost = tableGhost, ghost.page == page.id { draw(ghost, on: page, in: frame, page: at, turned: false) }
            if selectionPage == i, !selectedTexts.isEmpty || !selectedTables.isEmpty {
                let t = selectionTransform
                let moved = at.turned(by: atan2(t.b, t.a), scale: hypot(t.a, t.b), from: .zero, to: CGPoint(x: t.tx, y: t.ty))
                for table in page.tables where isLifted(table) { draw(table, on: page, in: frame, page: moved, turned: t.b != 0) }
                for text in page.texts where selectedTexts.contains(text.id) { draw(text, in: frame, page: moved, turned: t.b != 0) }
            }
            if activePage == i, let active = activeMesh {
                frame.draw(active, at: at, ink: true)
            }
            if selectionPage == i {
                if selectionDirty {
                    selectionMesh = GPUMesh(session.core.selectionMesh(), device: renderer.device)
                    selectionDirty = false
                }
                if let m = selectionMesh { frame.draw(m, at: at, ink: true) }
            }
        }
        frame.resetScissor()
        textRasters.keep(Set(visiblePages.flatMap { pages[$0].texts.map(\.id) }))
        tableRasters.keep(Set(visiblePages.flatMap { pages[$0].tables.map(\.id) } + [""]))
        for i in visiblePages where turns[pages[i].id] == nil { drawTableMarks(in: frame, page: i, at: place(i)) }
        drawTextOutlines(in: frame, pages: visiblePages, scale: scale, offset: offset)
        // The ink of the table in use goes with it, without being selected for who looks.
        if tableMove?.isSelection ?? true, let sp = selectionPage, sp < pages.count,
           let outline = GPUMesh(session.core.selectionOutlineMesh(zoom: z), device: renderer.device) {
            frame.draw(outline, scale: scale, offset: offset(sp), ink: false)
        }
        if let lasso = lassoPath, lasso.points.count > 1, lasso.page < pages.count,
           let path = GPUMesh(Core.polylineMesh(lasso.points + [lasso.points[0]], width: 1.5 / z, dash: 6 / z, gap: 4 / z,
                                                color: 0x5A5A5ECC), device: renderer.device) {
            frame.draw(path, scale: scale, offset: offset(lasso.page), ink: false)
        }
        if case .area(let page, let start, let end, _) = gesture, page < pages.count {
            let r = CGRect(x: min(start.x, end.x), y: min(start.y, end.y), width: abs(end.x - start.x), height: abs(end.y - start.y))
            let c = Self.corners(r)
            for mesh in [GPUMesh(rects: [(r, 0x0A84FF22)], device: renderer.device),
                         GPUMesh(Core.polylineMesh(c + [c[0]], width: 1 / z, dash: 0, gap: 0, color: 0x0A84FFCC), device: renderer.device)] {
                if let mesh { frame.draw(mesh, scale: scale, offset: offset(page), ink: false) }
            }
        }
        if let h = hoverPoint, gesture == nil, h.page < pages.count, let preview = hoverPreview(at: h.point) {
            frame.draw(preview, scale: scale, offset: offset(h.page), ink: false)
        }
        if let cursor = eraserCursor, cursor.page < pages.count,
           let ring = GPUMesh(Core.ringMesh(x: Float(cursor.point.x), y: Float(cursor.point.y), radius: Float(cursor.radius),
                                            width: Float(1.5 / z), color: 0x5A5A5EFF), device: renderer.device) {
            frame.draw(ring, scale: scale, offset: offset(cursor.page), ink: false)
        }
        frame.commit()
        renderOverview()
    }

    // MARK: - Overview

    /// Shows the pages too, on the other half of an iPhone Duo.
    weak var overview: OverviewView? { didSet { setNeedsRender() } }
    private lazy var overviewTexts = TextRasters(device: renderer.device)
    private lazy var overviewTables = TableRasters(device: renderer.device)

    /// Zoom and origin of the overview: as wide as the pages, around what the canvas shows.
    private func overviewPlace(_ size: CGSize) -> (zoom: CGFloat, origin: CGPoint) {
        let document = documentSize, z = size.width / document.width, height = document.height * z
        let center = shownArea.midY * z
        let y = height <= size.height ? (size.height - height) / 2 : min(0, max(size.height - height, size.height / 2 - center))
        return (z, CGPoint(x: 0, y: y))
    }

    /// What is in view below the bars, in document points.
    private var shownArea: CGRect {
        let z = scrollView.zoomScale, o = viewOrigin
        return CGRect(x: -o.x / z, y: (topInset - o.y) / z, width: bounds.width / z, height: max(1, bounds.height - topInset) / z)
    }

    func moveTo(overview p: CGPoint) {
        guard let overview else { return }
        let at = overviewPlace(overview.bounds.size), area = shownArea
        let to = CGPoint(x: (p.x - at.origin.x) / at.zoom, y: (p.y - at.origin.y) / at.zoom)
        moveView(by: CGPoint(x: to.x - area.midX, y: to.y - area.midY), animated: true)
    }

    func moveBy(overview d: CGPoint) {
        guard let overview else { return }
        let z = overviewPlace(overview.bounds.size).zoom
        moveView(by: CGPoint(x: d.x / z, y: d.y / z), animated: false)
    }

    /// By document points.
    private func moveView(by d: CGPoint, animated: Bool) {
        guard activeTouch == nil else { return }
        wasMoved = true
        let z = scrollView.zoomScale, now = scrollView.contentOffset
        scrollView.setContentOffset(reachable(CGPoint(x: now.x + d.x * z, y: now.y + d.y * z)), animated: animated)
        setNeedsRender()
    }

    /// Zoom before the canvas became the half to write on, relative to fit-to-width.
    private var zoomBeforeDesk: CGFloat?
    private static let deskZoom: CGFloat = 1.6

    /// The canvas is the lower half of a small laptop: closer, as the overview shows the rest.
    func setDesk(_ on: Bool) {
        if on, zoomBeforeDesk == nil {
            let zoom = scrollView.zoomScale / fitZoom
            zoomBeforeDesk = zoom
            if zoom < Self.deskZoom {
                let top = reachable(CGPoint(x: 0, y: -CGFloat.greatestFiniteMagnitude)).y
                let isAtTop = scrollView.contentOffset.y - top < Self.sideMargin
                setZoom(relative: Self.deskZoom)
                // Where a line starts.
                scrollView.contentOffset = reachable(CGPoint(x: -.greatestFiniteMagnitude,
                                                             y: isAtTop ? -.greatestFiniteMagnitude : scrollView.contentOffset.y))
            }
        } else if !on, let zoom = zoomBeforeDesk {
            zoomBeforeDesk = nil
            setZoom(relative: zoom)
            showCursorAfterLayout()
        }
    }

    private func renderOverview() {
        guard let overview, overview.window != nil, overview.bounds.width > 1, let session,
              let drawable = overview.metalLayer.nextDrawable(),
              let frame = overview.renderer?.beginFrame(drawable: drawable, clear: clearColor) else { return }
        let size = overview.bounds.size, s = overview.metalLayer.contentsScale, place = overviewPlace(size), z = place.zoom
        let scale = Float(z * s)
        let visible = CGRect(x: 0, y: -place.origin.y / z, width: size.width / z, height: size.height / z)
        let shown = pages.indices.filter { pageFrames.indices.contains($0) && pageFrames[$0].intersects(visible) }
        for i in shown {
            let page = pages[i], o = pageOrigin(i), paper = pageSize(i)
            let at = PagePlacement(scale: scale, offset: SIMD2(Float((o.x * z + place.origin.x) * s), Float((o.y * z + place.origin.y) * s)))
            frame.resetScissor()
            if let mesh = backgroundMesh(page) { frame.draw(mesh, at: at, ink: false) }
            for r in documentPages.rasters(for: page) {
                let quarters = (page.background?.turns ?? r.turns) - r.turns
                let turned = quarters == 0 ? at : at.turned(by: CGFloat(quarters) * .pi / 2,
                                                            from: CGPoint(x: r.paper.size.width / 2, y: r.paper.size.height / 2),
                                                            to: CGPoint(x: paper.width / 2, y: paper.height / 2))
                frame.drawTexture(r.texture, rect: r.rect, at: turned)
            }
            frame.setScissor(x: Double(at.offset.x), y: Double(at.offset.y), width: Double(paper.width * z * s), height: Double(paper.height * z * s))
            for table in page.tables where !isLifted(table) { drawOverview(table, on: page, in: frame, page: at) }
            if let mesh = searchMesh(page) { frame.draw(mesh, at: at, ink: false) }
            if pageMeshes[page.id]?.revision != page.revision {
                pageMeshes[page.id] = (page.revision, pageMesh(page, session))
            }
            let selection = selectionPage == i ? selectedTexts : []
            for text in page.texts where !selection.contains(text.id) {
                drawOverview(draggedText?.id == text.id ? draggedText! : text, in: frame, page: at)
            }
            if let mesh = pageMeshes[page.id]?.mesh { frame.draw(mesh, at: at, ink: true) }
            if activePage == i, let active = activeMesh { frame.draw(active, at: at, ink: true) }
            if selectionPage == i {
                let t = selectionTransform
                let moved = at.turned(by: atan2(t.b, t.a), scale: hypot(t.a, t.b), from: .zero, to: CGPoint(x: t.tx, y: t.ty))
                for table in page.tables where isLifted(table) { drawOverview(table, on: page, in: frame, page: moved) }
                for text in page.texts where selection.contains(text.id) { drawOverview(text, in: frame, page: moved) }
                if let mesh = selectionMesh { frame.draw(mesh, at: at, ink: true) }
            }
        }
        frame.resetScissor()
        overviewTexts.keep(Set(shown.flatMap { pages[$0].texts.map(\.id) }))
        overviewTables.keep(Set(shown.flatMap { pages[$0].tables.map(\.id) }))
        // What the other half shows.
        let area = shownArea.intersection(CGRect(origin: .zero, size: documentSize)).insetBy(dx: 1 / z, dy: 1 / z)
        if !area.isEmpty {
            let c = Self.corners(area), offset = SIMD2(Float(place.origin.x * s), Float(place.origin.y * s))
            if let line = GPUMesh(Core.polylineMesh(c + [c[0]], width: 1.5 / z, dash: 0, gap: 0, color: 0x0A84FFB0), device: renderer.device) {
                frame.draw(line, scale: scale, offset: offset, ink: false)
            }
        }
        frame.commit()
    }

    /// Going somewhere with the selection it is over the page; until then the ink on it is seen.
    private func isLifted(_ table: TableInfo) -> Bool { !selectionTransform.isIdentity && selectedTables.contains(table.id) }

    private func drawOverview(_ text: TextBoxInfo, in frame: Renderer.Frame, page at: PagePlacement) {
        let place = at.turned(by: text.angle, from: .zero, to: text.origin)
        let whole = CGRect(origin: .zero, size: text.size).insetBy(dx: -text.style.size, dy: -text.style.size)
        for r in overviewTexts.rasters(text, scale: CGFloat(hypot(place.turn.x, place.turn.y)), visible: whole, phase: nil, atRest: false) {
            frame.drawTexture(r.texture, rect: r.rect, at: place, overlay: true)
        }
    }

    /// Draws a text box. `at` is the place of its page (`turned`: not upright now).
    private func draw(_ text: TextBoxInfo, in frame: Renderer.Frame, page at: PagePlacement, turned: Bool) {
        let place = at.turned(by: text.angle, from: .zero, to: text.origin)
        let scale = CGFloat(hypot(place.turn.x, place.turn.y))
        guard scale > 0 else { return }
        // The view in points of the box.
        let toView = CGAffineTransform(a: CGFloat(place.turn.x), b: CGFloat(place.turn.y), c: -CGFloat(place.turn.y), d: CGFloat(place.turn.x),
                                       tx: CGFloat(place.offset.x), ty: CGFloat(place.offset.y))
        let visible = CGRect(origin: .zero, size: metalView.metalLayer.drawableSize).applying(toView.inverted())
        guard visible.intersects(CGRect(origin: .zero, size: text.size).insetBy(dx: -text.style.size, dy: -text.style.size)) else { return }
        let phase = abs(place.turn.y) < 0.0001 && place.turn.x > 0 ? CGPoint(x: toView.tx, y: toView.ty) : nil
        for r in textRasters.rasters(text, scale: scale, visible: visible, phase: phase, atRest: viewportAtRest && !turned && gesture == nil) {
            frame.drawTexture(r.texture, rect: r.rect, at: place, overlay: true)
        }
    }

    /// With the text tool the boxes show where they are.
    private func drawTextOutlines(in frame: Renderer.Frame, pages visible: [Int], scale: Float, offset: (Int) -> SIMD2<Float>) {
        guard currentTool().kind == .text else { return }
        let z = scrollView.zoomScale
        for i in visible {
            for text in pages[i].texts where text.id != editor?.box.id {
                let c = (draggedText?.id == text.id ? draggedText! : text).corners
                let line = Core.polylineMesh(c + [c[0]], width: 1 / z, dash: 4 / z, gap: 3 / z, color: 0x0A84FF99)
                if let mesh = GPUMesh(line, device: renderer.device) { frame.draw(mesh, scale: scale, offset: offset(i), ink: false) }
            }
        }
    }

    /// Tells `documentPages` what is in view (and the page on either side).
    private func updateDocumentPages(visible: [Int], scale: CGFloat, screenScale: CGFloat, package: URL,
                                     offset: (Int) -> SIMD2<Float>) {
        guard let first = visible.first, let last = visible.last else { return }
        let viewport = metalView.metalLayer.drawableSize
        let now = ViewportState(scale: scale, origin: offset(first), size: viewport)
        if now != viewportState {
            viewportState = now
            viewportChangedAt = CACurrentMediaTime()
            viewportAtRest = false
        }
        let neighbours = [last + 1, first - 1].filter { pages.indices.contains($0) }
        let items = (visible + neighbours).filter { pages[$0].background != nil }.map { i in
            let o = offset(i)
            return DocumentPages.Item(page: pages[i], fitScale: fitZoom * screenScale, scale: scale,
                                      origin: CGPoint(x: CGFloat(o.x), y: CGFloat(o.y)),
                                      isVisible: i >= first && i <= last)
        }
        documentPages.update(items, viewport: viewport, atRest: viewportAtRest, package: package)
    }

    /// Background (paper and ruling) of a page, cached per template and paper.
    private func backgroundMesh(_ page: PageInfo) -> GPUMesh? {
        let p = page.toned(paperTone).paper
        let key = "\(page.template.rawValue)-\(p.width)x\(p.height)-\(p.color)-\(p.spacing)"
        if let m = templateMeshes[key] { return m }
        let m = GPUMesh(Core.paperMesh(page.template, p), device: renderer.device)
        templateMeshes[key] = m
        return m
    }

    /// Pencil held still at the end of a stroke: try to snap it to a shape.
    private func checkHold() {
        guard case .ink = gesture, !snapTried, let session,
              CACurrentMediaTime() - lastMotionReceived > Self.holdDuration,
              UserDefaults.standard.object(forKey: PencilSettings.shapesKey) as? Bool ?? true
        else { return }
        snapTried = true
        if session.core.snapStroke() {
            #if PENCIL_DIAGNOSTICS
            if activeTouch?.type == .pencil {
                pencilStroke?.snapped = true
                session.pencilCounts.snaps += 1
            }
            #endif
            activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
            playSnapHaptic(at: holdAnchor)
            render()
        }
    }

    // MARK: - Pencil input

    private func pencilInput() -> PencilInput {
        PencilInput { [weak self] touches, event, phase in
            switch phase {
            case .began: self?.inputBegan(touches, event)
            case .moved: self?.inputMoved(touches, event)
            default: self?.inputEnded(touches, event, cancelled: phase == .cancelled)
            }
        } onLost: { [weak self] in self?.leavePencil() }
    }

    /// A Pencil contact that began this near an edge of the window (points) and is taken away
    /// was a gesture of the system, such as the ones from the corners.
    private static let systemEdge: CGFloat = 30
    private var beganAtEdge = false

    /// The system took the Pencil from the view. The line goes on, with what `PencilInput` gets.
    fileprivate func pencilTaken(_ touches: Set<UITouch>) {
        guard let t = activeTouch, t.type == .pencil, touches.contains(t) else { return }
        #if PENCIL_DIAGNOSTICS
        pencilTakenFromView(t)
        #endif
        if beganAtEdge { leavePencil() }
    }

    /// Ends what the Pencil is doing, and keeps it, without waiting for it to be lifted.
    private func leavePencil() {
        guard let t = activeTouch, t.type == .pencil else { return }
        inputEnded([t], nil, cancelled: true)
    }

    /// The app is being left, for a gesture of the system or something over it.
    @objc private func sceneLeft(_ note: Notification) {
        if let scene = window?.windowScene, note.object as? UIScene === scene { leavePencil() }
    }

    private func accepts(_ t: UITouch) -> Bool {
        #if targetEnvironment(macCatalyst)
        // The mouse draws; the trackpad scrolls and zooms with events of its own.
        return true
        #else
        return t.type == .pencil || t.type == .indirectPointer || ((fingerDraws || fingerSelects) && t.type == .direct)
        #endif
    }

    private func pagePoint(_ t: UITouch, page: Int, along guide: InkGuide? = nil) -> CGPoint {
        var p = t.preciseLocation(in: contentView)
        if let guide { p = guide.project(p) }
        let o = pageOrigin(page)
        return CGPoint(x: p.x - o.x, y: p.y - o.y)
    }

    private func sample(_ t: UITouch, page: Int) -> InkSample {
        let p = pagePoint(t, page: page, along: inkGuide?.line)
        let isPencil = t.type == .pencil
        let pressure: Float = isPencil && t.maximumPossibleForce > 0 ? Float(t.force / t.maximumPossibleForce) : 0.12
        return InkSample(x: Float(p.x), y: Float(p.y), pressure: pressure,
                         altitude: isPencil ? Float(t.altitudeAngle) : .pi / 2,
                         azimuth: isPencil ? Float(t.azimuthAngle(in: contentView)) : 0,
                         timestamp: t.timestamp)
    }

    fileprivate func inputBegan(_ touches: Set<UITouch>, _ event: UIEvent?) {
        if touches.contains(where: { $0.type == .pencil || $0.type == .direct }) { PointerDevice.shared.otherWasUsed() }
        #if PENCIL_DIAGNOSTICS
        if pencilStroke != nil, touches.contains(where: { $0.type == .direct }) { pencilStroke?.directContact = true }
        defer { noteDirect(touches) }
        #endif
        // A batch can include the tip and multiple palm contacts in any order.
        let pencil = touches.first { $0.type == .pencil }
        #if PENCIL_DIAGNOSTICS
        defer { if let pencil { noteWithoutInk(pencil, event) } }
        #endif
        if pencil != nil {
            #if PENCIL_DIAGNOSTICS
            session?.pencilCounts.began += 1
            #endif
            PencilSettings.pencilWasUsed()
            if activeTouch?.type == .direct { abandonGesture() }
            #if PENCIL_DIAGNOSTICS
            noInk = activeTouch.map { $0.type == .pencil ? .pencilBusy : .otherBusy } ?? .refused
            #endif
        } else if touches.contains(where: { $0.type == .direct }), fingersDown(event) > 1 {
            if let t = activeTouch, t.type == .direct, (touches.first?.timestamp ?? 0) - touchBeganAt < Self.secondFingerDelay { abandonGesture() }
            return
        }
        guard activeTouch == nil, let session, let t = pencil ?? touches.first(where: accepts), event?.buttonMask.contains(.secondary) != true else { return }
        #if PENCIL_DIAGNOSTICS
        noInk = .textBox
        #endif
        if let editor, t.view?.isDescendant(of: editor) == true { return }
        if let tableOverlay, t.view?.isDescendant(of: tableOverlay) == true { return }
        // The keyboard stays in the cell: this may take another one in its formula.
        if isMac, tables?.isTyping != true || currentTool().kind != .table { becomeFirstResponder() }
        delegate?.canvasViewWasTouched(self)
        let tool = currentTool()
        #if PENCIL_DIAGNOSTICS
        noInk = inkStyle(tool) == nil ? .tool : .core
        #endif
        let core = session.core
        let extends = event.map { !$0.modifierFlags.isDisjoint(with: [.shift, .command]) } ?? false
        click = nil
        if tool.kind == .select, t.tapCount == 2, !extends, openText(at: t.preciseLocation(in: contentView)) || openTable(at: t.preciseLocation(in: contentView)) { return }
        // The arrow on something else takes that, and can move it at once.
        if tool.kind == .select, !extends, selectionDrag(for: t) == nil, let page = pageIndex(at: t.preciseLocation(in: contentView)) {
            if core.select(at: pagePoint(t, page: page), radius: clickReach, page: pages[page].id, extend: false) { refreshSelection() }
        }
        if tool.kind == .lasso || (tool.kind == .select && !extends), let drag = selectionDrag(for: t) {
            if tool.kind == .select, case .move = drag.drag { click = (drag.page, drag.start) }
            gesture = .transform(page: drag.page, drag: drag.drag, start: drag.start)
            selectionDragging = true
            takeInk()
            delegate?.canvasView(self, selectionFrameChanged: nil)
        } else {
            var start = t.preciseLocation(in: contentView)
            // Ink on the ruler goes to its edge, which can be on another page.
            if inkStyle(tool) != nil, let edge = rulerGuide(at: t.preciseLocation(in: self), clearance: 0) { start = edge.project(start) }
            guard let page = pageIndex(at: start) else {
                #if PENCIL_DIAGNOSTICS
                noInk = .outsidePage
                #endif
                if tool.kind == .lasso || tool.kind == .select { clearSelection() }
                if tool.kind == .text { finishText() }
                if tool.kind == .table { tables?.close() }
                return
            }
            beginGesture(tool, core: core, touch: t, page: page, extends: extends)
            #if PENCIL_DIAGNOSTICS
            if pencilStroke != nil { beginProbe(t, event, session: session) }
            #endif
            guard gesture != nil else { return }
        }
        activeTouch = t
        beganAtEdge = window.map { !$0.bounds.insetBy(dx: Self.systemEdge, dy: Self.systemEdge).contains(t.location(in: nil)) } ?? false
        touchBeganAt = t.timestamp
        contactSamples = ContactSamples()
        // A resting palm or finger must not scroll the page while the Pencil is down.
        // After a finger, a second one still can for a moment (see `ingest`).
        if t.type == .pencil {
            for shortcut in fingerShortcuts { shortcut.isEnabled = false }
        }
        if t.type != .direct { setScrolling(false) }
        ruler.isMovable = false
        ingest(t, event)
    }

    private func setScrolling(_ on: Bool) {
        scrollView.panGestureRecognizer.isEnabled = on
        scrollView.pinchGestureRecognizer?.isEnabled = on
    }

    private func fingersDown(_ event: UIEvent?) -> Int {
        event?.touches(for: contentView)?.filter { $0.type == .direct && $0.phase != .ended && $0.phase != .cancelled }.count ?? 0
    }

    private func releaseInput() {
        #if PENCIL_DIAGNOSTICS
        pencilStroke = nil
        previousPencilPoint = nil
        pencilProbe = nil
        hoverMS = nil
        taken = nil
        #endif
        gesture = nil
        activeTouch = nil
        setScrolling(true)
        for shortcut in fingerShortcuts where !shortcut.isEnabled { shortcut.isEnabled = true }
        ruler.isMovable = true
    }

    /// Take back a finger gesture interrupted by a second finger or the Pencil.
    private func abandonGesture() {
        guard let session else { return }
        switch gesture {
        case .ink:
            session.core.cancelStroke()
            activeMesh = nil
            activePage = nil
            inkGuide = nil
            ruler.drawnLength = nil
        case .erase:
            session.core.endGroup()
            if hasErased { session.core.undo() }
            eraserCursor = nil
        case .transform:
            selectionDragging = false
            selectionTransform = .identity
            session.core.setSelectionTransform(.identity)
            selectionDirty = true
            leaveInk()
            refreshSelection()
        case .lasso, .area:
            lassoPath = nil
            refreshSelection()
        case .table:
            tableGhost = nil
        case .text, nil:
            draggedText = nil
        }
        click = nil
        releaseInput()
        session.refreshInfo()
        pages = session.info.pages
        render()
    }

    /// Style of the ink a tool leaves at this zoom; nil for tools without ink.
    /// iPad and finger input on iPhone use page widths. Mac and pen input on
    /// iPhone keep a constant screen width for fine corrections.
    private func inkStyle(_ tool: ToolSelection, finger: Bool = false) -> InkStyle? {
        var style: InkStyle
        switch tool.kind {
        case .pen: style = tool.penStyle
        case .pencil: style = tool.pencilStyle
        case .highlighter: style = tool.highlighterStyle
        case .eraser, .lasso, .text, .table, .select: return nil
        }
        if isMac || (isPhone && !finger) { style.width /= Float(scrollView.zoomScale / fitZoom) }
        return style
    }

    private func beginGesture(_ tool: ToolSelection, core: CoreNotebook, touch t: UITouch, page: Int, extends: Bool) {
        delegate?.canvasView(self, offerPasteAt: nil)
        switch tool.kind {
        case .pen, .pencil, .highlighter:
            guard let style = inkStyle(tool, finger: t.type == .direct), core.beginStroke(page: pages[page].id, style: style) else { return }
            inkGuide = rulerGuide(at: t.preciseLocation(in: self), clearance: CGFloat(style.width) / 2).map {
                ($0, $0.project(t.preciseLocation(in: contentView)))
            }
            #if PENCIL_DIAGNOSTICS
            if t.type == .pencil {
                session?.pencilCounts.ink += 1
                previousPencilPoint = nil
                if let session, !session.isSecure {
                    pencilStroke = NotebookSession.PencilStroke(number: session.pencilCounts.began, tool: tool.kind.rawValue,
                                                               backgroundsAtStart: session.pencilCounts.backgrounds ?? 0)
                    pencilStroke?.recognizersAtStart = pencilRecognizers(t)
                    pencilStroke?.zooming = scrollView.isZooming
                    pencilStroke?.dragging = scrollView.isDragging
                }
            }
            #endif
            gesture = .ink(page: page)
            activePage = page
            holdAnchor = t.preciseLocation(in: self)
            lastMotionReceived = CACurrentMediaTime()
            // Along the ruler it is straight already.
            snapTried = inkGuide != nil
        case .eraser:
            core.beginGroup()
            hasErased = false
            let p = pagePoint(t, page: page)
            gesture = .erase(page: page, last: p, partial: tool.eraserPartial, radius: tool.eraserRadius / scrollView.zoomScale)
        case .lasso:
            clearSelection()
            gesture = .lasso(page: page, points: [pagePoint(t, page: page)])
        case .text:
            let p = pagePoint(t, page: page)
            gesture = .text(page: page, start: p, box: editor == nil ? text(at: p, page: page) : nil)
        case .table:
            let p = pagePoint(t, page: page), table = table(at: p, page: page)
            gesture = .table(page: page, start: p, id: table?.id, from: table.map { shown($0).place(at: p) }, moved: false)
        case .select:
            let p = pagePoint(t, page: page)
            if extends, core.select(at: p, radius: clickReach, page: pages[page].id, extend: true) {
                refreshSelection()
                return
            }
            if !extends { clearSelection() }
            gesture = .area(page: page, start: p, end: p, extends: extends)
        }
    }

    fileprivate func inputMoved(_ touches: Set<UITouch>, _ event: UIEvent?) {
        #if PENCIL_DIAGNOSTICS
        noteDirect(touches)
        #endif
        guard let t = activeTouch, touches.contains(t) else {
            #if PENCIL_DIAGNOSTICS
            for other in touches where other.type == .pencil {
                session?.pencilCounts.unmatchedMoveSamples += max(1, event?.coalescedTouches(for: other)?.count ?? 0)
            }
            #endif
            return
        }
        #if PENCIL_DIAGNOSTICS
        if t.type == .pencil {
            pencilStroke?.moves += 1
            session?.pencilCounts.moves += 1
        }
        #endif
        ingest(t, event)
    }

    fileprivate func inputEnded(_ touches: Set<UITouch>, _ event: UIEvent?, cancelled: Bool) {
        #if PENCIL_DIAGNOSTICS
        noteDirect(touches, cancelled: cancelled)
        if let pencil = touches.first(where: { $0.type == .pencil }) {
            previousPencil = (pencil.timestamp, pencil.preciseLocation(in: nil))
        }
        #endif
        guard let t = activeTouch, touches.contains(t), let session else {
            #if PENCIL_DIAGNOSTICS
            for other in touches where other.type == .pencil {
                session?.pencilCounts.unmatchedEndSamples += max(1, event?.coalescedTouches(for: other)?.count ?? 0)
            }
            #endif
            return
        }
        ingest(t, event, predict: false)
        switch gesture {
        case .ink:
            // A cancelled touch (system gesture) still keeps what was drawn.
            #if PENCIL_DIAGNOSTICS
            if t.type == .pencil, var stroke = pencilStroke {
                stroke.committedLength = session.core.endStrokeMeasured()
                stroke.durationMS = Int((max(0, t.timestamp - touchBeganAt) * 1000).rounded())
                stroke.cancelled = cancelled
                stroke.detachedAtEnd = window == nil
                stroke.inactiveAtEnd = window?.windowScene?.activationState != .foregroundActive
                stroke.backgroundDuringStroke = stroke.backgroundsAtStart != session.pencilCounts.backgrounds
                let recognizers = taken?.recognizers ?? pencilRecognizers(t)
                stroke.recognizersAtEnd = recognizers
                stroke.activeCancellers = recognizers.filter(\.activeCanceller).map(\.category)
                if stroke.moves == 0 { session.pencilCounts.noMoveEnds += 1 }
                if stroke.samples <= 2 { session.pencilCounts.atMostTwoSamples += 1 }
                if cancelled { session.pencilCounts.cancelled += 1 } else { session.pencilCounts.ended += 1 }
                if stroke.committedLength != nil { session.pencilCounts.committed += 1 }
                if activeMesh == nil { session.pencilCounts.missingLiveMesh += 1 }
                session.pencilCounts.record(stroke)
                endProbe(stroke, t, event, session: session)
            } else {
                session.core.endStroke()
            }
            #else
            session.core.endStroke()
            #endif
            activeMesh = nil
            activePage = nil
            inkGuide = nil
            ruler.drawnLength = nil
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
                if canPasteHere { delegate?.canvasView(self, offerPasteAt: t.preciseLocation(in: self)) }
            } else if session.core.selectLasso(page: pages[page].id, points: points) > 0 {
                playSnapHaptic(at: t.preciseLocation(in: self))
            }
            refreshSelection()
        case .transform:
            selectionDragging = false
            if let click {
                leaveInk()
                clicked(click.point, page: click.page, extends: false)
            } else {
                commitSelectionTransform()
                leaveInk()
            }
            click = nil
            refreshSelection()
        case .area(let page, let start, let end, let extends):
            let r = CGRect(x: min(start.x, end.x), y: min(start.y, end.y), width: abs(end.x - start.x), height: abs(end.y - start.y))
            if max(r.width, r.height) * scrollView.zoomScale > Self.clickSlack {
                _ = session.core.selectLasso(page: pages[page].id, points: Self.corners(r), extend: extends)
            } else if !isMac, !extends, canPasteHere {
                // On the Mac there is the menu, and Command-V.
                delegate?.canvasView(self, offerPasteAt: t.preciseLocation(in: self))
            }
            refreshSelection()
        case .text(let page, let start, _):
            if let moved = draggedText {
                draggedText = nil
                session.core.updateText(moved)
            } else if !cancelled {
                let o = pageOrigin(page)
                // After the touch is over: the keyboard may come up.
                DispatchQueue.main.async { [weak self] in self?.textTapped(at: CGPoint(x: start.x + o.x, y: start.y + o.y)) }
            }
        case .table(let page, let start, let id, _, let moved):
            let ghost = tableGhost
            tableGhost = nil
            if !moved, !cancelled {
                let o = pageOrigin(page), byHand = t.type == .pencil
                // After the touch is over: the keyboard may come up.
                DispatchQueue.main.async { [weak self] in self?.tableTapped(at: CGPoint(x: start.x + o.x, y: start.y + o.y), byHand: byHand) }
            } else if id == nil, let ghost, !cancelled {
                DispatchQueue.main.async { [weak self] in self?.addTable(like: ghost) }
            }
        case nil:
            break
        }
        releaseInput()
        session.didEdit()
        pages = session.info.pages
        render()
    }

    private func ingest(_ t: UITouch, _ event: UIEvent?, predict: Bool = true) {
        guard let session, let gesture else { return }
        if t.type == .direct, t.timestamp - touchBeganAt > Self.secondFingerDelay, scrollView.panGestureRecognizer.isEnabled { setScrolling(false) }
        var coalesced = event?.coalescedTouches(for: t) ?? []
        if coalesced.isEmpty { coalesced = [t] }
        #if PENCIL_DIAGNOSTICS
        let delivered = coalesced.count
        #endif
        coalesced = contactSamples.inOrder(coalesced, time: \.timestamp)
        #if PENCIL_DIAGNOSTICS
        pencilProbe?.stale += delivered - coalesced.count
        #endif
        switch gesture {
        case .ink(let page):
            let received = CACurrentMediaTime()
            #if PENCIL_DIAGNOSTICS
            if t.type == .pencil {
                if t.force == 0 { session.pencilCounts.zeroForceBatches += 1 }
                pencilStroke?.samples += coalesced.count
                session.pencilCounts.samples += coalesced.count
                if pencilStroke?.snapped == true {
                    pencilStroke?.afterSnap += coalesced.count
                    session.pencilCounts.afterSnap += coalesced.count
                }
                if event?.allTouches?.contains(where: { $0.type == .direct }) == true { pencilStroke?.directContact = true }
                let direct = directTouches(event)
                if !direct.isEmpty { pencilProbe?.sees(directs: direct.count, radius: Double(direct.map(\.majorRadius).max() ?? 0)) }
                if scrollView.isZooming { pencilStroke?.zooming = true }
                if scrollView.isDragging { pencilStroke?.dragging = true }
                if received - t.timestamp > Self.holdDuration { session.pencilCounts.delayedBatches += 1 }
            }
            #endif
            for c in coalesced {
                let p = c.preciseLocation(in: self)
                if hypot(p.x - holdAnchor.x, p.y - holdAnchor.y) > Self.holdTolerance {
                    holdAnchor = p
                    lastMotionReceived = received
                }
            }
            let actual = coalesced.map { sample($0, page: page) }
            #if PENCIL_DIAGNOSTICS
            if t.type == .pencil, pencilStroke != nil {
                for sample in actual {
                    let p = CGPoint(x: CGFloat(sample.x), y: CGFloat(sample.y))
                    if let q = previousPencilPoint {
                        pencilStroke?.inputLength += hypot(p.x - q.x, p.y - q.y)
                    }
                    previousPencilPoint = p
                    pencilProbe?.add(x: Double(sample.x), y: Double(sample.y), pressure: Double(sample.pressure), time: sample.timestamp)
                }
            }
            #endif
            session.core.addSamples(actual)
            let predicted = predict ? (event?.predictedTouches(for: t) ?? []) : []
            session.core.setPredicted(predicted.map { sample($0, page: page) })
            activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
            if let g = inkGuide {
                let p = g.line.project(t.preciseLocation(in: contentView))
                ruler.drawnLength = hypot(p.x - g.start.x, p.y - g.start.y)
            }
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
                hasErased = true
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
            if click != nil, hypot(p.x - start.x, p.y - start.y) * scrollView.zoomScale <= Self.clickSlack { return }
            click = nil
            selectionTransform = Self.transform(drag, from: start, to: p)
            session.core.setSelectionTransform(selectionTransform)
            selectionDirty = true
        case .area(let page, let start, _, let extends):
            self.gesture = .area(page: page, start: start, end: pagePoint(coalesced.last ?? t, page: page), extends: extends)
        case .table(let page, let start, let id, let from, let moved):
            let p = pagePoint(coalesced.last ?? t, page: page)
            guard moved || hypot(p.x - start.x, p.y - start.y) * scrollView.zoomScale > 6 else { return }
            self.gesture = .table(page: page, start: start, id: id, from: from, moved: true)
            if let id, let from { dragCells(of: id, from: from, to: p) } else { tableGhost = newTable(from: start, to: p, page: page) }
        case .text(let page, let start, let box):
            let p = pagePoint(coalesced.last ?? t, page: page)
            let d = CGPoint(x: p.x - start.x, y: p.y - start.y)
            if let box, draggedText != nil || hypot(d.x, d.y) * scrollView.zoomScale > 5 {
                draggedText = TextBoxEditor.keep(box.moved(by: d), on: pageSize(page))
            }
        }
        renderInput()
    }

    // MARK: - Hover

    @objc private func hovered(_ g: UIHoverGestureRecognizer) {
        let enabled = UserDefaults.standard.object(forKey: PencilSettings.hoverKey) as? Bool ?? true
        switch g.state {
        case .began, .changed:
            #if PENCIL_DIAGNOSTICS
            if activeTouch?.type == .pencil {
                pencilStroke?.hover = true
                if hoverMS == nil { hoverMS = PencilTrace.ms(ProcessInfo.processInfo.systemUptime - touchBeganAt) }
                session?.pencilCounts.hoverDuringContact += 1
            }
            #endif
            var doc = g.location(in: contentView)
            pointer = g.location(in: self)
            if let style = inkStyle(currentTool()), let edge = rulerGuide(at: g.location(in: self), clearance: CGFloat(style.width) / 2) {
                doc = edge.project(doc)
            }
            if enabled, let page = pageIndex(at: doc) {
                let o = pageOrigin(page)
                hoverPoint = (page, CGPoint(x: doc.x - o.x, y: doc.y - o.y))
            } else {
                hoverPoint = nil
            }
        default:
            hoverPoint = nil
            pointer = nil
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
        case .lasso, .text, .table, .select:
            return nil
        case .pen, .pencil, .highlighter:
            guard let style = inkStyle(tool) else { return nil }
            let r = Float(max(CGFloat(style.width) * 0.5, 1 / z))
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

    /// A click with the arrow: takes what is there, or drops the selection.
    private func clicked(_ p: CGPoint, page: Int, extends: Bool) {
        guard let core = session?.core else { return }
        if core.select(at: p, radius: clickReach, page: pages[page].id, extend: extends) { refreshSelection() } else if !extends { clearSelection() }
    }

    /// Double click with the arrow: writes in the text box there, if there is one.
    private func openText(at doc: CGPoint) -> Bool {
        guard let i = pageIndex(at: doc), text(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y), page: i) != nil else { return false }
        delegate?.canvasViewWillWriteWithArrow(self)
        // After the touch is over: the keyboard may come up.
        DispatchQueue.main.async { [weak self] in self?.textTapped(at: doc) }
        return true
    }

    private static func corners(_ r: CGRect) -> [CGPoint] {
        [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY), CGPoint(x: r.minX, y: r.maxY)]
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
        selectedTexts = index == nil ? [] : session.core.selectedTexts
        selectedTables = index == nil ? [] : session.core.selectedTables
        selectionTransform = .identity
        selectsOneTable = selectedTables.count == 1 && selectsOnlyTables
        selectionDirty = true
        placeHandle()
        reportSelectionFrame()
        reportLook()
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

    /// Moves, turns or scales what is selected for real, in one step to undo.
    @discardableResult
    private func commitSelectionTransform() -> Bool {
        guard let session else { return false }
        let scales = abs(hypot(selectionTransform.a, selectionTransform.b) - 1) > 0.0001
        let before = scales ? pages.flatMap(\.texts).filter { selectedTexts.contains($0.id) } : []
        session.core.beginGroup()
        let changed = session.core.commitSelection()
        if changed, !before.isEmpty {
            let now = session.core.info.pages.flatMap(\.texts)
            for old in before {
                if let text = now.first(where: { $0.id == old.id }) { session.core.updateText(text.breakingLines(as: old)) }
            }
        }
        session.core.endGroup()
        return changed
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
        askToLose(selectedTables) { [weak self] in
            if self?.session?.core.deleteSelection() == true { self?.selectionEdited() }
        }
    }

    /// Only tables: they have no ink to color.
    var selectsOnlyTables: Bool {
        guard let i = selectionPage, pages.indices.contains(i), !selectedTables.isEmpty, selectedTexts.isEmpty else { return false }
        return session?.core.selectionMesh().isEmpty ?? false
    }

    /// What is drawn on the only table selected is moved and copied with it; `leaveInk` has only the table selected again.
    private func takeInk() {
        guard selectsOneTable, let id = selectedTables.first, session?.core.selectTable(id, ink: true) == true else { return }
        inkedTable = id
        refreshSelection()
    }

    private func leaveInk() {
        if let id = inkedTable { session?.core.selectTable(id) }
        inkedTable = nil
    }

    func copySelection() {
        takeInk()
        defer {
            if inkedTable != nil {
                leaveInk()
                refreshSelection()
            }
        }
        if let json = session?.core.copySelection() { InkClipboard.put(json, isSecure: session?.isSecure == true) }
    }

    func cutSelection() {
        takeInk()
        inkedTable = nil
        copySelection()
        deleteSelection()
    }

    func duplicateSelection() {
        takeInk()
        inkedTable = nil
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
        guard let session else { return }
        if hasCutTable, ![.lasso, .select].contains(currentTool().kind) { delegate?.canvasViewWillSelectWithArrow(self) }
        cutTable = nil
        let doc = CGPoint(x: (canvasPoint.x - viewOrigin.x) / scrollView.zoomScale,
                          y: (canvasPoint.y - viewOrigin.y) / scrollView.zoomScale)
        guard let page = pageIndex(at: doc) else { return }
        let o = pageOrigin(page)
        guard let json = InkClipboard.json else { return pasteAsTable(page: page, at: CGPoint(x: doc.x - o.x, y: doc.y - o.y)) }
        session.core.clearSelection()
        session.core.paste(json: json, page: pages[page].id, at: CGPoint(x: doc.x - o.x, y: doc.y - o.y))
        selectionEdited()
    }

    // MARK: - Text

    var isWritingText: Bool { editor != nil }
    func undoTyping() -> Bool { editor?.undoTyping() ?? tables?.revert() ?? false }
    func redoTyping() -> Bool { editor?.redoTyping() ?? false }

    /// The topmost text box at a point of a page.
    private func text(at p: CGPoint, page: Int) -> TextBoxInfo? {
        pages[page].texts.last { $0.contains(p, slack: 6 / scrollView.zoomScale) }
    }

    /// With the text tool, at a document point: writes in the box there, or in a new
    /// one. While writing, a tap elsewhere only ends it.
    private func textTapped(at doc: CGPoint) {
        guard session != nil else { return }
        let wasWriting = editor != nil
        finishText()
        guard let i = pageIndex(at: doc) else { return }
        let p = CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y)
        if let box = text(at: p, page: i) {
            write(box, page: i)
        } else if !wasWriting {
            let style = currentTool().textStyle, height = style.uiFont.lineHeight
            // The first line is where the page was touched.
            write(TextBoxInfo(page: pages[i].id, origin: CGPoint(x: p.x, y: p.y - height / 2), size: CGSize(width: 1, height: height),
                              text: "", style: style), page: i)
        }
    }

    /// Opens the editor on a box. What is typed is saved now and then, and is one
    /// step to undo.
    private func write(_ box: TextBoxInfo, page i: Int) {
        guard let session else { return }
        clearSelection()
        session.core.beginGroup()
        let editor = TextBoxEditor(box, paper: pageSize(i), pageOrigin: pageOrigin(i), zoom: scrollView.zoomScale)
        editor.onChange = { [weak self] in
            self?.scheduleTextSave()
            self?.showCursor()
        }
        editor.onSelection = { [weak self] in
            self?.reportLook()
            self?.showCursor()
        }
        editor.onDone = { [weak self] in self?.finishText() }
        editor.onDelete = { [weak self] in self?.finishText(deleting: true) }
        contentView.addSubview(editor)
        editor.sharpen(scrollView.zoomScale * metalView.metalLayer.contentsScale)
        self.editor = editor
        delegate?.canvasViewDidBeginText(self)
        editor.startTyping()
        reportLook()
        setNeedsRender()
        showCursor()
    }

    /// How all of the selected text boxes look.
    private var selectedLook: TextLook? {
        guard let i = selectionPage, pages.indices.contains(i) else { return nil }
        var out: TextLook?
        for text in pages[i].texts where selectedTexts.contains(text.id) {
            let s = text.attributed
            let look = TextFormatting.look(s, in: NSRange(location: 0, length: s.length)) ?? TextLook(style: text.style)
            if out == nil { out = look } else { out!.add(look.style) }
        }
        return out
    }

    private func reportLook() { delegate?.canvasView(self, textLookChanged: editor?.look ?? selectedLook) }

    /// Changes the text being written, else the text boxes selected, in one step to
    /// undo. Returns whether what is written next should look so too.
    @discardableResult
    func format(_ format: TextFormat) -> Bool {
        if let editor {
            let isNew = editor.isEmpty
            editor.format(format)
            return isNew
        }
        guard let session, let look = selectedLook, let i = selectionPage else { return true }
        let on = look.turnsOn(format)
        session.core.beginGroup()
        for text in pages[i].texts where selectedTexts.contains(text.id) {
            session.core.updateText(text.formatted(format, on: on, paper: pageSize(i)))
        }
        session.core.endGroup()
        selectionEdited()
        return false
    }

    /// After choosing something for the text in a window of its own.
    func resumeTyping() { editor?.resumeTyping() }

    private func scheduleTextSave() {
        guard !textSaveScheduled else { return }
        textSaveScheduled = true
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) { [weak self] in
            self?.textSaveScheduled = false
            self?.saveText()
        }
    }

    /// Puts what is typed so far in the notebook.
    func saveText() {
        tables?.save()
        guard let editor, let session else { return }
        let box = editor.box
        if box.id.isEmpty {
            guard !box.isBlank, let id = session.core.addText(box) else { return }
            editor.saved(as: id)
        } else if box.isBlank || !session.core.updateText(box) {
            return
        }
        session.didEdit()
        pages = session.info.pages
    }

    /// Closes the editor; a box left empty is deleted. What is typed in a cell goes in the notebook.
    func finishText() {
        tables?.commit()
        finishText(deleting: false)
    }

    func finishText(deleting: Bool) {
        guard let session, let editor else { return }
        if !deleting { saveText() }
        let box = editor.box
        self.editor = nil
        editor.removeFromSuperview()
        if !box.id.isEmpty, deleting || box.isBlank, session.core.deleteText(box.id) { session.didEdit() }
        session.core.endGroup()
        session.refreshInfo()
        pages = session.info.pages
        if isMac { becomeFirstResponder() }
        reportLook()
        delegate?.canvasViewDidEndText(self)
        render()
    }

    /// The box being written may be gone (sync), or its page may have moved.
    private func checkEditedText() {
        guard let editor else { return }
        let box = editor.box
        guard let i = pages.firstIndex(where: { $0.id == box.page }), box.id.isEmpty || pages[i].texts.contains(where: { $0.id == box.id }) else {
            self.editor = nil
            editor.removeFromSuperview()
            session?.core.endGroup()
            reportLook()
            delegate?.canvasViewDidEndText(self)
            return
        }
        editor.pageOrigin = pageOrigin(i)
    }

    @objc private func keyboardMoved(_ n: Notification) {
        guard let window, let end = n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let frame = convert(window.convert(end, from: window.screen.coordinateSpace), from: window)
        // A floating keyboard covers only a part, and can be moved.
        let covers = frame.width >= bounds.width * 0.9 && frame.maxY >= bounds.maxY - 1
        let height = covers ? max(0, bounds.maxY - frame.minY) : 0
        guard height != keyboardHeight, editor != nil || tables?.isOpen == true || height == 0 else { return }
        keyboardHeight = height
        updateInsets()
        showCursor()
    }

    /// The room for a text being written changed.
    private func showCursorAfterLayout() {
        guard editor != nil || tables?.isOpen == true else { return }
        DispatchQueue.main.async { [weak self] in
            self?.layoutIfNeeded()
            self?.showCursor()
        }
    }

    /// Scrolls as little as needed to have the cursor in view.
    private func showCursor() {
        if editor == nil, let tables, let table = tables.table, let cell = tables.cell, !tables.isAway {
            return revealCell(table.id, cell, moves: false)
        }
        guard let editor, editor.isTyping, !scrollView.isDragging, !scrollView.isZooming, let cursor = editor.cursor else { return }
        show(convert(cursor, from: editor), below: BarMetrics.row)
    }

    /// Scrolls until a part of the view is clear of the bars and of the keyboard.
    private func show(_ r: CGRect, below: CGFloat, animated: Bool = true) {
        let clear = CGRect(x: 24, y: topInset + below, width: bounds.width - 48,
                           height: max(60, bounds.height - bottomInset - 24 - topInset - below))
        var d = CGPoint.zero
        if r.maxY > clear.maxY { d.y = r.maxY - clear.maxY } else if r.minY < clear.minY { d.y = r.minY - clear.minY }
        if r.maxX > clear.maxX { d.x = r.maxX - clear.maxX } else if r.minX < clear.minX { d.x = r.minX - clear.minX }
        guard d != .zero, r.minX.isFinite, r.minY.isFinite else { return }
        wasMoved = true
        let now = scrollView.contentOffset
        scrollView.setContentOffset(reachable(CGPoint(x: now.x + d.x, y: now.y + d.y)), animated: animated)
    }

    // MARK: - Tables

    /// What is chosen and typed in them; the tools own it.
    weak var tables: TableEditor? {
        didSet {
            tables?.canvas = self
            tables?.shownPage = max(0, shownPage)
        }
    }
    /// Of the theme, for what can be touched (0xRRGGBB).
    var accent: UInt32 = 0x00675E {
        didSet { if accent != oldValue { updateTable(); setNeedsRender() } }
    }
    private var tableOverlay: TableOverlay?
    private weak var cellPan: UIPanGestureRecognizer?
    /// Being moved, where it is now.
    private var draggedTable: TableInfo?
    /// `by`: how far it went; `handle`: where the handle was.
    private var tableMove: (table: TableInfo, page: Int, isSelection: Bool, outline: CGRect, by: CGPoint, handle: CGPoint)?
    /// Selected together with the ink on it, for as long as something is done with both.
    private var inkedTable: String?
    private var tableHandle: TableHandle?
    private var tableDots: [TableDot] = []
    /// Where the table being moved is in line with something: across the page or down, and from where to where.
    private var tableGuides: [(isDown: Bool, at: CGFloat, from: CGFloat, to: CGFloat)] = []
    /// The last tap on a cell, to know when there are two.
    private var cellTap: (cell: TableCellID, time: TimeInterval)?
    private var cellMenu: DispatchWorkItem?
    /// What the clipboard counted when a table was cut, until it is pasted.
    private var cutTable: Int?
    /// Known when the selection changes: it is asked at every scroll.
    private var selectsOneTable = false
    /// Where a new one would go.
    private var tableGhost: TableInfo? { didSet { if tableGhost != oldValue { setNeedsRender() } } }
    /// Before which line the one being dragged would go.
    var tableDrop: (columns: Bool, line: Int)? { didSet { setNeedsRender() } }

    func table(_ id: String) -> TableInfo? { pages.lazy.flatMap(\.tables).first { $0.id == id } }
    func pageOf(_ table: String) -> Int? { pages.firstIndex { $0.tables.contains { $0.id == table } } }

    /// With what is changing right now.
    private func shown(_ t: TableInfo) -> TableInfo {
        if let draggedTable, draggedTable.id == t.id { return draggedTable }
        return tables?.shown(t) ?? t
    }

    /// With the names of rows and columns: the one in use, and all of them while a formula takes cells.
    private func hasHeads(_ t: TableInfo) -> Bool {
        guard let tables, tables.isOpen, !t.id.isEmpty else { return false }
        return t.id == tables.table?.id || (tables.isFormula && !tables.isFresh)
    }

    private func tableColors(_ page: PageInfo) -> TableDrawing.Colors { TableDrawing.Colors(paper: page.toned(paperTone).paper.color >> 8) }

    /// The accent of the theme, if it can be seen on this paper.
    private func accent(on colors: TableDrawing.Colors) -> UInt32 {
        [accent, 0x00675E, 0x94C5FF].first { Palette.contrast($0, colors.paper) >= 3 } ?? colors.ink
    }

    private func look(_ t: TableInfo, on page: PageInfo) -> TableRasters.Look {
        let colors = tableColors(page), t = shown(t)
        guard hasHeads(t) else { return TableRasters.Look(table: t, colors: colors, isGhost: t.id.isEmpty) }
        let isOpen = t.id == tables?.table?.id
        return TableRasters.Look(table: t, colors: colors, hasHeads: true, area: isOpen ? tables?.area : nil, accent: isOpen ? accent(on: colors) : 0)
    }

    /// The topmost one at a point of a page, with the names of its lines if it shows them.
    private func table(at p: CGPoint, page: Int) -> TableInfo? {
        guard pages.indices.contains(page) else { return nil }
        return pages[page].tables.last { shown($0).contains(p, slack: 3 / scrollView.zoomScale) }
    }

    // MARK: Drawing

    private func draw(_ table: TableInfo, on page: PageInfo, in frame: Renderer.Frame, page at: PagePlacement, turned: Bool) {
        let look = look(table, on: page), t = look.table
        let place = at.turned(by: t.angle, from: .zero, to: t.origin), scale = CGFloat(hypot(place.turn.x, place.turn.y))
        guard scale > 0 else { return }
        let toView = CGAffineTransform(a: CGFloat(place.turn.x), b: CGFloat(place.turn.y), c: -CGFloat(place.turn.y), d: CGFloat(place.turn.x),
                                       tx: CGFloat(place.offset.x), ty: CGFloat(place.offset.y))
        let visible = CGRect(origin: .zero, size: metalView.metalLayer.drawableSize).applying(toView.inverted())
        guard visible.intersects(TableDrawing.outline(t, heads: look.hasHeads)) else { return }
        let phase = abs(place.turn.y) < 0.0001 && place.turn.x > 0 ? CGPoint(x: toView.tx, y: toView.ty) : nil
        for r in tableRasters.rasters(look, scale: scale, visible: visible, phase: phase, atRest: viewportAtRest && !turned && gesture == nil) {
            frame.drawTexture(r.texture, rect: r.rect, at: place, overlay: true)
        }
    }

    private func drawOverview(_ table: TableInfo, on page: PageInfo, in frame: Renderer.Frame, page at: PagePlacement) {
        let t = draggedTable?.id == table.id ? draggedTable! : table
        let look = TableRasters.Look(table: t, colors: tableColors(page)), place = at.turned(by: t.angle, from: .zero, to: t.origin)
        for r in overviewTables.rasters(look, scale: CGFloat(hypot(place.turn.x, place.turn.y)), visible: TableDrawing.outline(t), phase: nil, atRest: false) {
            frame.drawTexture(r.texture, rect: r.rect, at: place, overlay: true)
        }
    }

    /// A frame inside a rectangle, in points of a table.
    private static func frame(_ r: CGRect, _ w: CGFloat, _ color: UInt32) -> [(rect: CGRect, color: UInt32)] {
        [CGRect(x: r.minX, y: r.minY, width: r.width, height: w), CGRect(x: r.minX, y: r.maxY - w, width: r.width, height: w),
         CGRect(x: r.minX, y: r.minY + w, width: w, height: r.height - 2 * w), CGRect(x: r.maxX - w, y: r.minY + w, width: w, height: r.height - 2 * w)].map { ($0, color) }
    }

    /// The cells in use, those a formula reads, and where a new table or a line would go.
    private func drawTableMarks(in frame: Renderer.Frame, page i: Int, at: PagePlacement) {
        let page = pages[i], unit = 1 / scrollView.zoomScale
        func draw(_ mesh: GPUMesh?, _ t: TableInfo) {
            if let mesh { frame.draw(mesh, at: at.turned(by: t.angle, from: .zero, to: t.origin), ink: false) }
        }
        if let ghost = tableGhost, ghost.page == page.id {
            let c = Self.corners(CGRect(origin: .zero, size: ghost.size).insetBy(dx: -4 * unit, dy: -4 * unit))
            draw(GPUMesh(Core.polylineMesh(c + [c[0]], width: 1.6 * unit, dash: 4 * unit, gap: 3 * unit, color: accent(on: tableColors(page)) << 8 | 0xCC), device: renderer.device), ghost)
        }
        if !tableGuides.isEmpty, tableMove?.page == i {
            let color = accent(on: tableColors(page)) << 8 | 0xFF
            let lines = tableGuides.map { g in
                (rect: g.isDown ? CGRect(x: g.at - unit / 2, y: g.from, width: unit, height: g.to - g.from) : CGRect(x: g.from, y: g.at - unit / 2, width: g.to - g.from, height: unit), color: color)
            }
            if let mesh = GPUMesh(rects: lines, device: renderer.device) { frame.draw(mesh, at: at, ink: false) }
        }
        guard let tables, let open = tables.table else { return }
        let refs = tables.isFresh && tables.isTyping || !tables.isFresh || tables.look?.error != nil ? tables.colored(on: tableColors(page).ink) : []
        for stored in page.tables {
            let t = shown(stored), colors = tableColors(page)
            var rects: [(rect: CGRect, color: UInt32)] = []
            for (ref, color) in refs where ref.table == t.id {
                guard let area = ref.area else { continue }
                let r = t.rect(area)
                rects.append((r, color << 8 | 0x22))
                rects += Self.frame(r, 1.6 * unit, color << 8 | 0xFF)
            }
            if t.id == open.id, tables.isWhole {
                rects += Self.frame(CGRect(origin: .zero, size: t.size).insetBy(dx: -unit, dy: -unit), 2 * unit, accent(on: colors) << 8 | 0xFF)
            } else if t.id == open.id, let area = tables.area, let place = tables.place {
                let accent = accent(on: colors)
                if area.count > 1 {
                    rects.append((t.rect(area), accent << 8 | 0x1E))
                    rects += Self.frame(t.rect(area), 1.2 * unit, accent << 8 | 0xFF)
                }
                rects += Self.frame(t.rect(place).insetBy(dx: -0.5 * unit, dy: -0.5 * unit), 2 * unit, accent << 8 | 0xFF)
                if tables.isFilling || tables.filled != nil { rects += Self.frame(t.rect(tables.filled ?? area).insetBy(dx: -unit, dy: -unit), 2.4 * unit, 0xF5B400FF) }
                if let drop = tableDrop {
                    let w = 3 * unit, at = (drop.columns ? t.left : t.top)[min(drop.line, drop.columns ? t.columns.count : t.rows.count)]
                    rects.append((drop.columns ? CGRect(x: at - w / 2, y: 0, width: w, height: t.size.height) : CGRect(x: 0, y: at - w / 2, width: t.size.width, height: w), accent << 8 | 0xFF))
                }
            }
            if !rects.isEmpty { draw(GPUMesh(rects: rects, device: renderer.device), t) }
        }
    }

    // MARK: The one in use

    /// Puts what can be touched where the table is.
    private func updateTable() {
        guard let tables, let table = tables.table, let i = pageOf(table.id) else {
            tableOverlay?.removeFromSuperview()
            tableOverlay = nil
            placeHandle()
            return
        }
        let overlay: TableOverlay
        if let tableOverlay { overlay = tableOverlay } else {
            overlay = TableOverlay(tables)
            tableOverlay = overlay
            contentView.addSubview(overlay)
            overlay.sharpen(scrollView.zoomScale * metalView.metalLayer.contentsScale)
        }
        let t = shown(table), colors = tableColors(pages[i])
        var paper = colors.paper
        if let p = tables.place, t.rows.indices.contains(p.row), t.columns.indices.contains(p.column) {
            if t.rows[p.row].role == .header || t.columns[p.column].role == .header { paper = colors.header } else if t.rows[p.row].role == .footer { paper = colors.footer }
        }
        overlay.zoom = scrollView.zoomScale
        overlay.update(t, pageOrigin: pageOrigin(i), ink: colors.ink, paper: paper, page: colors.paper, accent: accent(on: colors), faint: colors.faint)
        placeHandle()
        reportCellFrame()
    }

    /// For the card about an error.
    private func reportCellFrame() {
        guard let tables, tables.isOpen else { return }
        var frame: CGRect?
        if tables.isFresh, tables.look?.error != nil, let table = tables.table, let place = tables.place, let i = pageOf(table.id) {
            let t = shown(table), o = pageOrigin(i)
            let r = convert(t.rect(place).applying(t.toPage).offsetBy(dx: o.x, dy: o.y), from: contentView)
            if r.intersects(CGRect(x: 0, y: topInset, width: bounds.width, height: max(1, bounds.height - topInset - bottomInset))) { frame = r }
        }
        if tables.frame != frame { tables.frame = frame }
    }

    private func reportTable() {
        delegate?.canvasView(self, tableChanged: tables.map { !$0.isOpen ? .none : $0.isFormula && !$0.isFresh ? .formula : $0.isTyping ? .typing : .open } ?? .none)
    }

    /// Another cell, or other ones, are in use.
    func tableChanged(opened: Bool = false) {
        if opened {
            clearSelection()
            finishText(deleting: false)
        }
        reportTable()
        updateTable()
        setNeedsRender()
    }

    func tableClosed() {
        updateTable()
        reportTable()
        if isMac { becomeFirstResponder() }
        setNeedsRender()
    }

    func tableTypingChanged() {
        updateTable()
        reportTable()
        if isMac, tables?.isTyping != true { becomeFirstResponder() }
        setNeedsRender()
        showCursorAfterLayout()
    }

    func tableDraftChanged() {
        reportTable()
        updateTable()
        setNeedsRender()
        if tables?.isAway == false { showCursor() }
    }

    /// Something in the tables changed in the notebook.
    func tableEdited() {
        guard let session else { return }
        session.didEdit()
        pages = session.info.pages
        tables?.refresh()
        updateTable()
        setNeedsRender()
    }

    /// Scrolls to a cell. `moves`: also to another page; else only as needed to have it clear of the bars.
    func revealCell(_ table: String, _ cell: TableCellID, moves: Bool = true) {
        guard let stored = self.table(table), let i = pageOf(table), let p = stored.place(cell), !scrollView.isDragging, !scrollView.isZooming else { return }
        let t = shown(stored), o = pageOrigin(i)
        let r = convert(t.rect(p).applying(t.toPage).offsetBy(dx: o.x, dy: o.y), from: contentView)
        let isFar = abs(r.midY - bounds.midY) > bounds.height * 2
        if moves, !bounds.insetBy(dx: 0, dy: 60).contains(CGPoint(x: bounds.midX, y: r.midY)) {
            wasMoved = true
            let now = scrollView.contentOffset
            // The whole table, if it is small.
            let top = min(r.minY, convert(CGPoint(x: 0, y: o.y + t.origin.y), from: contentView).y + bounds.height * 0.3)
            scrollView.setContentOffset(reachable(CGPoint(x: now.x, y: now.y + top - topInset - 90)), animated: !isFar)
        } else {
            // With something of what is around it.
            show(r.insetBy(dx: 0, dy: -min(36, bounds.height * 0.05)), below: 24)
        }
    }

    @objc private func tableKey(_ key: UIKeyCommand) {
        guard let tables else { return }
        if tables.isWhole {
            switch key.input {
            case UIKeyCommand.inputDelete: return delete(nil)
            case UIKeyCommand.inputEscape: return tables.close()
            case "\r", "\t": return tables.startTyping(asks: false)
            default: return nudged(key)
            }
        }
        switch key.input {
        case UIKeyCommand.inputLeftArrow: tables.step(.left)
        case UIKeyCommand.inputRightArrow: tables.step(.right)
        case UIKeyCommand.inputUpArrow: tables.step(.up)
        case UIKeyCommand.inputDownArrow: tables.step(.down)
        case UIKeyCommand.inputDelete: tables.clear()
        case UIKeyCommand.inputEscape: return tables.close()
        case "\t": tables.step(.tab)
        default: break
        }
        tables.startTyping(asks: false)
    }

    // MARK: Touches

    /// With the table tool, at a document point.
    private func tableTapped(at doc: CGPoint, byHand: Bool) {
        guard let tables else { return }
        cellMenu?.cancel()
        guard let i = pageIndex(at: doc), let found = table(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y), page: i) else {
            // On the page, with no table in use: what was copied or cut can go there.
            if !tables.isOpen, !isMac, canPasteHere { delegate?.canvasView(self, offerPasteAt: convert(doc, from: contentView)) }
            return tables.close()
        }
        let p = shown(found).place(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y))
        if tables.canPick { return tables.pick(found, p, p) }
        let now = CACurrentMediaTime(), cell = found.id(p)
        let isSecond = cellTap.map { $0.cell == cell && now - $0.time < 0.4 } ?? false
        cellTap = isSecond ? nil : cell.map { ($0, now) }
        let isSame = found.id == tables.table?.id && !tables.isWhole && p == tables.place && (tables.area?.count ?? 1) == 1
        // Twice on a cell: to write in what is there.
        if isSecond, isSame { return tables.startTyping(edits: true) }
        if isSame, !byHand, !isMac {
            // Again on the one in use: what can be done with it, if a third tap does not come.
            if tables.isTyping, !tables.isFresh { return }
            let menu = DispatchWorkItem { [weak self] in
                guard let self, self.tables?.cell == cell else { return }
                _ = showCellMenu(at: convert(doc, from: contentView))
            }
            cellMenu = menu
            return DispatchQueue.main.asyncAfter(deadline: .now() + 0.35, execute: menu)
        }
        // One tap only chooses it: the keyboard comes if it was there, or if there are keys to press.
        tables.open(found, at: p, types: tables.isTyping || TableEditor.hasKeys, asks: false, byHand: byHand)
        showCursor()
    }

    /// In the cell being written, over which its field is. The Pencil writes in it, and its taps can be dots:
    /// only two on a cell where nothing was written yet are for the keyboard.
    func cellTapped(at p: CGPoint, byHand: Bool) {
        guard let tables, let cell = tables.cell else { return }
        guard byHand, tables.isByHand else { return tables.askForKeys() }
        let now = CACurrentMediaTime()
        let isSecond = cellTap.map { $0.cell == cell && now - $0.time < 0.4 } ?? false
        cellTap = isSecond ? nil : (cell, now)
        if isSecond, tables.isFresh { tables.startTyping(edits: true) }
    }

    /// Opens the table there, whatever the tool in use.
    private func openTable(at doc: CGPoint) -> Bool {
        guard tables != nil, let i = pageIndex(at: doc), let found = table(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y), page: i) else { return false }
        let p = found.place(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y))
        openTable(found, at: p)
        return true
    }

    func openTable(_ t: TableInfo, at p: TablePlace) {
        clearSelection()
        delegate?.canvasViewWillOpenTable(self)
        // After the touch is over: the keyboard may come up.
        DispatchQueue.main.async { [weak self] in self?.tables?.open(t, at: p) }
    }

    private func dragCells(of id: String, from: TablePlace, to p: CGPoint) {
        guard let tables, let stored = table(id) else { return }
        let to = shown(stored).place(at: p)
        if tables.canPick { return tables.pick(stored, from, to) }
        if tables.table?.id != id || tables.place != from { tables.open(stored, at: from, types: false) }
        tables.extend(to: to)
    }

    /// A finger scrolls, unless it starts from cells a formula can take or from those selected.
    private func takesCells(from touch: UITouch) -> Bool {
        guard let tables, tables.isOpen, currentTool().kind == .table else { return false }
        if let tableOverlay, touch.view?.isDescendant(of: tableOverlay) == true { return false }
        let doc = touch.location(in: contentView)
        cellsTouch = doc
        if let tableOverlay, !tables.canPick, tableOverlay.anchor(at: touch.location(in: tableOverlay)) != nil { return true }
        guard let i = pageIndex(at: doc), let found = table(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y), page: i) else { return false }
        if tables.canPick { return true }
        if tables.isWhole { return false }
        let p = shown(found).place(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y))
        return found.id == tables.table?.id && tables.area?.contains(p) == true
    }

    /// Where a finger that may drag over cells came down.
    private var cellsTouch = CGPoint.zero
    private var cellsFrom: (table: String, place: TablePlace, page: Int)?

    @objc private func cellsDragged(_ g: UIPanGestureRecognizer) {
        let doc = g.location(in: contentView)
        switch g.state {
        case .began:
            let start = cellsTouch
            if let tables, !tables.canPick, let id = tables.table?.id, let tableOverlay, let anchor = tableOverlay.anchor(at: contentView.convert(start, to: tableOverlay)), let i = pageOf(id) {
                cellsFrom = (id, anchor, i)
                return
            }
            guard let i = pageIndex(at: start) else { return }
            let p = CGPoint(x: start.x - pageOrigin(i).x, y: start.y - pageOrigin(i).y)
            guard let found = table(at: p, page: i) else { return }
            let place = shown(found).place(at: p)
            // Those selected grow from where they began.
            cellsFrom = (found.id, tables?.canPick == true ? place : tables?.place ?? place, i)
        case .changed:
            guard let from = cellsFrom else { return }
            dragCells(of: from.table, from: from.place, to: CGPoint(x: doc.x - pageOrigin(from.page).x, y: doc.y - pageOrigin(from.page).y))
        default: cellsFrom = nil
        }
    }

    // MARK: Moving one

    /// The table that can be moved by its handle: the one in use, or the only thing selected.
    private var movable: (table: TableInfo, page: Int, isSelection: Bool)? {
        if let table = tables?.table { return pageOf(table.id).map { (self.table(table.id) ?? table, $0, false) } }
        guard selectsOneTable, let i = selectionPage, pages.indices.contains(i), let table = pages[i].tables.first(where: { selectedTables.contains($0.id) }) else { return nil }
        return (table, i, true)
    }

    /// Puts the handle beside the table, wherever it can be seen.
    private func placeHandle() {
        // Under the finger it goes with the table.
        guard tableMove == nil else { return tableDots.forEach { $0.isHidden = true } }
        placeDots()
        guard let (stored, i, _) = movable else { tableHandle?.isHidden = true; return }
        let t = shown(stored), o = pageOrigin(i), heads = hasHeads(t)
        func seen(_ r: CGRect) -> CGRect { convert(r.applying(t.toPage).offsetBy(dx: o.x, dy: o.y), from: contentView) }
        // Selected, it has a frame around it.
        let around = seen(TableDrawing.outline(t, heads: heads)).insetBy(dx: heads ? 0 : -Core.selectionPadding, dy: heads ? 0 : -Core.selectionPadding)
        let room = CGRect(x: sides.left, y: topInset, width: bounds.width - sides.left - sides.right, height: bounds.height - topInset - bottomInset)
        let first = seen(t.rect(TablePlace(row: 0, column: 0)))
        guard let place = TableHandle.place(table: around, top: first.minY, below: heads ? 34 : 0, room: room) else {
            tableHandle?.isHidden = true
            tables?.setHandleInBar(heads)
            return
        }
        tables?.setHandleInBar(false)
        let handle = tableHandle ?? TableHandle(self)
        if tableHandle == nil {
            tableHandle = handle
            insertSubview(handle, aboveSubview: scrollView)
        }
        let colors = tableColors(pages[i])
        handle.colors = (accent(on: colors), colors.paper, colors.line)
        handle.accessibilityValue = t.name
        handle.isHidden = false
        handle.center = place
    }

    /// Those of the table in use: around it, or at the end of the cells selected.
    private func placeDots() {
        var places: [TableDot.Kind: CGPoint] = [:]
        var colors: TableDrawing.Colors?
        if let tables, let table = tables.table, let i = pageOf(table.id), !tables.isTyping || isMac {
            let t = shown(table), o = pageOrigin(i), s = t.size
            func seen(_ p: CGPoint) -> CGPoint {
                let q = p.applying(t.toPage)
                return convert(CGPoint(x: q.x + o.x, y: q.y + o.y), from: contentView)
            }
            colors = tableColors(pages[i])
            if tables.isWhole {
                places = [.right: seen(CGPoint(x: s.width, y: s.height / 2)), .bottom: seen(CGPoint(x: s.width / 2, y: s.height)), .corner: seen(CGPoint(x: s.width, y: s.height))]
            } else if let area = tables.filled ?? tables.area, tables.isFilling || (isMac && tables.isFresh && !tables.canPick) {
                let r = t.rect(area)
                places[.fill] = seen(CGPoint(x: r.midX, y: r.maxY))
            }
        }
        for kind in places.keys where !tableDots.contains(where: { $0.kind == kind }) {
            let dot = TableDot(kind, self)
            tableDots.append(dot)
            insertSubview(dot, aboveSubview: scrollView)
        }
        let room = CGRect(x: sides.left, y: topInset, width: bounds.width - sides.left - sides.right, height: bounds.height - topInset - bottomInset).insetBy(dx: -10, dy: -10)
        for dot in tableDots {
            guard let p = places[dot.kind], room.contains(p), let colors else { dot.isHidden = true; continue }
            dot.isHidden = false
            dot.center = p
            dot.paint(dot.kind == .fill ? 0xF5B400 : accent(on: colors), paper: colors.paper)
        }
    }

    /// How far a finger went, in points of the table in use.
    func pageTranslation(_ g: UIPanGestureRecognizer) -> CGPoint {
        g.translation(in: contentView).applying(CGAffineTransform(rotationAngle: -(tables?.table?.angle ?? 0)))
    }

    /// By one of the dots around the table. One step to undo; the letters stay as they are.
    func resizeTable(_ dot: TableDot.Kind, by d: CGPoint, keepsShape: Bool = false, ends: Bool = false) {
        guard let tables, let t = tables.table, let i = pageOf(t.id), t.size.width > 0, t.size.height > 0 else { return }
        tables.commit()
        let page = pageSize(i), least = 12 * t.scale
        var x: CGFloat = 1, y: CGFloat = 1
        if dot != .bottom { x = (t.size.width + d.x) / t.size.width }
        if dot != .right { y = (t.size.height + d.y) / t.size.height }
        if dot == .corner, keepsShape { (x, y) = (max(x, y), max(x, y)) }
        // On the page, with lines that can be touched.
        if abs(t.angle) < 0.001 {
            x = min(x, max(1, (page.width - t.origin.x) / t.size.width))
            y = min(y, max(1, (page.height - t.origin.y) / t.size.height))
        }
        if y > 1, let room = session?.core.tableRoom(t.id) {
            // Each row can be a hundredth of a point more.
            y = min(y, max(1, 1 + (room - 0.01 * CGFloat(t.rows.count)) / t.size.height))
        }
        x = max(x, min(1, least / (t.columns.map(\.size).min() ?? least)))
        y = max(y, min(1, least / (t.rows.map(\.size).min() ?? least)))
        tables.resized = { $0.id == t.id ? $0.with(widths: x, heights: y) : $0 }
        if ends { tables.keepSizes() }
        tableChanged()
    }

    /// What is under a place of the page beside a table: another one with its name, or a text.
    func isCovered(_ r: CGRect, besides t: TableInfo) -> Bool {
        guard let i = pageOf(t.id) else { return false }
        // Beside a name there may be room.
        return pages[i].tables.contains { other in
            other.id != t.id && [CGRect(origin: .zero, size: other.size), TableDrawing.nameRect(other)].contains { $0.applying(other.toPage).intersects(r) }
        }
            || pages[i].texts.contains { CGRect(origin: $0.origin, size: $0.size).applying(CGAffineTransform(translationX: -$0.origin.x, y: -$0.origin.y)
                .concatenating(CGAffineTransform(rotationAngle: $0.angle)).concatenating(CGAffineTransform(translationX: $0.origin.x, y: $0.origin.y))).intersects(r) }
    }

    func sayNoRoom() { session?.lastError = loc("There is no room on this page. Move something, or go on in a table on another page.") }

    func stopResizing() {
        tables?.resized = nil
        tableChanged()
    }

    /// `p`: in this view.
    func fillCells(to p: CGPoint, ends: Bool) {
        guard let tables, let t = tables.table, let i = pageOf(t.id) else { return }
        let doc = convert(p, to: contentView), o = pageOrigin(i)
        tables.fill(to: shown(t).place(at: CGPoint(x: doc.x - o.x, y: doc.y - o.y)), ends: ends)
    }

    func stopFilling() {
        tables?.endFilling()
        tableChanged()
    }

    /// In line with the middle of the page or with other tables, if it almost is.
    private func inLine(_ d: CGPoint, _ t: TableInfo, page i: Int) -> CGPoint {
        tableGuides = []
        guard abs(t.angle) < 0.001 else { return d }
        let near = 6 / scrollView.zoomScale, page = pageSize(i), r = CGRect(origin: t.origin, size: t.size).offsetBy(dx: d.x, dy: d.y)
        let others = pages[i].tables.filter { $0.id != t.id && abs($0.angle) < 0.001 }.map { CGRect(origin: $0.origin, size: $0.size) }
        var out = d
        for isDown in [true, false] {
            func three(_ r: CGRect) -> [CGFloat] { isDown ? [r.minX, r.midX, r.maxX] : [r.minY, r.midY, r.maxY] }
            var found = [(at: isDown ? page.width / 2 : page.height / 2, by: (isDown ? page.width / 2 : page.height / 2) - three(r)[1], other: CGRect?.none)]
            for o in others { for (a, b) in zip(three(o), three(r)) { found.append((a, a - b, o)) } }
            guard let best = found.min(by: { abs($0.by) < abs($1.by) }), abs(best.by) < near else { continue }
            if isDown { out.x += best.by } else { out.y += best.by }
            let along = isDown ? (r.minY, r.maxY) : (r.minX, r.maxX)
            let other = best.other.map { isDown ? ($0.minY, $0.maxY) : ($0.minX, $0.maxX) } ?? (0, isDown ? page.height : page.width)
            tableGuides.append((isDown, best.at, min(along.0, other.0), max(along.1, other.1)))
        }
        return out
    }

    /// By its handle or by its name.
    func dragTable(_ g: UIPanGestureRecognizer) {
        switch g.state {
        case .began:
            guard beginMovingTable() else { return }
            moveTable(by: g.translation(in: contentView))
        case .changed: moveTable(by: g.translation(in: contentView), snaps: true)
        case .ended:
            moveTable(by: g.translation(in: contentView), snaps: true)
            endMovingTable()
        case .cancelled, .failed: endMovingTable(cancelled: true)
        default: break
        }
    }

    @discardableResult
    func beginMovingTable() -> Bool {
        guard tableMove == nil, gesture == nil, let core = session?.core, let (table, i, isSelection) = movable else { return false }
        var outline = TableDrawing.outline(table).applying(table.toPage)
        tableMove = (table, i, isSelection, outline, .zero, tableHandle?.center ?? .zero)
        // Its ink is shown where the table goes.
        selectionDragging = true
        delegate?.canvasView(self, selectionFrameChanged: nil)
        if isSelection { takeInk() } else {
            if !core.selectTable(table.id, itself: false, ink: true) { core.clearSelection() }
            refreshSelection()
        }
        if let ink = core.selectionBounds?.intersection(CGRect(origin: .zero, size: pageSize(i))), !ink.isNull { outline = outline.union(ink) }
        tableMove?.outline = outline
        return true
    }

    /// `d`: from where it was, in points of the page.
    func moveTable(by d: CGPoint, snaps: Bool = false) {
        guard var move = tableMove else { return }
        // Deleted meanwhile on another device.
        guard let now = table(move.table.id), let i = pageOf(now.id) else { _ = endMovingTable(cancelled: true); return }
        move.by = TableHandle.kept(d, table: move.outline, page: pageSize(i))
        if snaps { move.by = TableHandle.kept(inLine(move.by, move.table, page: i), table: move.outline, page: pageSize(i)) }
        tableMove = move
        selectionTransform = CGAffineTransform(translationX: move.by.x, y: move.by.y)
        session?.core.setSelectionTransform(selectionTransform)
        selectionDirty = true
        if !move.isSelection {
            // With what may be changing in its cells.
            var t = tables?.shown(now) ?? now
            t.origin = CGPoint(x: move.table.origin.x + move.by.x, y: move.table.origin.y + move.by.y)
            draggedTable = t
            updateTable()
        }
        tableHandle?.center = CGPoint(x: move.handle.x + move.by.x * scrollView.zoomScale, y: move.handle.y + move.by.y * scrollView.zoomScale)
        setNeedsRender()
    }

    /// One step to undo; cancelled, the table and what is drawn on it are where they were.
    @discardableResult
    func endMovingTable(cancelled: Bool = false) -> Bool {
        guard let move = tableMove else { return false }
        (tableMove, draggedTable, tableGuides) = (nil, nil, [])
        let isMoved = !cancelled && hypot(move.by.x, move.by.y) > 0.01
        selectionDragging = false
        if !isMoved {
            selectionTransform = .identity
            session?.core.setSelectionTransform(.identity)
        }
        if move.isSelection {
            if isMoved { commitSelectionTransform() }
            leaveInk()
            if isMoved { selectionEdited() } else { refreshSelection() }
        } else if let core = session?.core {
            if isMoved {
                // What is typed is a step of its own.
                tables?.commit()
                if core.selectTable(move.table.id, ink: true) {
                    core.setSelectionTransform(CGAffineTransform(translationX: move.by.x, y: move.by.y))
                    core.commitSelection()
                }
            }
            core.clearSelection()
            if isMoved { tableEdited() } else { updateTable() }
            refreshSelection()
        }
        placeHandle()
        setNeedsRender()
        return isMoved
    }

    /// Without dragging: with the keys, or with VoiceOver. In points of the page.
    @discardableResult
    func nudgeTable(_ d: CGPoint) -> Bool {
        guard beginMovingTable() else { return false }
        moveTable(by: d)
        return endMovingTable()
    }

    static let nudges: [(key: String, by: CGPoint)] = [(UIKeyCommand.inputLeftArrow, CGPoint(x: -1, y: 0)), (UIKeyCommand.inputRightArrow, CGPoint(x: 1, y: 0)),
                                                       (UIKeyCommand.inputUpArrow, CGPoint(x: 0, y: -1)), (UIKeyCommand.inputDownArrow, CGPoint(x: 0, y: 1))]

    /// An arrow moves what is selected as a whole by a point; with Shift by 10.
    static func nudgeKeys(_ action: Selector) -> [UIKeyCommand] {
        nudges.flatMap { nudge in
            [UIKeyModifierFlags.shift, []].map { flags in
                let command = UIKeyCommand(input: nudge.key, modifierFlags: flags, action: action)
                command.wantsPriorityOverSystemBehavior = true
                return command
            }
        }
    }

    @objc func nudged(_ key: UIKeyCommand) {
        guard let by = Self.nudges.first(where: { $0.key == key.input })?.by else { return }
        let step: CGFloat = key.modifierFlags.contains(.shift) ? 10 : 1
        nudgeTable(CGPoint(x: by.x * step, y: by.y * step))
    }

    // MARK: Copied ones

    /// Of the notebook, for the ids of what is copied.
    var notebookKey: String { session?.info.id ?? "" }
    var isSecureSession: Bool { session?.isSecure == true }

    /// Cut, the formulas that read it wait for it: they read it again once it is pasted, on any page.
    func copyTable(_ id: String, cut: Bool) {
        guard let core = session?.core, core.selectTable(id, ink: true) else { return }
        copySelection()
        core.clearSelection()
        refreshSelection()
        guard cut else { return }
        cutTable = InkClipboard.board.changeCount
        tables?.close()
        if core.selectTable(id, ink: true) { core.deleteSelection() }
        refreshSelection()
        tableEdited()
        // The tool in use before may write with a finger: a tap has to choose where it goes.
        DispatchQueue.main.async { [weak self] in
            guard let self, hasCutTable, currentTool().kind != .select, currentTool().kind != .lasso else { return }
            delegate?.canvasViewWillOpenTable(self)
        }
    }

    private var hasCutTable: Bool { cutTable != nil && cutTable == InkClipboard.board.changeCount }
    private var canPasteHere: Bool { InkClipboard.hasContent || TableClipboard.hasContent }

    /// Cells outside a table become one.
    private func pasteAsTable(page: Int, at p: CGPoint) {
        guard let copied = TableClipboard.cells, let tables, let core = session?.core else { return }
        let width = min(CGFloat(copied.columns.count) * 120, pageSize(page).width), height = CGFloat(copied.rows.count) * TableInfo.rowHeight
        let at = CGPoint(x: min(max(0, p.x - width / 2), pageSize(page).width - width), y: min(max(24, p.y - height / 2), max(24, pageSize(page).height - height)))
        core.beginGroup()
        defer { core.endGroup() }
        guard let id = addTable(like: .blank(rows: copied.rows.count, columns: copied.columns.count, width: width, page: pages[page].id, at: at, name: newTableName), opens: false),
              let made = table(id) else { return }
        // Cells have no headers of their own.
        core.setSections(id, columns: false, headers: 0, footers: 0)
        tableEdited()
        delegate?.canvasViewWillOpenTable(self)
        tables.open(table(id) ?? made, at: TablePlace(row: 0, column: 0), types: false)
        tables.paste()
        tables.selectWhole()
    }

    // MARK: New ones

    /// From corner to corner, with lines of the usual size.
    private func newTable(from a: CGPoint, to b: CGPoint, page: Int) -> TableInfo? {
        let paper = CGRect(origin: .zero, size: pageSize(page))
        let r = CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)).intersection(paper)
        guard r.width >= 40, r.height >= 16 else { return nil }
        return .blank(rows: min(100, max(1, Int((r.height / TableInfo.rowHeight).rounded()))), columns: min(20, max(1, Int((r.width / 90).rounded()))),
                      width: r.width, page: pages[page].id, at: r.origin, name: newTableName)
    }

    private var newTableName: String {
        let taken = Set(pages.flatMap(\.tables).map { $0.name.lowercased() })
        var n = 1
        while taken.contains(loc("Table \(n)").lowercased()) { n += 1 }
        return loc("Table \(n)")
    }

    /// Where one of this size goes in the page in view: under what is in sight at the top, without covering other tables.
    private func newTable(rows: Int, columns: Int) -> TableInfo? {
        guard pages.indices.contains(shownPage) else { return nil }
        let size = pageSize(shownPage), width = min(CGFloat(columns) * 120, size.width - 96), height = CGFloat(rows) * TableInfo.rowHeight
        let seen = convert(CGRect(x: 0, y: topInset, width: bounds.width, height: max(1, bounds.height - topInset - bottomInset)), to: contentView)
            .offsetBy(dx: -pageOrigin(shownPage).x, dy: -pageOrigin(shownPage).y)
        let top = max(seen.minY, 0), room = max(0, min(seen.maxY, size.height) - top)
        var y = top + max(40, (room - height) * 0.4)
        let used = pages[shownPage].tables.map { t in TableDrawing.outline(t).applying(t.toPage).insetBy(dx: 0, dy: -12) }.sorted { $0.minY < $1.minY }
        let x = max(24, min((size.width - width) / 2, seen.midX - width / 2 < 24 ? 48 : (size.width - width) / 2))
        for other in used where other.intersects(CGRect(x: x, y: y - 24, width: width, height: height + 24)) { y = other.maxY + 30 }
        y = min(y, max(30, size.height - height - 24))
        return .blank(rows: rows, columns: columns, width: width, page: pages[shownPage].id, at: CGPoint(x: x, y: y), name: newTableName)
    }

    /// Shows where a table would go; without a size it goes away.
    func previewTable(rows: Int, columns: Int) { tableGhost = rows > 0 && columns > 0 ? newTable(rows: rows, columns: columns) : nil }

    func addTable(rows: Int, columns: Int) {
        tableGhost = nil
        if let t = newTable(rows: rows, columns: columns) { addTable(like: t) }
    }

    /// With the first cell ready to be written.
    @discardableResult
    private func addTable(like t: TableInfo, opens: Bool = true) -> String? {
        guard let session else { return nil }
        finishText()
        tables?.close()
        guard let id = session.core.addTable(page: t.page, at: t.origin, width: t.size.width, rows: t.rows.count, columns: t.columns.count, name: t.name) else {
            session.lastError = loc("This notebook can not have more tables.")
            return nil
        }
        session.didEdit()
        pages = session.info.pages
        setNeedsRender()
        guard opens, let added = table(id) else { return id }
        openTable(added, at: TablePlace(row: 0, column: 0))
        return id
    }

    // MARK: Menus

    private func tableItem(_ title: String, _ symbol: String, _ attributes: UIMenuElement.Attributes = [], isOn: Bool = false, _ run: @escaping (TableEditor) -> Void) -> UIAction {
        UIAction(title: title, image: UIImage(systemName: symbol), attributes: attributes, state: isOn ? .on : .off) { [weak self] _ in if let tables = self?.tables { run(tables) } }
    }

    /// Of the name of the one in use.
    func tableMenu(_ t: TableInfo) -> UIMenu {
        let id = t.id
        func select(_ run: @escaping (CanvasView) -> Void) -> (TableEditor) -> Void {
            { [weak self] tables in
                guard let self else { return }
                tables.close()
                guard session?.core.selectTable(id, ink: true) == true else { return }
                refreshSelection()
                run(self)
            }
        }
        return UIMenu(children: [
            UIMenu(options: .displayInline, children: [
                tableItem(loc("Rename…"), "character.cursor.ibeam") { [weak self] _ in self?.askTableName(t) },
                tableItem(loc("Move or Resize"), "arrow.up.left.and.down.right.and.arrow.up.right.and.down.left") { [weak self] tables in
                    guard let self else { return }
                    tables.close()
                    delegate?.canvasViewWillSelectWithArrow(self)
                    if session?.core.selectTable(id) == true { refreshSelection() }
                },
                tableItem(loc("Cut"), "scissors") { [weak self] _ in self?.copyTable(id, cut: true) },
                tableItem(loc("Copy"), "doc.on.doc") { [weak self] _ in self?.copyTable(id, cut: false) },
                tableItem(loc("Duplicate"), "plus.square.on.square", select { $0.duplicateSelection(); $0.clearSelection() })]),
            UIMenu(options: .displayInline, children: [
                tableItem(loc("Header Row"), "rectangle.topthird.inset.filled", isOn: t.headerRows > 0) { $0.toggleHeaders(columns: false) },
                tableItem(loc("Header Column"), "rectangle.leftthird.inset.filled", isOn: t.headerColumns > 0) { $0.toggleHeaders(columns: true) }]),
            UIMenu(options: .displayInline, children: [
                tableItem(loc("Delete Table"), "trash", .destructive) { [weak self] _ in self?.askToDeleteTables([id]) }]),
        ])
    }

    private func tableItem(_ title: String, _ symbol: String, _ run: @escaping (TableEditor) -> Void) -> UIAction { tableItem(title, symbol, [], run) }

    /// What can be done with the rows or the columns selected.
    private func lineMenu(columns: Bool) -> UIMenu {
        guard let tables, let t = tables.table, let area = tables.area else { return UIMenu() }
        let lines = columns ? area.columns : area.rows, count = columns ? t.columns.count : t.rows.count
        var items = [
            tableItem(columns ? loc("Add Column Before") : loc("Add Row Above"), "plus.rectangle") { $0.insertLine(columns: columns, after: false) },
            tableItem(columns ? loc("Add Column After") : loc("Add Row Below"), "plus.rectangle") { $0.insertLine(columns: columns, after: true) }]
        if lines.count == 1 {
            let i = lines.lowerBound
            items.append(tableItem(columns ? loc("Move Left") : loc("Move Up"), columns ? "arrow.left" : "arrow.up", i > 0 ? [] : .disabled) { $0.moveLine(columns: columns, from: i, to: i - 1) })
            items.append(tableItem(columns ? loc("Move Right") : loc("Move Down"), columns ? "arrow.right" : "arrow.down", i < count - 1 ? [] : .disabled) { $0.moveLine(columns: columns, from: i, to: i + 1) })
        }
        items.append(tableItem(columns ? loc("Fit Width to Contents") : loc("Fit Height to Contents"), columns ? "arrow.left.and.right" : "arrow.up.and.down") { tables in lines.forEach { tables.fit(columns: columns, $0) } })
        if !columns, lines.upperBound >= t.headerRows {
            let isTotal = t.rows[lines.lowerBound].role == .footer
            items.append(tableItem(loc("Totals from Here Down"), "sum", isOn: isTotal) { $0.toggleTotals() })
        }
        let many = lines.count > 1
        let delete = tableItem(columns ? (many ? loc("Delete \(lines.count) Columns") : loc("Delete Column")) : (many ? loc("Delete \(lines.count) Rows") : loc("Delete Row")),
                               "trash", .destructive) { $0.removeLines(columns: columns) }
        let place = columns ? TableInfo.letters(lines.lowerBound) : "\(lines.lowerBound + 1)"
        return UIMenu(title: columns ? loc("Column \(place)") : loc("Row \(place)"), children: [
            UIMenu(options: .displayInline, children: items), UIMenu(options: .displayInline, children: [delete])])
    }

    func showLineMenu(columns: Bool, _ i: Int, at p: CGPoint) { showMenu(lineMenu(columns: columns), at: p) }

    /// The right click on a cell with the table tool. False if there is none.
    private func showCellMenu(at point: CGPoint) -> Bool {
        let doc = convert(point, to: contentView)
        guard let tables, let i = pageIndex(at: doc), let found = table(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y), page: i) else { return false }
        let p = shown(found).place(at: CGPoint(x: doc.x - pageOrigin(i).x, y: doc.y - pageOrigin(i).y))
        if found.id != tables.table?.id || tables.area?.contains(p) != true { tables.open(found, at: p, types: false) }
        let many = (tables.area?.count ?? 1) > 1
        let canPaste = InkClipboard.board.hasStrings || TableClipboard.hasContent
        let edits = UIMenu(options: .displayInline, children: [
            tableItem(loc("Cut"), "scissors") { $0.copyCells(cut: true) },
            tableItem(loc("Copy"), "doc.on.doc") { $0.copyCells() },
            tableItem(loc("Paste"), "doc.on.clipboard", canPaste ? [] : .disabled) { $0.paste() }])
        edits.preferredElementSize = .small
        showMenu(UIMenu(children: [
            edits,
            UIMenu(options: .displayInline, children: [
                tableItem(loc("Paste Values"), "doc.on.clipboard", canPaste ? [] : .disabled) { $0.paste(values: true) },
                tableItem(loc("Autofill Cells"), "arrow.down.right.square") { $0.startFilling() },
                tableItem(loc("Fill with First Cell"), "arrow.down.to.line", many ? [] : .disabled) { $0.fill() }]),
            UIMenu(options: .displayInline, children: [
                UIMenu(title: loc("Row"), image: UIImage(systemName: "rectangle.split.1x2"), children: lineMenu(columns: false).children),
                UIMenu(title: loc("Column"), image: UIImage(systemName: "rectangle.split.2x1"), children: lineMenu(columns: true).children),
                UIMenu(title: loc("Table"), image: UIImage(systemName: "tablecells"), children: tableMenu(found).children)]),
        ]), at: point)
        return true
    }

    // MARK: Questions

    func askTableName(_ t: TableInfo) {
        guard let on = topController else { return }
        let alert = UIAlertController(title: loc("Rename Table"), message: loc("Formulas that use it follow the new name."), preferredStyle: .alert)
        alert.addTextField { field in
            field.text = t.name
            field.clearButtonMode = .whileEditing
            field.accessibilityLabel = loc("Name")
        }
        alert.addAction(UIAlertAction(title: loc("Cancel"), style: .cancel))
        let rename = UIAlertAction(title: loc("Rename"), style: .default) { [weak self, weak alert] _ in
            guard let self, let name = alert?.textFields?.first?.text else { return }
            tables?.commit()
            if name != t.name, session?.core.renameTable(t.id, name) != nil { tableEdited() }
        }
        alert.addAction(rename)
        alert.preferredAction = rename
        on.present(alert, animated: true)
    }

    private var topController: UIViewController? {
        var c = window?.rootViewController
        while let next = c?.presentedViewController, !next.isBeingDismissed { c = next }
        return c
    }

    /// Does something that deletes tables, after asking if others are calculated with them.
    func askToLose(_ ids: Set<String>, then delete: @escaping () -> Void) {
        tables?.commit()
        let gone = pages.flatMap(\.tables).filter { ids.contains($0.id) }
        let readers = gone.isEmpty ? 0 : session?.core.tableReaders(gone.map(\.id)) ?? 0
        guard readers > 0, let on = topController else { return delete() }
        let title = gone.count == 1 ? loc("Delete “\(gone[0].name)”?") : loc("Delete \(gone.count) Tables?")
        let error = Core.missingCell
        let message = readers == 1 ? loc("A formula in another table uses it: it will show \(error). Undo brings everything back.")
            : loc("\(readers) formulas in other tables use it: they will show \(error). Undo brings everything back.")
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: loc("Cancel"), style: .cancel))
        alert.addAction(UIAlertAction(title: loc("Delete"), style: .destructive) { _ in delete() })
        on.present(alert, animated: true)
    }

    func askToDeleteTables(_ ids: [String]) {
        askToLose(Set(ids)) { [weak self] in
            guard let self, let core = session?.core else { return }
            core.beginGroup()
            for id in ids { core.deleteTable(id) }
            core.endGroup()
            tableEdited()
        }
    }

    // MARK: For VoiceOver

    private var knownElements: (key: [String], elements: [TableElement]) = ([], [])

    /// Cells one by one, for the pages in view; nil: there are none.
    fileprivate var tableElements: [Any]? {
        let z = scrollView.zoomScale, o = viewOrigin
        let visible = CGRect(x: -o.x / z, y: -o.y / z, width: bounds.width / z, height: bounds.height / z)
        let near = pages.indices.filter { pageFrames.indices.contains($0) && !pages[$0].tables.isEmpty && pageFrames[$0].intersects(visible) }
        guard !near.isEmpty else { return nil }
        let isLarge = near.contains { pages[$0].tables.contains { $0.rows.count * $0.columns.count > 2000 } }
        let key = near.map { "\($0) \(pages[$0].id) \(pages[$0].tablesRevision)" } + [tables?.table?.id ?? "", tables?.address ?? "", tables?.isTyping == true ? "typing" : ""] + (isLarge ? ["\(Int(visible.minY / 100))"] : [])
        if knownElements.key == key { return knownElements.elements }
        var out: [TableElement] = []
        for i in near {
            for stored in pages[i].tables {
                let t = shown(stored), origin = pageOrigin(i)
                func element(_ r: CGRect) -> TableElement {
                    let e = TableElement(accessibilityContainer: contentView)
                    e.accessibilityFrameInContainerSpace = r.applying(t.toPage).offsetBy(dx: origin.x, dy: origin.y)
                    out.append(e)
                    return e
                }
                let isOpen = t.id == tables?.table?.id
                if !isOpen {
                    let name = element(TableDrawing.nameRect(t))
                    name.accessibilityLabel = loc("\(t.name), table") + ", " + loc("\(t.rows.count) rows") + ", " + loc("\(t.columns.count) columns")
                    name.accessibilityTraits = .header
                    name.accessibilityIdentifier = "table.\(t.name)"
                    name.onActivate = { [weak self] in self?.openTable(stored, at: TablePlace(row: 0, column: 0)) }
                }
                var rows = 0...(t.rows.count - 1)
                if t.rows.count * t.columns.count > 2000 {
                    let seen = visible.offsetBy(dx: -origin.x, dy: -origin.y).applying(t.toPage.inverted())
                    rows = t.lines(in: seen).rows
                }
                var next = t.cells(in: rows).startIndex
                for r in rows {
                    for c in t.columns.indices {
                        let place = TablePlace(row: r, column: c)
                        var cell: TableInfo.Cell?
                        if t.cells.indices.contains(next), t.cells[next].row == r, t.cells[next].column == c { (cell, next) = (t.cells[next], next + 1) }
                        // The field is there.
                        if isOpen, tables?.isTyping == true, tables?.place == place { continue }
                        let e = element(t.rect(place))
                        e.accessibilityLabel = "\(t.name), \(place.name)"
                        e.accessibilityValue = cell.map { $0.error.map(Core.errorTitle) ?? $0.text } ?? loc("Empty")
                        e.accessibilityIdentifier = "\(t.name).\(place.name)"
                        e.accessibilityTraits = isOpen && tables?.area?.contains(place) == true ? [.button, .selected] : .button
                        e.onActivate = { [weak self] in
                            guard let self, let tables else { return }
                            if tables.canPick { tables.pick(stored, place, place) } else if tables.table?.id == stored.id, tables.place == place, !tables.isWhole { tables.startTyping(edits: true) } else if tables.isOpen { tables.open(stored, at: place) } else { openTable(stored, at: place) }
                        }
                    }
                }
            }
        }
        knownElements = (key, out)
        return out
    }

    // MARK: - Edit menu (Mac)

    override var canBecomeFirstResponder: Bool { isMac || (tables?.isOpen == true && TableEditor.hasKeys) }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        switch action {
        case #selector(copy(_:)), #selector(cut(_:)), #selector(delete(_:)): return selectionPage != nil || tables?.isOpen == true
        case #selector(paste(_:)): return canPasteHere || (tables?.isOpen == true && InkClipboard.board.hasStrings)
        case #selector(selectAll(_:)): return tables?.isOpen == true || [.lasso, .select].contains(currentTool().kind)
        default: return super.canPerformAction(action, withSender: sender)
        }
    }

    override func copy(_ sender: Any?) {
        if let tables, tables.isOpen { tables.copyCells() } else { copySelection() }
    }
    override func cut(_ sender: Any?) {
        guard let tables, tables.isOpen else { return cutSelection() }
        tables.copyCells(cut: true)
    }
    override func delete(_ sender: Any?) {
        guard let tables, let table = tables.table else { return deleteSelection() }
        if tables.isWhole { askToDeleteTables([table.id]) } else { tables.clear() }
    }
    /// Everything on the page in view, or the table in use.
    override func selectAll(_ sender: Any?) {
        if let tables, tables.isOpen { return tables.selectWhole() }
        guard let session, pages.indices.contains(shownPage) else { return }
        let page = CGRect(origin: .zero, size: pageSize(shownPage)).insetBy(dx: -50, dy: -50)
        _ = session.core.selectLasso(page: pages[shownPage].id, points: Self.corners(page))
        refreshSelection()
    }
    /// Where the pointer is.
    override func paste(_ sender: Any?) {
        if let tables, tables.isOpen, !tables.isWhole, !InkClipboard.hasContent { tables.paste(); return }
        paste(at: pointer ?? CGPoint(x: bounds.midX, y: bounds.midY))
    }

    override var keyCommands: [UIKeyCommand]? {
        if let tables, tables.isOpen, !tables.isTyping {
            return [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow, UIKeyCommand.inputEscape,
                    UIKeyCommand.inputDelete, "\r", "\t"].map { UIKeyCommand(input: $0, modifierFlags: [], action: #selector(tableKey(_:))) } + (tables.isWhole ? Self.nudgeKeys(#selector(nudged(_:))) : [])
        }
        guard selectionPage != nil else { return nil }
        return [UIKeyCommand(input: UIKeyCommand.inputDelete, modifierFlags: [], action: #selector(delete(_:))),
                UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(deselect))] + (selectsOneTable ? Self.nudgeKeys(#selector(nudged(_:))) : [])
    }

    @objc private func deselect() { clearSelection() }

    @objc private func undoTap() {
        #if PENCIL_DIAGNOSTICS
        session?.pencilCounts.undoTaps += 1
        #endif
        session?.undo()
    }
    @objc private func redoTap() { session?.redo() }

    // MARK: - Pencil double tap and squeeze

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

    #if DEBUG
    // MARK: - Self test

    /// Two fingers turning by `degrees` in the middle of the view, held for
    /// `hold` seconds before lifting (the simulator can not be scripted to do it).
    func simulateTurn(degrees: CGFloat, hold: Double) async {
        let point = convert(CGPoint(x: bounds.midX, y: bounds.midY), to: contentView)
        let angle = degrees * .pi / 180
        turn(.began, angle: 0, velocity: 0, at: point)
        for i in 1...30 {
            try? await Task.sleep(for: .milliseconds(16))
            turn(.changed, angle: angle * CGFloat(i) / 30, velocity: 0, at: point)
        }
        try? await Task.sleep(for: .seconds(hold))
        turn(.ended, angle: angle, velocity: 0, at: point)
    }

    /// The menu of a right click in the middle of the view.
    func simulateSecondaryClick() { showMenu(at: CGPoint(x: bounds.midX, y: bounds.midY)) }

    /// The right click menu of the n-th text box of the page in view (from 1).
    func simulateTextMenu(_ n: Int) {
        guard pages.indices.contains(shownPage), pages[shownPage].texts.indices.contains(n - 1) else { return }
        let t = pages[shownPage].texts[n - 1], o = pageOrigin(shownPage)
        let c = CGPoint(x: 12, y: t.size.height / 2).applying(t.toPage)
        showMenu(at: convert(CGPoint(x: o.x + c.x, y: o.y + c.y), from: contentView))
    }

    /// Shaky strokes with the current tool along both edges of the ruler, and one
    /// too far from it to follow it.
    func simulateRulerStrokes() {
        guard let session, !pages.isEmpty, let style = inkStyle(currentTool()) else { return }
        let c = ruler.center, along = CGVector(dx: cos(ruler.angle), dy: sin(ruler.angle)), z = scrollView.zoomScale, o = viewOrigin
        for away in [-RulerView.thickness / 2 - 10, RulerView.thickness / 2 - 10, RulerView.thickness / 2 + RulerView.reach + 20] {
            let points = (0...200).map { i in
                let u = CGFloat(i) - 100, d = away + (i == 0 ? 0 : 6 * sin(CGFloat(i) / 7))
                return CGPoint(x: c.x + along.dx * u * 1.6 - along.dy * d, y: c.y + along.dy * u * 1.6 + along.dx * d)
            }
            let edge = rulerGuide(at: points[0], clearance: CGFloat(style.width) / 2)
            let doc = points.map { p in
                let q = CGPoint(x: (p.x - o.x) / z, y: (p.y - o.y) / z)
                return edge?.project(q) ?? q
            }
            guard let page = pageIndex(at: doc[0]), session.core.beginStroke(page: pages[page].id, style: style) else { continue }
            session.core.addSamples(doc.enumerated().map { i, p in
                InkSample(x: Float(p.x - pageOrigin(page).x), y: Float(p.y - pageOrigin(page).y), pressure: 0.12,
                          altitude: .pi / 3, azimuth: 0, timestamp: Double(i) / 240)
            })
            session.core.endStroke()
            if edge != nil { ruler.drawnLength = hypot(doc[200].x - doc[0].x, doc[200].y - doc[0].y) }
        }
        session.didEdit()
        documentChanged()
    }

    /// Milliseconds spent on each movement of the mouse: a stroke, a text box dragged
    /// with the tool, and one moved with its handle.
    func measureInput() -> String {
        guard let session, pages.indices.contains(shownPage) else { return "" }
        let n = 300
        func each(_ body: () -> Void) -> String {
            let start = CACurrentMediaTime()
            body()
            return String(format: "%.2f ms", (CACurrentMediaTime() - start) * 1000 / Double(n))
        }
        var out: [String] = []
        let sample = { (i: Int) in
            InkSample(x: Float(60 + i), y: Float(300 + 40 * sin(Double(i) / 9)), pressure: 0.12, altitude: .pi / 2, azimuth: 0, timestamp: Double(i) / 500)
        }
        for draws in [true, false] {
            _ = session.core.beginStroke(page: pages[shownPage].id, style: InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2))
            activePage = shownPage
            out.append("stroke\(draws ? ", drawn" : ""): " + each {
                for i in 0..<n {
                    session.core.addSamples([sample(i)])
                    activeMesh = GPUMesh(session.core.activeMesh(), device: renderer.device)
                    if draws { renderInput() }
                }
            })
            session.core.cancelStroke()
        }
        (activeMesh, activePage) = (nil, nil)
        if let box = pages[shownPage].texts.first {
            out.append("text box, drawn: " + each {
                for i in 0..<n {
                    draggedText = box.moved(by: CGPoint(x: i % 60, y: i % 40))
                    renderInput()
                }
            })
            draggedText = nil
            write(box, page: shownPage)
            out.append("handle: " + each { editor?.simulateMove(n) })
            finishText()
            // Back where it was.
            if session.core.undo() { session.didEdit() }
            documentChanged()
        }
        return out.joined(separator: "\n")
    }

    /// Text boxes in several styles on the page in view.
    func addSampleTexts() {
        guard let session, pages.indices.contains(shownPage), pages[shownPage].texts.isEmpty else { return }
        let long = "A text box wraps at its width, whatever is typed in it. The lines are the same while writing and after, at every zoom and in the exported PDF."
        let samples: [(String, CGFloat, CGFloat, CGFloat?, CGFloat, TextStyle)] = [
            ("Lens equation", 60, 60, nil, 0, TextStyle(font: AppFont(rawValue: "Georgia"), size: 28, color: 0x1E4FD8FF, bold: true)),
            (long, 60, 120, 230, 0, TextStyle(size: 14)),
            (long, 330, 120, 200, 0, TextStyle(font: .serif, size: 14, align: .center, italic: true)),
            ("Two lines,\naligned right", 330, 330, 200, 0, TextStyle(font: AppFont(rawValue: "Noteworthy"), size: 18, color: 0xD2281EFF, align: .right)),
            ("Turned 20°", 80, 330, nil, .pi / 9, TextStyle(font: .monospaced, size: 16, color: 0x1E8C3AFF)),
        ]
        for (text, x, y, width, angle, style) in samples {
            var box = TextBoxInfo(page: pages[shownPage].id, origin: CGPoint(x: x, y: y), size: .zero, angle: angle, text: text, style: style)
            box.size.width = width ?? box.naturalWidth + 1
            box.size.height = TextLayout(box).used.height
            _ = session.core.addText(box)
        }
        session.didEdit()
        documentChanged()
    }

    /// Clicks with the arrow on the first two text boxes, with Shift on the second,
    /// and an area being drawn.
    func simulateClicks() {
        guard pages.indices.contains(shownPage) else { return }
        for (i, t) in pages[shownPage].texts.prefix(2).enumerated() {
            clicked(CGPoint(x: 8, y: t.size.height / 2).applying(t.toPage), page: shownPage, extends: i > 0)
        }
        gesture = .area(page: shownPage, start: CGPoint(x: 300, y: 320), end: CGPoint(x: 560, y: 480), extends: true)
        setNeedsRender()
    }

    /// The lasso around all of the page in view, then turned by 15° and made smaller.
    func simulateLasso(lifts: Bool) {
        guard let session, pages.indices.contains(shownPage) else { return }
        let size = pageSize(shownPage)
        let around = [CGPoint(x: -9, y: -9), CGPoint(x: size.width + 9, y: -9), CGPoint(x: size.width + 9, y: size.height + 9), CGPoint(x: -9, y: size.height + 9)]
        _ = session.core.selectLasso(page: pages[shownPage].id, points: around)
        refreshSelection()
        guard let b = session.core.selectionBounds else { return }
        let c = CGAffineTransform(translationX: b.midX, y: b.midY).rotated(by: .pi / 12).scaledBy(x: 0.6, y: 0.6)
        selectionTransform = c.translatedBy(x: -b.midX, y: -b.midY)
        session.core.setSelectionTransform(selectionTransform)
        if lifts, commitSelectionTransform() { selectionEdited() }
        selectionDirty = true
        setNeedsRender()
    }

    /// Opens the editor as a tap would: on a text box of the page in view (from 1)
    /// or, with 0, on an empty place, where something is typed.
    func simulateWriting(_ n: Int) {
        guard pages.indices.contains(shownPage) else { return }
        let o = pageOrigin(shownPage), texts = pages[shownPage].texts
        if texts.indices.contains(n - 1) {
            let c = CGPoint(x: texts[n - 1].size.width / 2, y: texts[n - 1].size.height / 2).applying(texts[n - 1].toPage)
            textTapped(at: CGPoint(x: o.x + c.x, y: o.y + c.y))
        } else {
            textTapped(at: CGPoint(x: o.x + 120, y: o.y + 480))
            (UIResponder.edited as? UIKeyInput)?.insertText("Typed here")
        }
    }

    /// Writes and formats a new text box as typing and choosing would; returns what
    /// was not as expected. It stays open.
    /// `selects`: then it is closed, and formatted as a selected box.
    func simulateFormatting(selects: Bool) async -> String {
        guard pages.indices.contains(shownPage) else { return "no page" }
        let o = pageOrigin(shownPage)
        // Written the time before.
        if let old = text(at: CGPoint(x: 90, y: 90), page: shownPage), old.text.hasPrefix("Shopping"), session?.core.deleteText(old.id) == true {
            session?.didEdit()
            documentChanged()
        }
        textTapped(at: CGPoint(x: o.x + 90, y: o.y + 90))
        guard let editor else { return "no editor" }
        var out = await editor.simulateFormatting()
        guard selects else { return out }
        delegate?.canvasViewWillSelectWithArrow(self)
        finishText()
        func box() -> TextBoxInfo? { pages[shownPage].texts.first { $0.text.hasPrefix("Shopping") } }
        guard let before = box() else { return out + "\nnot saved" }
        clicked(CGPoint(x: 12, y: before.size.height / 2).applying(before.toPage), page: shownPage, extends: false)
        format(.font(AppFont(rawValue: "Noteworthy")))
        guard let font = box() else { return out + "\nlost" }
        if font.style.font.rawValue != "Noteworthy" || font.lists != before.lists { out += "\nselected font: \(font)" }
        format(.align(.right))
        session?.undo()
        if box() != font { out += "\nselected undo: \(String(describing: box()))" }
        format(.align(.center))
        return out
    }

    /// Launch with `-selftest YES`: draws synthetic handwriting-like strokes
    /// (pressure in the range measured on a real Pencil), a highlighter and a
    /// partial erase through the same core calls the Pencil uses.
    /// Only the pencil, for `-testPencil`: light to firm, small writing, sizes, leans and crossings.
    func drawPencilTest() {
        guard let session, !pages.isEmpty else { return }
        let core = session.core, page = pages[0].id
        var t = 0.0
        func stroke(_ width: Float, color: UInt32 = 0x38383CFF, azimuth: Double = 0, _ n: Int = 240, _ f: (Double) -> (x: Double, y: Double, pressure: Double, altitude: Double)) {
            guard core.beginStroke(page: page, style: InkStyle(tool: .pencil, color: color, width: width)) else { return }
            core.addSamples((0...n).map { i in
                let s = f(Double(i) / Double(n))
                t += 1.0 / 240
                return InkSample(x: Float(s.x), y: Float(s.y), pressure: Float(s.pressure), altitude: Float(s.altitude), azimuth: Float(azimuth), timestamp: t)
            })
            core.endStroke()
        }
        // The same line pressed little, as in writing, and hard; then from the least to the most.
        for (i, pressure) in [0.02, 0.12, 0.45].enumerated() {
            stroke(2.4) { u in (50 + u * 150, 60 + Double(i) * 22 + 3 * sin(u * 12), pressure, 1.1) }
        }
        stroke(2.4) { u in (230 + u * 310, 60, 0.01 + 0.5 * u, 1.1) }
        for (i, width) in [Float(1.4), 2.4, 5, 9].enumerated() {
            stroke(width) { u in (230 + Double(i) * 80 + u * 65, 92 + 8 * sin(u * 9), 0.15, 1.1) }
        }
        // Small and ordinary writing.
        for (y, high, width) in [(140.0, 5.0, Float(1.4)), (158, 5, 1.4), (190, 11, 2.4)] {
            stroke(width, 1400) { u in
                let a = u * (high < 8 ? 260 : 130)
                return (50 + u * 480 + high * 0.55 * sin(a), y - high * 0.5 * (1 + cos(a)) * (0.75 + 0.25 * sin(a * 0.21)), 0.06 + 0.1 * (0.5 - 0.5 * sin(a)), 1.05)
            }
        }
        // Shading with the lead on its side, then hatching that crosses itself.
        stroke(2.4, azimuth: .pi / 4, 500) { u in (50 + u * 150, 225 + 60 * abs(sin(u * 10 * .pi / 2)), 0.12, 0.3) }
        for k in 0..<14 {
            stroke(2.4, 60) { u in (230 + Double(k) * 7 + u * 30, 225 + u * 60, 0.15, 1.1) }
            if k % 2 == 0 { stroke(2.4, 60) { u in (225 + u * 130, 228 + Double(k) * 4, 0.12, 1.1) } }
        }
        stroke(4, 500) { u in (460 + 55 * sin(u * 4 * .pi), 255 + 28 * sin(u * 8 * .pi + 0.4), 0.2, 1.1) }
        stroke(2.4, color: 0xD2281EFF) { u in (50 + u * 220, 310 + 5 * sin(u * 14), 0.04 + 0.25 * u, 1.1) }
        stroke(2.4, color: 0x1E4FD8FF) { u in (300 + u * 220, 310 + 5 * sin(u * 14), 0.04 + 0.25 * u, 1.1) }
        session.didEdit()
        documentChanged()
    }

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
    #endif
}

/// A cell, or the name of a table, for who can not see it.
private final class TableElement: UIAccessibilityElement {
    var onActivate: () -> Void = {}

    override func accessibilityActivate() -> Bool {
        onActivate()
        return true
    }
}
