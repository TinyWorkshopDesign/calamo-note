import UIKit

/// A straight line that ink follows, in the coordinates of whoever made it.
struct InkGuide {
    var point: CGPoint
    /// Unit vector.
    var direction: CGVector

    /// The nearest point of the line.
    func project(_ p: CGPoint) -> CGPoint {
        let along = (p.x - point.x) * direction.dx + (p.y - point.y) * direction.dy
        return CGPoint(x: point.x + direction.dx * along, y: point.y + direction.dy * along)
    }
}

/// Ruler lying over the page: it stays where it is on screen while the page
/// scrolls and zooms under it. One finger moves it, two turn it; the Pencil goes
/// through to the canvas, which keeps the ink on the edge.
final class RulerView: UIView, UIGestureRecognizerDelegate {
    static let thickness: CGFloat = 84
    /// Ink starting this far outside an edge (screen points) still follows it.
    static let reach: CGFloat = 18
    /// Page points in a millimeter.
    static let millimeter: CGFloat = 72 / 25.4
    private static let snapStep = CGFloat.pi / 12
    private static let snapReach = 2 * CGFloat.pi / 180

    /// Pencil touches on the ruler.
    var onPencil: ((Set<UITouch>, UIEvent?, UITouch.Phase) -> Void)?
    /// A tap on the angle, or a right click anywhere (superview coordinates).
    var onMenu: ((CGPoint) -> Void)?
    var onGrab: (() -> Void)?
    /// It reached a multiple of 15° (superview coordinates).
    var onSnap: ((CGPoint) -> Void)?

    /// Clockwise, from -90° (excluded) to 90°: turned half way round it is the
    /// same ruler, and the numbers are never upside down.
    private(set) var angle: CGFloat = 0
    /// What the fingers turned it to, before snapping.
    private var rawAngle: CGFloat = 0
    /// Where its center can be (superview coordinates).
    var area = CGRect.zero {
        didSet { if area != oldValue { center = kept(center) } }
    }
    /// Screen points per page point.
    var scale: CGFloat = 1 {
        didSet { if scale != oldValue, !isHidden { setNeedsDisplay() } }
    }
    /// Of the line being drawn along it, in page points: shown instead of the angle.
    var drawnLength: CGFloat? {
        didSet { if drawnLength != oldValue { updateReadout() } }
    }
    private let readout = UILabel()
    private var placed = false

    /// Off while the Pencil is down: a resting hand must not move the ruler.
    var isMovable = true {
        didSet { gestureRecognizers?.forEach { if !($0 is UIHoverGestureRecognizer) { $0.isEnabled = isMovable } } }
    }

    init() {
        super.init(frame: .zero)
        isOpaque = false
        isMultipleTouchEnabled = true
        contentMode = .redraw
        layer.shadowColor = UIColor.black.cgColor
        layer.shadowOpacity = 0.18
        layer.shadowRadius = 5
        layer.shadowOffset = .zero

        readout.font = .monospacedDigitSystemFont(ofSize: 15, weight: .semibold)
        readout.textAlignment = .center
        readout.bounds.size = CGSize(width: 76, height: 24)
        addSubview(readout)
        updateReadout()

        isAccessibilityElement = true
        accessibilityLabel = "Ruler"
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (ruler: RulerView, _: UITraitCollection) in
            ruler.setNeedsDisplay()
        }

        let fingers = NSNumber(value: UITouch.TouchType.direct.rawValue)
        let pointer = NSNumber(value: UITouch.TouchType.indirectPointer.rawValue)
        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned(_:)))
        pan.maximumNumberOfTouches = 2
        pan.allowedTouchTypes = [fingers, pointer]
        let turn = UIRotationGestureRecognizer(target: self, action: #selector(turned(_:)))
        turn.allowedTouchTypes = [fingers]
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        tap.allowedTouchTypes = [fingers, pointer]
        let click = UITapGestureRecognizer(target: self, action: #selector(clicked(_:)))
        click.buttonMaskRequired = .secondary
        click.allowedTouchTypes = [pointer]
        for g in [pan, turn, tap, click] {
            g.delegate = self
            addGestureRecognizer(g)
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    // MARK: - Placement

    /// Fits a view of this size: the ends stay out of sight wherever it is.
    func fit(_ size: CGSize) {
        let length = (2 * hypot(size.width, size.height) + 100).rounded()
        if bounds.width != length {
            bounds = CGRect(x: 0, y: 0, width: length, height: Self.thickness)
            layer.shadowPath = UIBezierPath(rect: bounds).cgPath
            readout.center = CGPoint(x: bounds.midX, y: bounds.midY)
        }
        if !placed, !area.isEmpty {
            placed = true
            center = CGPoint(x: area.midX, y: area.midY)
        }
    }

    /// Turns it about its center; `degrees` counterclockwise, as shown.
    func setAngle(degrees: CGFloat) {
        rawAngle = -degrees * .pi / 180
        apply(rawAngle)
    }

    private func apply(_ a: CGFloat) {
        // Same line within half a turn.
        var n = a.remainder(dividingBy: .pi)
        if n <= -.pi / 2 + 1e-6 { n += .pi }
        angle = n
        transform = CGAffineTransform(rotationAngle: n)
        readout.transform = CGAffineTransform(rotationAngle: -n)
        updateReadout()
    }

    private func kept(_ p: CGPoint) -> CGPoint {
        guard !area.isEmpty else { return p }
        return CGPoint(x: min(max(p.x, area.minX), area.maxX), y: min(max(p.y, area.minY), area.maxY))
    }

    /// Counterclockwise, from 0 to 179.
    private var degrees: Int {
        let d = Int((-angle * 180 / .pi).rounded())
        return ((d % 180) + 180) % 180
    }

    private func updateReadout() {
        if let drawnLength {
            readout.text = String(format: "%.1f cm", drawnLength / Self.millimeter / 10)
        } else {
            readout.text = "\(degrees)°"
            accessibilityValue = readout.text
        }
    }

    // MARK: - Edges

    /// The edge that ink starting at `p` follows, `clearance` outside it; nil if
    /// it starts away from the ruler. Everything in superview coordinates.
    func guide(at p: CGPoint, clearance: CGFloat) -> InkGuide? {
        guard !isHidden else { return nil }
        let along = CGVector(dx: cos(angle), dy: sin(angle))
        let across = CGVector(dx: -along.dy, dy: along.dx)
        let d = (p.x - center.x) * across.dx + (p.y - center.y) * across.dy
        guard abs(d) <= Self.thickness / 2 + Self.reach else { return nil }
        let out = (d < 0 ? -1 : 1) * (Self.thickness / 2 + clearance)
        return InkGuide(point: CGPoint(x: center.x + across.dx * out, y: center.y + across.dy * out), direction: along)
    }

    // MARK: - Touches

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { forward(touches, event, .began) }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { forward(touches, event, .moved) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { forward(touches, event, .ended) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { forward(touches, event, .cancelled) }

    private func forward(_ touches: Set<UITouch>, _ event: UIEvent?, _ phase: UITouch.Phase) {
        let pencil = touches.filter { $0.type == .pencil }
        if !pencil.isEmpty { onPencil?(pencil, event, phase) }
    }

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        guard let superview else { return }
        if g.state == .began { onGrab?() }
        guard g.state == .began || g.state == .changed else { return }
        let t = g.translation(in: superview)
        center = kept(CGPoint(x: center.x + t.x, y: center.y + t.y))
        g.setTranslation(.zero, in: superview)
    }

    @objc private func turned(_ g: UIRotationGestureRecognizer) {
        guard let superview else { return }
        if g.state == .began {
            onGrab?()
            rawAngle = angle
        }
        guard g.state == .began || g.state == .changed else { return }
        rawAngle += g.rotation
        g.rotation = 0
        let nearest = (rawAngle / Self.snapStep).rounded() * Self.snapStep
        let snaps = abs(rawAngle - nearest) < Self.snapReach
        let target = snaps ? nearest : rawAngle
        let before = angle
        // The point between the fingers stays under them.
        let pivot = g.location(in: superview)
        let delta = (target - before).remainder(dividingBy: .pi)
        let (c, s) = (cos(delta), sin(delta))
        let v = CGPoint(x: center.x - pivot.x, y: center.y - pivot.y)
        apply(target)
        center = kept(CGPoint(x: pivot.x + c * v.x - s * v.y, y: pivot.y + s * v.x + c * v.y))
        if snaps, abs(delta) > 1e-4 { onSnap?(pivot) }
    }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        let p = g.location(in: self)
        guard hypot(p.x - bounds.midX, p.y - bounds.midY) < 44 else { return }
        onMenu?(g.location(in: superview))
    }

    @objc private func clicked(_ g: UITapGestureRecognizer) { onMenu?(g.location(in: superview)) }

    /// Moved and turned at once.
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        g.view === self && other.view === self && (g is UIRotationGestureRecognizer || other is UIRotationGestureRecognizer)
    }

    // MARK: - Drawing

    private static let fill = UIColor { $0.userInterfaceStyle == .dark
        ? UIColor(red: 0.30, green: 0.31, blue: 0.34, alpha: 0.80) : UIColor(red: 0.87, green: 0.88, blue: 0.91, alpha: 0.74) }

    /// Centimeters on both edges at the size of the page, counted from the middle.
    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        Self.fill.setFill()
        ctx.fill(bounds)
        let mm = Self.millimeter * scale
        guard mm > 0.01 else { return }
        // Millimeters while there is room for them, then coarser marks.
        let step = [1, 5, 10, 50, 100, 500].first { CGFloat($0) * mm >= 3 } ?? 1000
        let labeled = [10, 20, 50, 100, 200, 500, 1000].first { CGFloat($0) * mm >= 30 } ?? 2000
        let font = UIFont.monospacedDigitSystemFont(ofSize: 10.5, weight: .medium)
        let text: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: UIColor.label.withAlphaComponent(0.75)]
        let marks = CGMutablePath()
        let count = Int(bounds.width / 2 / (CGFloat(step) * mm))
        for i in -count...count {
            let v = abs(i) * step
            let x = bounds.midX + CGFloat(i * step) * mm
            let length: CGFloat = v % labeled == 0 ? 15 : v % 10 == 0 && step < 10 ? 13 : v % 5 == 0 && step == 1 ? 10 : 6
            marks.move(to: CGPoint(x: x, y: 0))
            marks.addLine(to: CGPoint(x: x, y: length))
            marks.move(to: CGPoint(x: x, y: bounds.maxY))
            marks.addLine(to: CGPoint(x: x, y: bounds.maxY - length))
            // The middle belongs to the angle.
            guard v % labeled == 0, abs(x - bounds.midX) > 29 else { continue }
            let number = "\(v / 10)" as NSString
            let size = number.size(withAttributes: text)
            number.draw(at: CGPoint(x: x - size.width / 2, y: 15), withAttributes: text)
            number.draw(at: CGPoint(x: x - size.width / 2, y: bounds.maxY - 15 - size.height), withAttributes: text)
        }
        ctx.addPath(marks)
        ctx.setLineWidth(0.75)
        UIColor.label.withAlphaComponent(0.6).setStroke()
        ctx.strokePath()
        UIColor.label.withAlphaComponent(0.35).setStroke()
        ctx.setLineWidth(1)
        ctx.strokeLineSegments(between: [CGPoint(x: 0, y: 0.5), CGPoint(x: bounds.maxX, y: 0.5),
                                         CGPoint(x: 0, y: bounds.maxY - 0.5), CGPoint(x: bounds.maxX, y: bounds.maxY - 0.5)])
    }
}
