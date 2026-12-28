import SwiftUI
import UIKit

/// What can be touched on the table in use: the cell being written, its name, the letters and
/// numbers of its lines, and what adds a row. It lies in the zoomed content of the canvas, in
/// document points; the canvas draws all the rest.
final class TableOverlay: UIView {
    private unowned let tables: TableEditor
    let field: CellField
    private let name = UIButton(type: .system)
    private let adder = UIButton(type: .system)
    private let columnAdder = UIButton(type: .system)
    /// At two corners of the cells selected, to take more with a finger.
    private let ends = [UIView(), UIView()]
    private let grips: TableGrips
    /// Under what is written, over the old text.
    private let backdrop = UIView()

    var zoom: CGFloat = 1
    private var sharpness: CGFloat = 0
    private(set) var table: TableInfo?

    init(_ tables: TableEditor) {
        self.tables = tables
        field = CellField(tables, inBar: false)
        grips = TableGrips(tables)
        super.init(frame: .zero)
        layer.anchorPoint = .zero
        // Pages are light also when the app is dark.
        overrideUserInterfaceStyle = .light
        for v in [grips, backdrop, field, name, adder, columnAdder] + ends { addSubview(v) }
        for v in ends {
            v.isUserInteractionEnabled = false
            v.bounds.size = CGSize(width: 11, height: 11)
            v.layer.cornerRadius = 5.5
            v.layer.borderWidth = 1.5
        }
        backdrop.isUserInteractionEnabled = false
        field.borderStyle = .none
        field.accessibilityLabel = loc("Cell")
        tables.cellField = field
        name.showsMenuAsPrimaryAction = true
        name.accessibilityHint = loc("What can be done with the table")
        name.accessibilityIdentifier = "table.name"
        name.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(dragged(_:))))
        adder.addAction(UIAction { [weak tables] _ in tables?.addRow() }, for: .touchUpInside)
        adder.accessibilityIdentifier = "table.addRow"
        columnAdder.addAction(UIAction { [weak tables] _ in tables?.addColumn() }, for: .touchUpInside)
        columnAdder.accessibilityIdentifier = "table.addColumn"
        columnAdder.accessibilityLabel = loc("Add Column")
        for b in [adder, columnAdder] {
            b.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(stretched(_:))))
            b.accessibilityHint = loc("Drag to add more, or to take away empty ones.")
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    @objc private func dragged(_ g: UIPanGestureRecognizer) { tables.canvas?.dragTable(g) }

    /// Adds as many lines as it is dragged for, or takes away the empty ones.
    @objc private func stretched(_ g: UIPanGestureRecognizer) {
        guard let t = tables.table, let canvas = tables.canvas else { return }
        let columns = g.view === columnAdder, d = canvas.pageTranslation(g)
        let size = columns ? t.columns.last?.size : t.rows.last { $0.role != .footer }?.size
        let n = Int(((columns ? d.x : d.y) / max(1, size ?? 1)).rounded())
        switch g.state {
        case .began, .changed: tables.changeLines(columns: columns, by: n, ends: false)
        case .ended: tables.changeLines(columns: columns, by: n, ends: true)
        default: tables.changeLines(columns: columns, by: 0, ends: false)
        }
    }

    /// The row or the column whose name is there, for its menu.
    func line(at p: CGPoint) -> (columns: Bool, line: Int)? { grips.point(inside: convert(p, to: grips), with: nil) ? grips.selectLine(at: convert(p, to: grips)) : nil }

    /// The corner that stays where it is when a finger takes the other one, at a point of this view.
    func anchor(at p: CGPoint) -> TablePlace? {
        guard let area = tables.area else { return nil }
        for (i, v) in ends.enumerated() where !v.isHidden && hypot(v.center.x - p.x, v.center.y - p.y) * zoom < 18 {
            return i == 0 ? TablePlace(row: area.rows.upperBound, column: area.columns.upperBound) : TablePlace(row: area.rows.lowerBound, column: area.columns.lowerBound)
        }
        return nil
    }

    // Everything is outside the bounds or only in a part of them: the other cells belong to the canvas.
    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool {
        subviews.contains { $0.isUserInteractionEnabled && !$0.isHidden && $0.point(inside: convert(p, to: $0), with: event) }
    }

    /// `t`: as shown now. `ink`, `paper`: of the cell, `page`: the paper around it, `accent`: for what can be touched.
    func update(_ t: TableInfo, pageOrigin: CGPoint, ink: UInt32, paper: UInt32, page: UInt32, accent: UInt32, faint: UInt32) {
        table = t
        transform = CGAffineTransform(rotationAngle: t.angle)
        bounds.size = t.size
        center = CGPoint(x: pageOrigin.x + t.origin.x, y: pageOrigin.y + t.origin.y)
        let heads = TableDrawing.heads(t), nameRect = TableDrawing.nameRect(t, heads: true)

        // The name itself is drawn: this is the arrow after it, and where to touch.
        var c = UIButton.Configuration.plain()
        c.image = UIImage(systemName: "chevron.down", withConfiguration: UIImage.SymbolConfiguration(pointSize: 9 * t.scale, weight: .semibold))
        c.contentInsets = NSDirectionalEdgeInsets(top: 0, leading: 0, bottom: 0, trailing: 5 * t.scale)
        c.baseForegroundColor = UIColor(rgb: accent)
        name.configuration = c
        name.contentHorizontalAlignment = .trailing
        name.accessibilityLabel = t.name
        name.menu = tables.canvas?.tableMenu(t)
        name.frame = CGRect(x: nameRect.minX, y: nameRect.minY - 5 * t.scale, width: nameRect.width + 20 * t.scale, height: nameRect.height + 9 * t.scale)

        var a = UIButton.Configuration.plain()
        a.image = UIImage(systemName: "plus.circle", withConfiguration: UIImage.SymbolConfiguration(pointSize: 15, weight: .regular))
        a.imagePadding = 6
        a.contentInsets = NSDirectionalEdgeInsets(top: 8, leading: 0, bottom: 8, trailing: 8)
        a.baseForegroundColor = UIColor(rgb: accent)
        // Over what is drawn there it can still be read.
        a.background.backgroundColor = UIColor(rgb: page)
        a.background.cornerRadius = 8
        var title = AttributedString(loc("Add Row"), attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: 13, weight: .semibold)]))
        if t.footerRows > 0 {
            title += AttributedString(" " + loc("before the total"), attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: 13), .foregroundColor: UIColor(rgb: faint)]))
        }
        a.attributedTitle = title
        a.titleLineBreakMode = .byTruncatingTail
        adder.configuration = a
        adder.accessibilityLabel = loc("Add Row")
        adder.transform = .identity
        adder.bounds.size = adder.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize)
        adder.layer.anchorPoint = .zero
        // A little smaller with the table on an iPhone.
        let size = min(1, max(0.8, zoom)) / zoom
        adder.transform = CGAffineTransform(scaleX: size, y: size)
        adder.center = CGPoint(x: -heads.width, y: t.size.height + 2 / zoom)
        let place = CGRect(origin: adder.center, size: CGSize(width: adder.bounds.width * size, height: adder.bounds.height * size))
        if tables.canvas?.isCovered(place.applying(t.toPage), besides: t) == true {
            // Only the plus, where nothing is: under the numbers of the rows, under the other end, or beside the last row.
            a.attributedTitle = nil
            a.contentInsets = NSDirectionalEdgeInsets(top: 6, leading: 12, bottom: 12, trailing: 4)
            a.background.backgroundInsets = NSDirectionalEdgeInsets(top: 3, leading: 9, bottom: 9, trailing: 1)
            adder.configuration = a
            adder.transform = .identity
            adder.bounds.size = adder.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize)
            adder.transform = CGAffineTransform(scaleX: size, y: size)
            let w = adder.bounds.width * size, h = adder.bounds.height * size, y = t.size.height + 2 / zoom
            var places = [CGPoint(x: -w, y: y), CGPoint(x: t.size.width - w, y: y)]
            // The handle is beside the first one.
            if (t.size.height + heads.height) * zoom > 90 { places.append(CGPoint(x: -heads.width - w, y: t.size.height - h)) }
            adder.center = places.first { p in
                // What is seen of it, without the room for the finger.
                let seen = CGRect(x: p.x + 10 * size, y: p.y + 4 * size, width: w - 12 * size, height: h - 14 * size)
                return tables.canvas?.isCovered(seen.applying(t.toPage), besides: t) != true
            } ?? places[0]
        }

        var b = UIButton.Configuration.plain()
        b.image = a.image
        b.contentInsets = NSDirectionalEdgeInsets(top: 11, leading: 7, bottom: 11, trailing: 11)
        b.baseForegroundColor = UIColor(rgb: accent)
        b.background.backgroundColor = UIColor(rgb: page)
        b.background.backgroundInsets = NSDirectionalEdgeInsets(top: 8, leading: 4, bottom: 8, trailing: 8)
        b.background.cornerRadius = 8
        columnAdder.configuration = b
        columnAdder.transform = .identity
        columnAdder.bounds.size = columnAdder.systemLayoutSizeFitting(UIView.layoutFittingCompressedSize)
        columnAdder.layer.anchorPoint = CGPoint(x: 0, y: 0.5)
        columnAdder.transform = CGAffineTransform(scaleX: size, y: size)
        columnAdder.center = CGPoint(x: t.size.width, y: -heads.height / 2)

        // With a pointer the cells are dragged over.
        let area = !isMac && !tables.isWhole && !tables.isFilling && tables.isFresh && !tables.isByHand ? tables.area.map(t.rect) : nil
        for (i, v) in ends.enumerated() {
            v.isHidden = area == nil
            guard let area else { continue }
            v.backgroundColor = UIColor(rgb: accent)
            v.layer.borderColor = UIColor(rgb: paper).cgColor
            v.transform = CGAffineTransform(scaleX: 1 / zoom, y: 1 / zoom)
            v.center = i == 0 ? area.origin : CGPoint(x: area.maxX, y: area.maxY)
        }

        grips.table = t
        grips.zoom = zoom
        grips.frame = CGRect(x: -heads.width, y: -heads.height, width: t.size.width + heads.width, height: t.size.height + heads.height)

        if let p = tables.place, t.rows.indices.contains(p.row), t.columns.indices.contains(p.column), !tables.isWhole, (tables.area?.count ?? 1) == 1 || tables.isTyping {
            let r = t.rect(p), pad = TableDrawing.padding(t)
            let isBold = t.rows[p.row].role != .body || t.columns[p.column].role != .body || tables.style.bold
            // Only where it writes: the cell is drawn like the others until then.
            let writes = tables.isByHand || !tables.isFresh || field.isFirstResponder
            backdrop.isHidden = !writes
            backdrop.backgroundColor = UIColor(rgb: paper)
            backdrop.frame = r.insetBy(dx: 0.5, dy: 0.5)
            field.isHidden = false
            field.alpha = writes ? 1 : 0.02
            // Until then taps are for the cell: another one opens its menu.
            field.takesTouches = writes
            field.ink = ink
            let isWide = tables.isFormula && !tables.isFresh
            field.textFont = .monospacedDigitSystemFont(ofSize: tables.isByHand && !tables.isFresh ? t.letters * 1.4 : t.letters, weight: isBold ? .semibold : .regular)
            field.adjustsFontSizeToFitWidth = isWide
            field.minimumFontSize = t.letters * 0.6
            field.tintColor = UIColor(rgb: accent)
            field.textAlignment = isWide ? .left : tables.style.align?.paragraph ?? ([.number, .date, .formula].contains(tables.look?.kind) ? .right : .natural)
            field.frame = tables.isByHand ? r.insetBy(dx: 2, dy: 1) : r.insetBy(dx: pad, dy: 0)
            field.accessibilityLabel = loc("Cell \(p.name)")
        } else {
            field.isHidden = true
            backdrop.isHidden = true
        }
        applySharpness()
    }

    /// Draws the text again for the present zoom.
    func sharpen(_ pixelsPerPoint: CGFloat) {
        sharpness = pixelsPerPoint
        applySharpness()
    }

    private func applySharpness() {
        guard sharpness > 0 else { return }
        func apply(_ v: UIView, _ s: CGFloat) {
            if abs(v.contentScaleFactor - s) > 0.01 {
                v.contentScaleFactor = s
                v.setNeedsDisplay()
            }
            v.subviews.forEach { apply($0, s) }
        }
        apply(field, sharpness)
        apply(name, sharpness)
        apply(adder, sharpness / zoom)
        apply(columnAdder, sharpness / zoom)
    }
}

/// The letters over the columns and the numbers beside the rows: a tap selects the line, another opens
/// what can be done with it, a drag moves it, one at its end changes its size.
final class TableGrips: UIView, UIGestureRecognizerDelegate {
    private unowned let tables: TableEditor
    var table: TableInfo?
    var zoom: CGFloat = 1

    private enum Drag {
        case size(columns: Bool, line: Int, start: CGFloat)
        case move(columns: Bool, line: Int, to: Int)
    }
    private var drag: Drag?
    /// Where the last touch began: a drag is known only some points after.
    private var start = CGPoint.zero

    init(_ tables: TableEditor) {
        self.tables = tables
        super.init(frame: .zero)
        backgroundColor = .clear
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        let double = UITapGestureRecognizer(target: self, action: #selector(doubleTapped(_:)))
        double.numberOfTapsRequired = 2
        double.delegate = self
        tap.delegate = self
        addGestureRecognizer(tap)
        addGestureRecognizer(double)
        let pan = UIPanGestureRecognizer(target: self, action: #selector(dragged(_:)))
        pan.maximumNumberOfTouches = 1
        pan.delegate = self
        addGestureRecognizer(pan)
        if isMac { addInteraction(UIPointerInteraction(delegate: self)) }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// Letters are small on an iPhone: what is just outside counts too.
    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool {
        guard let table else { return false }
        let heads = TableDrawing.heads(table), reach = max(4 / zoom, 26 / zoom - heads.height)
        let outer = bounds.insetBy(dx: -reach, dy: 0).union(CGRect(x: 0, y: -reach * 0.5, width: bounds.width, height: 1))
        return outer.contains(p) && p.x < bounds.maxX + 6 / zoom && (p.x < heads.width || p.y < heads.height)
    }

    /// The line at a point, and whether it is at its end.
    private func line(at p: CGPoint) -> (columns: Bool, line: Int, atEnd: Bool)? {
        guard let table else { return nil }
        let heads = TableDrawing.heads(table), reach = 9 / zoom
        let columns = p.y < heads.height && p.x >= heads.width - reach
        let v = columns ? p.x - heads.width : p.y - heads.height
        let starts = columns ? table.left : table.top
        for i in 1..<max(starts.count, 1) where abs(starts[i] - v) < min(reach, (starts[i] - starts[i - 1]) / 3) { return (columns, i - 1, true) }
        let place = table.lines(in: CGRect(x: max(0, p.x - heads.width), y: max(0, p.y - heads.height), width: 0, height: 0))
        return (columns, columns ? place.columns.lowerBound : place.rows.lowerBound, false)
    }

    private func area(_ columns: Bool, _ i: Int) -> TableArea? {
        guard let table else { return nil }
        return columns ? TableArea(rows: 0...(table.rows.count - 1), columns: i...i) : TableArea(rows: i...i, columns: 0...(table.columns.count - 1))
    }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        guard let table, let at = line(at: g.location(in: self)), let area = area(at.columns, at.line) else { return }
        if tables.canPick {
            // The numbers of a column, without its title and its totals.
            let last = max(table.headerRows, table.rows.count - table.footerRows - 1)
            let rows = at.columns ? min(table.headerRows, last)...last : area.rows
            return tables.pick(table, TablePlace(row: rows.lowerBound, column: area.columns.lowerBound), TablePlace(row: rows.upperBound, column: area.columns.upperBound))
        }
        let now = tables.isWhole ? nil : tables.area
        if g.modifierFlags.contains(.shift), let now, at.columns ? now.rows == area.rows : now.columns == area.columns {
            return tables.select(TableArea(rows: min(now.rows.lowerBound, area.rows.lowerBound)...max(now.rows.upperBound, area.rows.upperBound),
                                           columns: min(now.columns.lowerBound, area.columns.lowerBound)...max(now.columns.upperBound, area.columns.upperBound)))
        }
        // Again on what is selected.
        if at.columns ? now?.rows == area.rows && now?.columns.contains(at.line) == true : now?.columns == area.columns && now?.rows.contains(at.line) == true {
            if let canvas = tables.canvas { canvas.showLineMenu(columns: at.columns, at.line, at: g.location(in: canvas)) }
            return
        }
        tables.select(area)
        tables.restKeys()
    }

    /// Selects the line at a point, if it is not among those selected.
    func selectLine(at p: CGPoint) -> (columns: Bool, line: Int)? {
        guard let at = line(at: p), let area = area(at.columns, at.line) else { return nil }
        let isIn = !tables.isWhole && (at.columns ? tables.area?.rows == area.rows && tables.area?.columns.contains(at.line) == true
                                                   : tables.area?.columns == area.columns && tables.area?.rows.contains(at.line) == true)
        if !isIn { tables.select(area) }
        return (at.columns, at.line)
    }

    /// At the end of a line: as large as what is in it.
    @objc private func doubleTapped(_ g: UITapGestureRecognizer) {
        if let at = line(at: g.location(in: self)), at.atEnd { tables.fit(columns: at.columns, at.line) }
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if g is UIPanGestureRecognizer { start = touch.location(in: self) }
        guard let tap = g as? UITapGestureRecognizer, let at = line(at: touch.location(in: self)) else { return true }
        return at.atEnd == (tap.numberOfTapsRequired == 2) || (tap.numberOfTapsRequired == 1 && !isMac)
    }

    @objc private func dragged(_ g: UIPanGestureRecognizer) {
        guard let table, let canvas = tables.canvas else { return }
        let p = g.location(in: self), heads = TableDrawing.heads(table)
        switch g.state {
        case .began:
            guard !tables.canPick, let at = line(at: start) else { return }
            tables.commit()
            let lines = at.columns ? table.columns : table.rows
            if at.atEnd {
                drag = .size(columns: at.columns, line: at.line, start: lines[at.line].size)
            } else {
                drag = .move(columns: at.columns, line: at.line, to: at.line)
                if let area = area(at.columns, at.line) { tables.select(area) }
                tables.stopTyping()
            }
        case .changed:
            switch drag {
            case .size(let columns, let i, let old):
                let size = min(max(12 * table.scale, old + (columns ? p.x - start.x : p.y - start.y)), columns ? .infinity : tables.most(row: i))
                tables.resized = { t in t.id == table.id ? (columns ? t.with(column: i, width: size) : t.with(row: i, height: size)) : t }
                canvas.tableChanged()
            case .move(let columns, let i, _):
                let v = columns ? p.x - heads.width : p.y - heads.height, starts = columns ? table.left : table.top
                var to = i
                while to > 0, v < (starts[to - 1] + starts[to]) / 2 { to -= 1 }
                while to < starts.count - 2, v > (starts[to + 1] + starts[to + 2]) / 2 { to += 1 }
                drag = .move(columns: columns, line: i, to: to)
                canvas.tableDrop = to == i ? nil : (columns, to > i ? to + 1 : to)
            case nil: break
            }
        case .ended:
            canvas.tableDrop = nil
            switch drag {
            case .size(let columns, let i, _):
                let shown = tables.resized?(table) ?? table
                tables.resized = nil
                tables.setSize(columns: columns, i, columns ? shown.columns[i].size : shown.rows[i].size)
            case .move(let columns, let i, let to): tables.moveLine(columns: columns, from: i, to: to)
            case nil: break
            }
            drag = nil
            canvas.tableChanged()
        default:
            drag = nil
            canvas.tableDrop = nil
            tables.resized = nil
            canvas.tableChanged()
        }
    }
}

extension TableGrips: UIPointerInteractionDelegate {
    func pointerInteraction(_ interaction: UIPointerInteraction, regionFor request: UIPointerRegionRequest, defaultRegion: UIPointerRegion) -> UIPointerRegion? {
        guard let at = line(at: request.location), at.atEnd else { return nil }
        return UIPointerRegion(rect: CGRect(x: request.location.x - 2, y: request.location.y - 2, width: 4, height: 4), identifier: at.columns)
    }

    func pointerInteraction(_ interaction: UIPointerInteraction, styleFor region: UIPointerRegion) -> UIPointerStyle? {
        UIPointerStyle(shape: .verticalBeam(length: 18), constrainedAxes: [])
    }
}

/// The signs of a formula, over the keyboard of an iPhone.
final class TableSigns: UIInputView {
    init(tables: TableEditor?) {
        super.init(frame: CGRect(x: 0, y: 0, width: 320, height: Self.height), inputViewStyle: .keyboard)
        allowsSelfSizing = true
        // Without it the page is seen through them.
        backgroundColor = .secondarySystemBackground
        let row = Self.row(tables, switches: true)
        addSubview(row)
        row.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: safeAreaLayoutGuide.leadingAnchor, constant: 6), row.trailingAnchor.constraint(equalTo: safeAreaLayoutGuide.trailingAnchor, constant: -6),
            row.topAnchor.constraint(equalTo: topAnchor), row.bottomAnchor.constraint(equalTo: bottomAnchor), row.heightAnchor.constraint(equalToConstant: Self.height),
        ])
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    static let height: CGFloat = 46

    /// `switches`: with the way back to the numbers.
    static func row(_ tables: TableEditor?, switches: Bool) -> UIStackView {
        let row = UIStackView()
        row.distribution = .fillProportionally
        func add(_ title: String, _ label: String? = nil, bold: Bool = true, _ run: @escaping (TableEditor) -> Void) {
            let b = UIButton(type: .system)
            b.setTitle(title, for: .normal)
            b.titleLabel?.font = .systemFont(ofSize: title.count > 1 ? 15 : 19, weight: bold ? .semibold : .regular)
            b.setTitleColor(.label, for: .normal)
            b.accessibilityLabel = label ?? title
            b.accessibilityIdentifier = "key.\(title)"
            b.addAction(UIAction { [weak tables] _ in
                UIDevice.current.playInputClick()
                if let tables { run(tables) }
            }, for: .touchUpInside)
            row.addArrangedSubview(b)
        }
        if switches { add("123", loc("Numbers")) { $0.useKeypad(true) } }
        let names: [(String, String?)] = [("=", loc("Equals")), ("+", loc("Plus")), ("−", loc("Minus")), ("×", loc("Times")), ("÷", loc("Divided by")),
                                          ("(", nil), (")", nil), (":", loc("To")), (Core.argumentSeparator, nil)]
        for (sign, label) in names { add(sign, label) { $0.insertOperator(sign) } }
        if !switches, let sum = Core.functions.first(where: { $0.english == "SUM" }) { add(sum.name) { $0.insertFunction("SUM") } }
        let more = UIButton(type: .system)
        more.setImage(UIImage(systemName: "function", withConfiguration: UIImage.SymbolConfiguration(pointSize: 16, weight: .semibold)), for: .normal)
        more.tintColor = .label
        more.accessibilityLabel = loc("Functions")
        more.showsMenuAsPrimaryAction = true
        more.menu = UIMenu(children: Core.functions.map { f in
            UIAction(title: f.name, subtitle: TableHelp.about(f.english)) { [weak tables] _ in tables?.insertFunction(f.english) }
        })
        row.addArrangedSubview(more)
        return row
    }
}

/// Numbers, and what else amounts and formulas need: the keyboard for a cell on an iPhone, and on an iPad
/// where the system keeps its own off the screen.
final class TableKeypad: UIInputView, UIInputViewAudioFeedback {
    private weak var tables: TableEditor?
    var enableInputClicksWhenVisible: Bool { true }

    private static let plain = UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 0.42, alpha: 1) : .white }
    private static let gray = UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 0.27, alpha: 1) : UIColor(rgb: 0xB4B8C1) }

    init(tables: TableEditor?) {
        self.tables = tables
        super.init(frame: CGRect(x: 0, y: 0, width: 390, height: 300), inputViewStyle: .keyboard)
        allowsSelfSizing = true
        let signs = TableSigns.row(tables, switches: false)
        let keys = UIStackView()
        (keys.axis, keys.spacing, keys.distribution) = (.vertical, 7, .fillEqually)
        let rows = [["1", "2", "3", "⌫"], ["4", "5", "6", "%"], ["7", "8", "9", "€"], ["ABC", "0", Core.decimalSeparator, "Done"]]
        for row in rows {
            let line = UIStackView(arrangedSubviews: row.map(key))
            (line.spacing, line.distribution) = (7, .fillEqually)
            keys.addArrangedSubview(line)
        }
        // Shorter where the display is on its side.
        Self.lay(signs, keys, in: self, height: UIScreen.main.bounds.height < 500 ? 152 : 222, width: 520)
    }

    /// The signs over the keys, in the middle and not wider than `width`.
    static func lay(_ signs: UIView, _ keys: UIView, in view: UIView, height: CGFloat, width: CGFloat) {
        for v in [signs, keys] {
            v.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(v)
        }
        let room = view.safeAreaLayoutGuide
        let high = keys.heightAnchor.constraint(equalToConstant: height), wide = keys.widthAnchor.constraint(equalTo: room.widthAnchor, constant: -14)
        (high.priority, wide.priority) = (.defaultHigh, .defaultHigh)
        NSLayoutConstraint.activate([
            signs.topAnchor.constraint(equalTo: view.topAnchor), signs.heightAnchor.constraint(equalToConstant: TableSigns.height),
            signs.leadingAnchor.constraint(equalTo: keys.leadingAnchor, constant: -1), signs.trailingAnchor.constraint(equalTo: keys.trailingAnchor, constant: 1),
            keys.topAnchor.constraint(equalTo: signs.bottomAnchor, constant: 6), keys.centerXAnchor.constraint(equalTo: room.centerXAnchor),
            keys.widthAnchor.constraint(lessThanOrEqualToConstant: width), keys.bottomAnchor.constraint(equalTo: room.bottomAnchor, constant: -7), high, wide,
        ])
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    private func key(_ k: String) -> UIView {
        let isGray = ["⌫", "ABC", "Done"].contains(k)
        let b = Self.button(k, title: k == "Done" ? loc("Done") : nil, symbol: k == "⌫" ? "delete.left" : nil,
                            label: k == "⌫" ? loc("Delete") : k == "Done" ? loc("Done") : k == "ABC" ? loc("Letters") : k, isGray: isGray)
        b.addAction(UIAction { [weak self] _ in self?.pressed(k) }, for: .touchDown)
        if k == "⌫" { b.addGestureRecognizer(UILongPressGestureRecognizer(target: self, action: #selector(cleared(_:)))) }
        return b
    }

    /// `k`: its name, and what it shows without a `title` or a `symbol`.
    static func button(_ k: String, title: String? = nil, symbol: String? = nil, label: String, isGray: Bool) -> UIButton {
        var c = UIButton.Configuration.filled()
        c.baseBackgroundColor = isGray ? gray : plain
        c.baseForegroundColor = .label
        c.background.cornerRadius = 6
        c.contentInsets = .zero
        if let symbol { c.image = UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 18)) }
        let b = UIButton(configuration: c)
        if symbol == nil { Self.title(title ?? k, of: b, size: isGray ? 16 : 23) }
        b.accessibilityLabel = label
        b.accessibilityIdentifier = "key.\(k)"
        b.accessibilityTraits = .keyboardKey
        b.layer.shadowColor = UIColor.black.cgColor
        (b.layer.shadowOpacity, b.layer.shadowRadius, b.layer.shadowOffset) = (0.3, 0, CGSize(width: 0, height: 1))
        return b
    }

    static func title(_ s: String, of b: UIButton, size: CGFloat = 23) {
        b.configuration?.attributedTitle = AttributedString(s, attributes: AttributeContainer([.font: UIFont.systemFont(ofSize: size)]))
    }

    private func pressed(_ k: String) {
        guard let tables else { return }
        UIDevice.current.playInputClick()
        switch k {
        case "⌫": tables.deleteBackward()
        case "ABC": tables.useKeypad(false)
        case "Done": tables.done()
        case "€": tables.isFresh && !tables.draft.isEmpty ? tables.toggle(.currency) : tables.insert(" €")
        case "%" where tables.isFresh && !tables.draft.isEmpty: tables.toggle(.percent)
        default: tables.insert(k)
        }
    }

    /// Held: all of it.
    @objc private func cleared(_ g: UILongPressGestureRecognizer) {
        if g.state == .began { tables?.deleteToStart() }
    }
}
