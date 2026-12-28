import UIKit

/// What moves a whole table: it stands beside the one in use, over the page and not in it, so it
/// has the same size at any zoom and what draws and scrolls never gets its touches.
final class TableHandle: UIView {
    /// For the finger; what is seen is smaller.
    static let side: CGFloat = 44
    private static let seen: CGFloat = 30
    private let disk = UIView()
    private let arrows = UIImageView(image: UIImage(systemName: "arrow.up.and.down.and.arrow.left.and.right",
                                                    withConfiguration: UIImage.SymbolConfiguration(pointSize: 14, weight: .semibold)))
    private(set) weak var canvas: CanvasView?
    var colors: (accent: UInt32, paper: UInt32, line: UInt32) = (0x00675E, 0xFFFFFF, 0) {
        didSet { if colors != oldValue { paint() } }
    }
    private var isHeld = false { didSet { paint() } }

    init(_ canvas: CanvasView) {
        self.canvas = canvas
        super.init(frame: CGRect(x: 0, y: 0, width: Self.side, height: Self.side))
        disk.frame = bounds.insetBy(dx: (Self.side - Self.seen) / 2, dy: (Self.side - Self.seen) / 2)
        disk.layer.cornerRadius = Self.seen / 2
        disk.layer.shadowColor = UIColor.black.cgColor
        (disk.layer.shadowOpacity, disk.layer.shadowRadius, disk.layer.shadowOffset) = (0.18, 4, CGSize(width: 0, height: 1))
        disk.isUserInteractionEnabled = false
        arrows.contentMode = .center
        arrows.frame = disk.bounds
        disk.addSubview(arrows)
        addSubview(disk)
        let pan = UIPanGestureRecognizer(target: self, action: #selector(dragged(_:)))
        pan.maximumNumberOfTouches = 1
        addGestureRecognizer(pan)
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tapped)))
        addInteraction(UIPointerInteraction(delegate: nil))
        isAccessibilityElement = true
        accessibilityIdentifier = "table.move"
        accessibilityLabel = loc("Move Table")
        accessibilityTraits = .button
        accessibilityHint = loc("Selects the whole table. Drag it to move the table on the page.")
        accessibilityCustomActions = [(loc("Move Up"), 0, -1), (loc("Move Down"), 0, 1), (loc("Move Left"), -1, 0), (loc("Move Right"), 1, 0)].map { name, x, y in
            UIAccessibilityCustomAction(name: name) { [weak self] _ in self?.canvas?.nudgeTable(CGPoint(x: x * 20, y: y * 20)) ?? false }
        }
        paint()
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    private func paint() {
        disk.backgroundColor = UIColor(rgb: isHeld ? colors.accent : colors.paper)
        disk.layer.borderWidth = 1
        disk.layer.borderColor = UIColor(rgb: isHeld ? colors.accent : colors.line).cgColor
        arrows.tintColor = UIColor(rgb: isHeld ? colors.paper : colors.accent)
    }

    @objc private func tapped() { canvas?.tables?.selectWhole() }
    override func accessibilityActivate() -> Bool {
        tapped()
        return true
    }

    @objc private func dragged(_ g: UIPanGestureRecognizer) {
        isHeld = g.state == .began || g.state == .changed
        canvas?.dragTable(g)
    }

    /// The middle of the handle, where all of it can be touched and nothing of the table is under it: at the
    /// left of the first row, above, along the sides that are in sight, or below. `table`: with its name and
    /// what is around it; `top`: of its first row; `below`: room for what adds lines; `room`: what the bars leave free. When the table fills all
    /// of that there is only its corner.
    static func place(table: CGRect, top: CGFloat, below: CGFloat, room: CGRect) -> CGPoint? {
        guard table.intersects(room), room.width >= side, room.height >= side else { return nil }
        let half = side / 2, free = room.insetBy(dx: half, dy: half)
        func x(_ v: CGFloat) -> CGFloat { min(max(v, free.minX), free.maxX) }
        func y(_ v: CGFloat) -> CGFloat { min(max(v, free.minY), free.maxY) }
        let beside = min(y(top), max(table.minY, table.maxY - half)), along = min(x(table.minX + half), max(table.minX, table.maxX - half))
        let places = [CGPoint(x: table.minX - half, y: beside), CGPoint(x: along, y: table.minY - half),
                      CGPoint(x: table.maxX + below + half, y: beside), CGPoint(x: along, y: table.maxY + below + half)]
        return places.first { free.insetBy(dx: -0.5, dy: -0.5).contains($0) } ?? CGPoint(x: free.minX, y: free.minY)
    }

    /// How far a table can go by `d`, to stay on the page; one that is larger covers it.
    static func kept(_ d: CGPoint, table: CGRect, page: CGSize) -> CGPoint {
        func keep(_ d: CGFloat, _ low: CGFloat, _ high: CGFloat) -> CGFloat { min(max(d, min(low, high)), max(low, high)) }
        return CGPoint(x: keep(d.x, -table.minX, page.width - table.maxX), y: keep(d.y, -table.minY, page.height - table.maxY))
    }
}

/// On the edges of a table selected as a whole, to resize it, and at the end of the cells selected, to
/// fill others with them. Like the handle it is over the page, with the same size at any zoom.
final class TableDot: UIView {
    enum Kind: String { case right, bottom, corner, fill }
    let kind: Kind
    private let disk = UIView()
    private weak var canvas: CanvasView?

    init(_ kind: Kind, _ canvas: CanvasView) {
        (self.kind, self.canvas) = (kind, canvas)
        // A pointer needs less, and there are cells beside it.
        let side: CGFloat = isMac ? 18 : TableHandle.side
        super.init(frame: CGRect(x: 0, y: 0, width: side, height: side))
        let seen: CGFloat = kind == .fill && isMac ? 9 : 13
        disk.frame = bounds.insetBy(dx: (side - seen) / 2, dy: (side - seen) / 2)
        disk.layer.cornerRadius = seen / 2
        disk.layer.borderWidth = 1.5
        disk.isUserInteractionEnabled = false
        disk.layer.shadowColor = UIColor.black.cgColor
        (disk.layer.shadowOpacity, disk.layer.shadowRadius, disk.layer.shadowOffset) = (0.25, 2, CGSize(width: 0, height: 1))
        addSubview(disk)
        let pan = UIPanGestureRecognizer(target: self, action: #selector(dragged(_:)))
        pan.maximumNumberOfTouches = 1
        addGestureRecognizer(pan)
        isAccessibilityElement = true
        accessibilityIdentifier = "table.\(kind.rawValue)"
        accessibilityLabel = kind == .fill ? loc("Autofill Cells") : loc("Resize Table")
        guard kind != .fill else { return }
        accessibilityCustomActions = [(loc("Larger"), CGFloat(20)), (loc("Smaller"), -20)].map { name, by in
            UIAccessibilityCustomAction(name: name) { [weak self] _ in
                guard let self, let canvas = self.canvas else { return false }
                canvas.resizeTable(kind, by: CGPoint(x: by, y: by), ends: true)
                return true
            }
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    func paint(_ color: UInt32, paper: UInt32) {
        disk.backgroundColor = UIColor(rgb: color)
        disk.layer.borderColor = UIColor(rgb: paper).cgColor
    }

    @objc private func dragged(_ g: UIPanGestureRecognizer) {
        guard let canvas else { return }
        let ends = g.state == .ended
        guard ends || g.state == .began || g.state == .changed else {
            return kind == .fill ? canvas.stopFilling() : canvas.stopResizing()
        }
        if kind == .fill { canvas.fillCells(to: g.location(in: canvas), ends: ends) } else {
            canvas.resizeTable(kind, by: canvas.pageTranslation(g), keepsShape: g.modifierFlags.contains(.shift), ends: ends)
        }
    }
}
