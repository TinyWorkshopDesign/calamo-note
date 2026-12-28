import UIKit

/// The table in use: its cell being written or its cells selected, and what is typed. The canvas
/// draws it, `TableOverlay` shows it on the page and `TableBar` above the tools.
///
/// What is typed goes in the notebook when the cell is left. Until then a tap on another cell,
/// of any table, writes its name in a formula that waits for one.
@MainActor
final class TableEditor: ObservableObject {
    weak var canvas: CanvasView?

    /// As it is in the notebook.
    @Published private(set) var table: TableInfo?
    @Published private(set) var cell: TableCellID?
    /// The other corner of the cells selected.
    @Published private(set) var end: TableCellID?
    /// What is written, now, and in the notebook.
    @Published private(set) var draft = ""
    private(set) var input = ""
    /// In `draft`, in UTF-16 units.
    private(set) var caret = NSRange(location: 0, length: 0)
    @Published private(set) var look: CellLook?
    /// Nothing was typed since the cell was chosen: what is typed takes the place of what is there.
    @Published private(set) var isFresh = true
    /// The keyboard writes in it.
    @Published private(set) var isTyping = false
    /// Chosen with the Pencil: its row has room to write by hand.
    @Published private(set) var isByHand = false
    /// The card about the error of the cell was closed.
    @Published var hidesError = false
    /// Where the cell is on screen, in points of the canvas; nil if it is not in view.
    @Published var frame: CGRect?
    /// Page of the table, and the one in view: while a formula takes cells of others.
    @Published private(set) var homePage = 0
    @Published var shownPage = 0
    /// Keyboard of the iPhone for numbers and formulas, or the one of the system.
    @Published var usesKeypad = true

    /// The last reference a tap wrote: another tap takes its place.
    private var picked: NSRange?
    /// Where the first cell of an area being taken is.
    private var pickStart: (table: String, place: TablePlace)?
    /// Column where a series of Tab started: Return goes back there.
    private var tabColumn: String?
    /// `input` before it was saved without leaving the cell.
    private var original: String?

    weak var barField: CellField?
    weak var cellField: CellField?

    private var core: CoreNotebook? { canvas?.session?.core }

    var isOpen: Bool { table != nil }
    var isFormula: Bool { draft.hasPrefix("=") }
    /// What is written is not in the notebook yet.
    var isChanged: Bool { draft != input }

    var place: TablePlace? { cell.flatMap { table?.place($0) } }
    /// The cells selected.
    var area: TableArea? {
        guard let place else { return nil }
        return TableArea(place, end.flatMap { table?.place($0) } ?? place)
    }

    /// `Materials · D5`, and short.
    var address: String { place.map { a in area.map { $0.count > 1 ? "\(a.name):\(TablePlace(row: $0.rows.upperBound, column: $0.columns.upperBound).name)" : a.name } ?? a.name } ?? "" }

    /// As it is drawn: with room to write by hand.
    func shown(_ t: TableInfo) -> TableInfo {
        guard isByHand, t.id == table?.id, let row = place.flatMap({ $0.row }) else { return resized?(t) ?? t }
        return t.with(row: row, height: max(t.rows[row].size, 52 * t.scale))
    }

    /// While a line is being dragged.
    var resized: ((TableInfo) -> TableInfo)?

    // MARK: - Choosing a cell

    func open(_ t: TableInfo, at p: TablePlace, types: Bool = true, byHand: Bool = false) {
        commit()
        guard let core, let now = canvas?.table(t.id), let id = now.id(TablePlace(row: min(p.row, now.rows.count - 1), column: min(p.column, now.columns.count - 1))) else { return }
        let wasOpen = isOpen
        (table, cell, end, picked, original) = (now, id, nil, nil, nil)
        homePage = canvas?.pageOf(now.id) ?? 0
        load(core)
        isByHand = byHand
        hidesError = false
        usesKeypad = !isTextual(p, in: now)
        canvas?.tableChanged(opened: !wasOpen)
        // What went wrong comes before the keyboard.
        if types, !byHand, look?.error == nil { startTyping() } else { stopTyping() }
    }

    private func load(_ core: CoreNotebook) {
        guard let table, let cell else { return }
        input = core.cellInput(table.id, cell)
        draft = input
        isFresh = true
        picked = nil
        caret = NSRange(location: 0, length: (draft as NSString).length)
        look = core.cellLook(table.id, cell, text: draft)
        showDraft()
    }

    /// Whether letters are more likely than numbers in a cell, for the keyboard.
    private func isTextual(_ p: TablePlace, in t: TableInfo) -> Bool {
        if t.rows[p.row].role == .header { return true }
        switch look?.kind {
        case .text: return true
        case .number, .date, .formula: return false
        default: break
        }
        if let above = (0..<p.row).reversed().lazy.filter({ t.rows[$0].role != .header }).compactMap({ t.cell(TablePlace(row: $0, column: p.column)) }).first {
            return above.align == .left && !above.isFormula
        }
        return p.column == 0
    }

    /// Selects more cells, up to one.
    func extend(to p: TablePlace) {
        guard let id = table?.id(p), id != end else { return }
        commit()
        end = id == cell ? nil : id
        canvas?.tableChanged()
    }

    func select(_ a: TableArea) {
        guard let table, let first = table.id(TablePlace(row: a.rows.lowerBound, column: a.columns.lowerBound)),
              let last = table.id(TablePlace(row: a.rows.upperBound, column: a.columns.upperBound)), let core else { return }
        commit()
        (cell, end) = (first, last == first ? nil : last)
        isByHand = false
        load(core)
        canvas?.tableChanged()
    }

    func close() {
        guard isOpen else { return }
        commit()
        forget()
    }

    /// The table, or the notebook, is gone.
    private func forget() {
        stopTyping()
        (table, cell, end, look, frame, picked, pickStart, original, tabColumn) = (nil, nil, nil, nil, nil, nil, nil, nil, nil)
        (draft, input, isFresh, isByHand) = ("", "", true, false)
        canvas?.tableClosed()
    }

    /// The notebook changed, here or on another device.
    func refresh() {
        guard let table, let core else { return }
        guard let now = canvas?.table(table.id) else { return forget() }
        let was = place ?? TablePlace(row: 0, column: 0)
        self.table = now
        homePage = canvas?.pageOf(now.id) ?? homePage
        if let end, now.place(end) == nil { self.end = nil }
        if let cell, now.place(cell) != nil {
            let current = core.cellInput(now.id, cell)
            if isChanged {
                // What is being written stays, and is written over.
                input = current
                look = core.cellLook(now.id, cell, text: draft)
            } else if current != input || isFresh {
                let caret = caret
                input = current
                draft = current
                look = core.cellLook(now.id, cell, text: draft)
                self.caret = isFresh ? NSRange(location: 0, length: (draft as NSString).length) : caret
                showDraft()
            }
        } else if let id = now.id(TablePlace(row: min(was.row, now.rows.count - 1), column: min(was.column, now.columns.count - 1))) {
            cell = id
            load(core)
        } else {
            forget()
        }
    }

    // MARK: - Keyboard

    func startTyping() {
        guard isOpen else { return }
        isByHand = false
        let field = barField ?? cellField
        if let field { field.becomeFirstResponder() } else { wantsKeyboard = true }
        canvas?.tableChanged()
    }

    /// The bar is not on screen yet.
    private(set) var wantsKeyboard = false

    func stopTyping() {
        wantsKeyboard = false
        for field in [barField, cellField] where field?.isFirstResponder == true { field?.resignFirstResponder() }
    }

    func began(_ field: CellField) {
        wantsKeyboard = false
        if !isTyping { isTyping = true }
        canvas?.tableTypingChanged()
    }

    func ended(_ field: CellField) {
        // The other one may be taking its place.
        DispatchQueue.main.async { [weak self] in
            guard let self, isTyping, barField?.isFirstResponder != true, cellField?.isFirstResponder != true else { return }
            isTyping = false
            canvas?.tableTypingChanged()
        }
    }

    // MARK: - Writing

    func typed(_ text: String, caret: NSRange, in field: CellField) {
        guard isOpen else { return }
        picked = nil
        set(text, caret: caret, from: field)
    }

    /// The cursor was moved in a field.
    func moved(_ range: NSRange, in field: CellField) {
        guard isOpen, range != caret else { return }
        caret = range
        picked = nil
        if isFresh, range != NSRange(location: 0, length: (draft as NSString).length) { isFresh = false }
    }

    private func set(_ text: String, caret: NSRange, from field: CellField? = nil) {
        guard let table, let cell, let core else { return }
        (draft, self.caret, isFresh) = (text, caret, false)
        end = nil
        look = core.cellLook(table.id, cell, text: text)
        showDraft(except: field)
        canvas?.tableDraftChanged()
    }

    private func showDraft(except field: CellField? = nil) {
        for f in [barField, cellField] { f?.show(text: f !== field) }
    }

    /// At the cursor, or instead of all of it.
    func insert(_ text: String, caret within: Int? = nil) {
        guard isOpen else { return }
        let now = draft as NSString, at = isFresh ? NSRange(location: 0, length: now.length) : caret
        guard NSMaxRange(at) <= now.length else { return }
        picked = nil
        set(now.replacingCharacters(in: at, with: text), caret: NSRange(location: at.location + (within ?? (text as NSString).length), length: 0))
    }

    /// Of the keyboard of the iPhone. Signs are written as people write them.
    func insertOperator(_ sign: String) {
        // After what is there, not instead of it: an amount becomes a formula.
        if isFresh, sign != "=", !draft.isEmpty { caret = NSRange(location: (draft as NSString).length, length: 0); isFresh = false }
        insert(["×": "*", "÷": "/", "−": "-"][sign] ?? sign)
    }

    func deleteBackward() {
        if isFresh, (area?.count ?? 1) > 1 { return clear() }
        let now = draft as NSString, at = isFresh ? NSRange(location: 0, length: now.length) : caret
        guard at.length > 0 || at.location > 0 else { return }
        let r = at.length > 0 ? at : now.rangeOfComposedCharacterSequence(at: at.location - 1)
        picked = nil
        set(now.replacingCharacters(in: r, with: ""), caret: NSRange(location: r.location, length: 0))
    }

    /// A function, by its English name, with the cursor between the parentheses. In an empty cell
    /// under numbers it takes them.
    func insertFunction(_ english: String) {
        guard let f = Core.functions.first(where: { $0.english == english }), let table, let place else { return }
        let starts = isFresh || draft.isEmpty || !isFormula
        let head = (starts ? "=" : "") + f.name + "("
        if starts { isFresh = true }
        let size = (head as NSString).length
        if english == "PI" { return insert(head + ")") }
        insert(head + ")", caret: size)
        guard starts, ["SUM", "AVERAGE", "MIN", "MAX", "COUNT"].contains(english), let rows = numbers(above: place, in: table) else { return }
        pick(table, TablePlace(row: rows.lowerBound, column: place.column), TablePlace(row: rows.upperBound, column: place.column))
    }

    private func numbers(above p: TablePlace, in t: TableInfo) -> ClosedRange<Int>? {
        func isNumber(_ row: Int) -> Bool { t.rows[row].role == .body && t.cell(TablePlace(row: row, column: p.column)).map { $0.align == .right && $0.error == nil } ?? false }
        guard let last = (0..<p.row).last(where: isNumber) else { return nil }
        var first = last
        while first > 0, t.rows[first - 1].role == .body, isNumber(first - 1) || t.cell(TablePlace(row: first - 1, column: p.column)) == nil { first -= 1 }
        while !isNumber(first) { first += 1 }
        return first...last
    }

    // MARK: - Cells in formulas

    /// The formula waits for a cell where the cursor is.
    var canPick: Bool {
        guard isOpen, isFormula, !isFresh else { return false }
        if picked != nil { return true }
        let before = (draft as NSString).substring(to: min(caret.location, (draft as NSString).length)).last { !$0.isWhitespace }
        return before.map { "=(+-*/^<>&:".contains($0) || String($0) == Core.argumentSeparator } ?? false
    }

    /// Writes the name of a cell, or of an area by two corners, instead of the last one taken.
    func pick(_ t: TableInfo, _ a: TablePlace, _ b: TablePlace) {
        guard let table, let from = t.id(a), let to = t.id(b), let name = core?.cellReference(from: table.id, to: t.id, from, to) else { return }
        let at = picked ?? caret, now = draft as NSString
        guard NSMaxRange(at) <= now.length else { return }
        let r = NSRange(location: at.location, length: (name as NSString).length)
        set(now.replacingCharacters(in: at, with: name), caret: NSRange(location: NSMaxRange(r), length: 0))
        picked = r
    }

    /// The cell with the last picked one, for the bar.
    var isAway: Bool { isOpen && isFormula && !isFresh && shownPage != homePage }

    func goHome() {
        guard let table, let cell else { return }
        canvas?.revealCell(table.id, cell)
    }

    // MARK: - Done

    /// Puts what was typed in the notebook.
    func commit() {
        guard let table, let cell, let core, isChanged else { return }
        var text = draft
        if isFormula { text += String(repeating: ")", count: Self.openParentheses(text)) }
        core.beginGroup()
        core.writeCells(table.id, [(cell, text)])
        grow(cell, in: table.id, core)
        core.endGroup()
        input = core.cellInput(table.id, cell)
        draft = input
        isFresh = true
        picked = nil
        original = nil
        caret = NSRange(location: 0, length: (draft as NSString).length)
        canvas?.tableEdited()
    }

    /// The app may not come back: keeps what is typed, which can still be cancelled.
    func save() {
        guard let table, let cell, let core, isChanged else { return }
        let before = original ?? input
        if core.writeCells(table.id, [(cell, draft)]) {
            let (text, range) = (draft, caret)
            input = core.cellInput(table.id, cell)
            canvas?.tableEdited()
            (draft, caret, isFresh, original) = (text, range, false, before)
        }
    }

    private static func openParentheses(_ s: String) -> Int {
        var open = 0, quoted = false
        for c in s {
            if c == "\"" { quoted.toggle() } else if !quoted, c == "(" { open += 1 } else if !quoted, c == ")" { open -= 1 }
        }
        return quoted ? 0 : max(0, open)
    }

    /// Text on more lines makes its row higher, once.
    private func grow(_ cell: TableCellID, in id: String, _ core: CoreNotebook) {
        guard let t = core.info.pages.lazy.flatMap(\.tables).first(where: { $0.id == id }), let p = t.place(cell), let shown = t.cell(p),
              let height = TableDrawing.neededHeight(shown, of: t) else { return }
        core.setLineSize(id, columns: false, cell.row, height, scale: t.scale)
    }

    /// Takes back what was typed; false if there was nothing.
    @discardableResult
    func revert() -> Bool {
        guard let table, let cell, let core, isChanged || original != nil else { return false }
        if let original {
            core.writeCells(table.id, [(cell, original)])
            self.original = nil
            canvas?.tableEdited()
        }
        load(core)
        canvas?.tableDraftChanged()
        return true
    }

    /// Escape, or the cross of the bar.
    func cancel() {
        if !revert() { if isTyping, !isMac { stopTyping() } else { close() } }
        canvas?.tableChanged()
    }

    /// The check of the bar, or Done.
    func done() {
        commit()
        isByHand = false
        stopTyping()
        canvas?.tableChanged()
        if isAwayFromHome { goHome() }
    }

    private var isAwayFromHome: Bool { isOpen && shownPage != homePage }

    // MARK: - Moving with the keys

    enum Step { case up, down, left, right, enter, back, tab, backTab }

    func step(_ step: Step, extends: Bool = false) {
        guard let table, let from = extends ? end.flatMap({ table.place($0) }) ?? place : place else { return }
        let column = cell?.column
        commit()
        guard let now = self.table else { return }
        var p = from
        let last = TablePlace(row: now.rows.count - 1, column: now.columns.count - 1)
        switch step {
        case .up: p.row = max(0, p.row - 1)
        case .down: p.row = min(last.row, p.row + 1)
        case .left: p.column = max(0, p.column - 1)
        case .right: p.column = min(last.column, p.column + 1)
        case .enter, .back:
            p.row = min(max(0, p.row + (step == .enter ? 1 : -1)), last.row)
            if let tabColumn, let c = now.columns.firstIndex(where: { $0.id == tabColumn }) { p.column = c }
        case .tab:
            if tabColumn == nil { tabColumn = column }
            if p.column < last.column {
                p.column += 1
            } else if p.row == now.rows.count - now.footerRows - 1, now.rows[p.row].role == .body, !now.cells(in: p.row...p.row).isEmpty {
                // The list goes on.
                let kept = tabColumn
                insertLine(columns: false, after: true, at: p.row)
                (p, tabColumn) = (TablePlace(row: p.row + 1, column: 0), kept)
            } else if p.row < last.row {
                p = TablePlace(row: p.row + 1, column: 0)
            }
        case .backTab:
            if p.column > 0 { p.column -= 1 } else if p.row > 0 { p = TablePlace(row: p.row - 1, column: last.column) }
        }
        if extends { return extend(to: p) }
        let kept = [.tab, .backTab].contains(step) ? tabColumn : nil
        guard let table = self.table else { return }
        go(to: p, in: table)
        tabColumn = kept
    }

    /// To another cell, with the keyboard still there.
    private func go(to p: TablePlace, in t: TableInfo) {
        guard let id = t.id(p), let core else { return }
        (cell, end, hidesError, isByHand) = (id, nil, false, false)
        load(core)
        canvas?.tableChanged()
        canvas?.revealCell(t.id, id, moves: false)
    }

    // MARK: - Cells

    private var cells: [TableCellID] {
        guard let table, let area else { return [] }
        return area.rows.flatMap { r in area.columns.compactMap { table.id(TablePlace(row: r, column: $0)) } }
    }

    /// Empties the cells selected.
    func clear() {
        guard let table, let core else { return }
        if core.writeCells(table.id, cells.map { ($0, "") }) { canvas?.tableEdited() }
    }

    /// The first cell of the selection in the others: formulas move along.
    func fill() {
        guard let table, let area, let core, let first = table.id(TablePlace(row: area.rows.lowerBound, column: area.columns.lowerBound)) else { return }
        commit()
        core.beginGroup()
        // Down from each cell of the first row; to the right if there is only one row.
        if area.rows.count > 1 {
            for c in area.columns {
                guard let from = table.id(TablePlace(row: area.rows.lowerBound, column: c)) else { continue }
                core.fillCells(table.id, from: from, to: area.rows.dropFirst().compactMap { table.id(TablePlace(row: $0, column: c)) })
            }
        } else {
            core.fillCells(table.id, from: first, to: area.columns.dropFirst().compactMap { table.id(TablePlace(row: area.rows.lowerBound, column: $0)) })
        }
        core.endGroup()
        canvas?.tableEdited()
    }

    /// The cells selected as other apps take them: with tabs, a line for each row.
    var copied: String {
        guard let table, let area else { return "" }
        return area.rows.map { r in
            area.columns.map { table.cell(TablePlace(row: r, column: $0))?.text.replacingOccurrences(of: "\u{a0}", with: " ") ?? "" }.joined(separator: "\t")
        }.joined(separator: "\n")
    }

    /// Text with tabs or lines goes in as many cells. False if it is not.
    func pasteCells(_ text: String) -> Bool {
        let rows = text.replacingOccurrences(of: "\r\n", with: "\n").trimmingCharacters(in: .newlines).components(separatedBy: "\n").map { $0.components(separatedBy: "\t") }
        guard isFresh, let core, let table, let place, rows.count > 1 || rows[0].count > 1 else { return false }
        core.beginGroup()
        defer { core.endGroup() }
        let width = rows.map(\.count).max() ?? 1
        let moreRows = place.row + rows.count - table.rows.count, moreColumns = place.column + width - table.columns.count
        if moreRows > 0 { core.insertLines(table.id, columns: false, beside: table.rows.last?.id, after: true, count: moreRows) }
        if moreColumns > 0 { core.insertLines(table.id, columns: true, beside: table.columns.last?.id, after: true, count: moreColumns) }
        guard let now = core.info.pages.lazy.flatMap(\.tables).first(where: { $0.id == table.id }) else { return true }
        var cells: [(TableCellID, String)] = []
        for (r, row) in rows.enumerated() {
            for (c, text) in row.enumerated() { if let id = now.id(TablePlace(row: place.row + r, column: place.column + c)) { cells.append((id, text)) } }
        }
        core.writeCells(table.id, cells)
        canvas?.tableEdited()
        return true
    }

    // MARK: - Formats

    /// Of the cell in use.
    var style: CellStyle { look?.style ?? CellStyle() }

    func format(_ change: (inout CellStyle) -> Void) {
        guard let table, let area, let core else { return }
        commit()
        core.beginGroup()
        var byStyle: [CellStyle: [TableCellID]] = [:]
        for id in cells {
            guard var s = core.cellLook(table.id, id, text: core.cellInput(table.id, id))?.style else { continue }
            change(&s)
            byStyle[s, default: []].append(id)
        }
        for (s, ids) in byStyle { core.setCellStyle(table.id, ids, s) }
        // All of a column: also the rows that will be added.
        if area.rows == 0...(table.rows.count - 1), table.rows.count > 1 {
            for c in area.columns {
                guard let id = table.id(TablePlace(row: min(table.headerRows, table.rows.count - 1), column: c)), let s = byStyle.first(where: { $0.value.contains(id) })?.key else { continue }
                core.setColumnStyle(table.id, id.column, s)
            }
        }
        core.endGroup()
        canvas?.tableEdited()
    }

    /// A format in use goes back to the usual one.
    func toggle(_ format: CellStyle.Format) {
        let isOn = style.format == format
        self.format {
            $0.format = isOn ? .auto : format
            $0.decimals = nil
        }
    }

    // MARK: - Rows and columns

    func insertLine(columns: Bool, after: Bool, at i: Int? = nil) {
        guard let table, let core else { return }
        commit()
        let lines = columns ? table.columns : table.rows
        let line = (i ?? (columns ? area?.columns : area?.rows).map { after ? $0.upperBound : $0.lowerBound }).flatMap { lines.indices.contains($0) ? lines[$0].id : nil }
        if !core.insertLines(table.id, columns: columns, beside: line, after: after).isEmpty { canvas?.tableEdited() }
    }

    /// After the last one that is not a total.
    func addRow() {
        guard let table, let core else { return }
        commit()
        guard let id = core.insertLines(table.id, columns: false, beside: nil, after: true).first else { return }
        canvas?.tableEdited()
        guard let now = self.table, let row = now.rows.firstIndex(where: { $0.id == id }) else { return }
        go(to: TablePlace(row: row, column: 0), in: now)
        startTyping()
    }

    func addColumn() {
        guard let table, let core else { return }
        commit()
        guard let id = core.insertLines(table.id, columns: true, beside: nil, after: true).first else { return }
        canvas?.tableEdited()
        guard let now = self.table, let column = now.columns.firstIndex(where: { $0.id == id }) else { return }
        go(to: TablePlace(row: 0, column: column), in: now)
    }

    func removeLines(columns: Bool) {
        guard let table, let area, let core else { return }
        revert()
        let lines = columns ? area.columns.map { table.columns[$0].id } : area.rows.map { table.rows[$0].id }
        // Without any there is no table.
        if lines.count == (columns ? table.columns.count : table.rows.count) { return canvas?.askToDeleteTables([table.id]) ?? () }
        end = nil
        if core.removeLines(table.id, columns: columns, lines) { canvas?.tableEdited() }
    }

    func moveLine(columns: Bool, from i: Int, to: Int) {
        guard let table, let core else { return }
        let lines = columns ? table.columns : table.rows
        guard lines.indices.contains(i), lines.indices.contains(to), i != to else { return }
        commit()
        if core.moveLine(table.id, columns: columns, lines[i].id, to: to) { canvas?.tableEdited() }
    }

    func setSize(columns: Bool, _ i: Int, _ size: CGFloat) {
        guard let table, let core else { return }
        let lines = columns ? table.columns : table.rows
        guard lines.indices.contains(i) else { return }
        if core.setLineSize(table.id, columns: columns, lines[i].id, size, scale: table.scale) { canvas?.tableEdited() }
    }

    /// As wide as what is written in the column, or as high as in the row.
    func fit(columns: Bool, _ i: Int) {
        guard let table else { return }
        var size: CGFloat = columns ? 40 * table.scale : TableInfo.rowHeight * table.scale
        for c in table.cells where (columns ? c.column : c.row) == i {
            if columns {
                let text = NSAttributedString(string: c.text, attributes: [.font: TableDrawing.font(table, bold: TableDrawing.isBold(table, c))])
                size = max(size, text.size().width + 2 * TableDrawing.padding(table) + 2)
            } else if let needed = TableDrawing.neededHeight(c, of: table.with(row: i, height: 1)) {
                size = max(size, needed)
            }
        }
        setSize(columns: columns, i, min(size, columns ? 400 : 600))
    }

    func toggleHeaders(columns: Bool) {
        guard let table, let core else { return }
        commit()
        let lines = columns ? table.columns : table.rows
        let headers = columns ? table.headerColumns : table.headerRows, footers = columns ? 0 : table.footerRows
        guard headers > 0 || lines.count > footers else { return }
        if core.setSections(table.id, columns: columns, headers: headers > 0 ? 0 : 1, footers: footers) { canvas?.tableEdited() }
    }

    /// The rows from the one in use to the end are totals, or no longer.
    func toggleTotals() {
        guard let table, let area, let core else { return }
        commit()
        let isTotal = table.rows[area.rows.lowerBound].role == .footer
        let footers = table.rows.count - (isTotal ? area.rows.upperBound + 1 : area.rows.lowerBound)
        guard footers < table.rows.count - table.headerRows || isTotal else { return }
        if core.setSections(table.id, columns: false, headers: table.headerRows, footers: footers) { canvas?.tableEdited() }
    }

    func rename(_ name: String) {
        guard let table, let core, name != table.name, core.renameTable(table.id, name) != nil else { return }
        canvas?.tableEdited()
    }
}

/// A field for what is in a cell, in the bar or on the page: both show the same text, with the cells
/// of a formula in their colors. With the Pencil the system writes in it by hand.
final class CellField: UITextField, UITextFieldDelegate {
    private weak var tables: TableEditor?
    let isInBar: Bool
    private var isShowing = false
    /// The system puts the cursor at the end when the keyboard comes: that is not a choice.
    private var isBeginning = false
    /// 0xRRGGBB.
    var ink: UInt32 = 0x1C1C1E { didSet { if ink != oldValue { show() } } }
    var textFont = UIFont.systemFont(ofSize: 16) { didSet { if textFont != oldValue { show() } } }

    init(_ tables: TableEditor, inBar: Bool) {
        self.tables = tables
        isInBar = inBar
        super.init(frame: .zero)
        delegate = self
        autocorrectionType = .no
        autocapitalizationType = .none
        spellCheckingType = .no
        smartQuotesType = .no
        smartDashesType = .no
        smartInsertDeleteType = .no
        inlinePredictionType = .no
        returnKeyType = .next
        accessibilityIdentifier = inBar ? "table.formula" : "table.cell"
        addTarget(self, action: #selector(changed), for: .editingChanged)
        show()
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// With what is written now. `text`: also the text, and not only its colors.
    func show(text: Bool = true) {
        guard let tables, markedTextRange == nil else { return }
        isShowing = true
        defer { isShowing = false }
        // By hand, what is written takes the place of what is there: that is only a hint.
        let isHint = !isInBar && tables.isByHand && tables.isFresh
        let shown = text ? (isHint ? "" : tables.draft) : (self.text ?? "")
        let range = text ? tables.caret : selection
        placeholder = isHint ? tables.draft : nil
        let s = NSMutableAttributedString(string: shown, attributes: [.font: textFont, .foregroundColor: UIColor(rgb: ink)])
        if shown == tables.draft {
            for (r, color) in tables.references(on: isInBar ? ink : 0x1C1C1E) where NSMaxRange(r) <= s.length {
                s.addAttributes([.foregroundColor: UIColor(rgb: color), .font: UIFont.monospacedDigitSystemFont(ofSize: textFont.pointSize, weight: .semibold)], range: r)
            }
        }
        if attributedText != s { attributedText = s }
        if isFirstResponder { select(range) }
    }

    private var selection: NSRange {
        guard let r = selectedTextRange else { return NSRange(location: 0, length: 0) }
        return NSRange(location: offset(from: beginningOfDocument, to: r.start), length: offset(from: r.start, to: r.end))
    }

    private func select(_ r: NSRange) {
        guard selection != r, let from = position(from: beginningOfDocument, offset: r.location), let to = position(from: from, offset: r.length) else { return }
        selectedTextRange = textRange(from: from, to: to)
    }

    @objc private func changed() {
        guard !isShowing, markedTextRange == nil else { return }
        tables?.typed(text ?? "", caret: selection, in: self)
    }

    func textFieldDidChangeSelection(_ textField: UITextField) {
        guard !isShowing, !isBeginning, isFirstResponder, markedTextRange == nil, text == tables?.draft else { return }
        tables?.moved(selection, in: self)
    }

    override func becomeFirstResponder() -> Bool {
        isBeginning = true
        defer {
            DispatchQueue.main.async { [weak self] in
                self?.show()
                self?.isBeginning = false
            }
        }
        return super.becomeFirstResponder()
    }

    func textFieldDidBeginEditing(_ textField: UITextField) {
        tables?.began(self)
        show()
    }

    func textFieldDidEndEditing(_ textField: UITextField) { tables?.ended(self) }

    /// The Tab of the keyboard on the screen of an iPad is a character, not a key.
    func textField(_ textField: UITextField, shouldChangeCharactersIn range: NSRange, replacementString string: String) -> Bool {
        guard string == "\t" else { return true }
        tables?.step(.tab)
        return false
    }

    func textFieldShouldReturn(_ textField: UITextField) -> Bool {
        tables?.step(.enter)
        return false
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil, isInBar, tables?.wantsKeyboard == true { DispatchQueue.main.async { [weak self] in self?.becomeFirstResponder() } }
    }

    // MARK: Keyboard of the iPhone

    private lazy var keypad = TableKeypad(tables: tables)
    private lazy var signs = TableSigns(tables: tables)

    override var inputView: UIView? {
        get { isPhone && tables?.usesKeypad == true ? keypad : nil }
        set {}
    }

    override var inputAccessoryView: UIView? {
        get { isPhone && tables?.usesKeypad == false ? signs : nil }
        set {}
    }

    // MARK: Keys

    override func deleteBackward() {
        if let tables, tables.isFresh, (tables.area?.count ?? 1) > 1 { return tables.clear() }
        super.deleteBackward()
    }

    override var keyCommands: [UIKeyCommand]? {
        guard let tables, markedTextRange == nil else { return super.keyCommands }
        var keys: [(String, UIKeyModifierFlags)] = [(UIKeyCommand.inputEscape, []), ("\t", []), ("\t", .shift), ("\r", .shift)]
        if tables.isFresh {
            for key in [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow] {
                keys.append((key, []))
                keys.append((key, .shift))
            }
        } else if !tables.isFormula {
            keys.append((UIKeyCommand.inputUpArrow, []))
            keys.append((UIKeyCommand.inputDownArrow, []))
        }
        return (super.keyCommands ?? []) + keys.map { key, flags in
            let command = UIKeyCommand(input: key, modifierFlags: flags, action: #selector(pressed(_:)))
            command.wantsPriorityOverSystemBehavior = true
            return command
        } + CanvasView.nudgeKeys(#selector(nudged(_:)))
    }

    @objc private func nudged(_ key: UIKeyCommand) { tables?.canvas?.nudged(key) }

    @objc private func pressed(_ key: UIKeyCommand) {
        guard let tables else { return }
        let extends = key.modifierFlags.contains(.shift)
        switch key.input {
        case UIKeyCommand.inputEscape: tables.cancel()
        case "\t": tables.step(extends ? .backTab : .tab)
        case "\r": tables.step(.back)
        case UIKeyCommand.inputLeftArrow: tables.step(.left, extends: extends)
        case UIKeyCommand.inputRightArrow: tables.step(.right, extends: extends)
        case UIKeyCommand.inputUpArrow: tables.step(.up, extends: extends)
        case UIKeyCommand.inputDownArrow: tables.step(.down, extends: extends)
        default: break
        }
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(copy(_:)) || action == #selector(cut(_:)), let tables, tables.isFresh { return !tables.copied.isEmpty }
        return super.canPerformAction(action, withSender: sender)
    }

    /// Of a cell that was only chosen, what it shows.
    override func copy(_ sender: Any?) {
        guard let tables, tables.isFresh else { return super.copy(sender) }
        // A formula alone is copied as it is written.
        UIPasteboard.general.string = (tables.area?.count ?? 1) > 1 || !tables.isFormula ? tables.copied : tables.draft
    }

    override func cut(_ sender: Any?) {
        guard let tables, tables.isFresh else { return super.cut(sender) }
        copy(sender)
        tables.clear()
    }

    override func paste(_ sender: Any?) {
        if let text = UIPasteboard.general.string, tables?.pasteCells(text) == true { return }
        super.paste(sender)
    }
}

extension TableEditor {
    /// Of the cells in a formula: on light and on dark.
    private static let light: [UInt32] = [0x1D5FD0, 0xB4460F, 0x7A35A8, 0x00675E, 0xA32B52, 0x6B5B00]
    private static let dark: [UInt32] = [0x94C5FF, 0xFFB38A, 0xD9B3FF, 0x7FD9C8, 0xFFA3BC, 0xE6D36F]

    /// Places in what is written, each with its color. `ink`: of the text around them.
    func references(on ink: UInt32) -> [(NSRange, UInt32)] { colored(on: ink).map { ($0.ref.range, $0.color) } }

    /// The same cells have the same color.
    func colored(on ink: UInt32 = 0) -> [(ref: CellLook.Reference, color: UInt32)] {
        guard isFormula, let refs = look?.refs else { return [] }
        let isDark = Palette.contrast(ink, 0xFFFFFF) < 3
        let colors = isDark ? Self.dark : Self.light
        var known: [(String, TableArea?)] = []
        return refs.map { ref in
            let i = known.firstIndex { $0.0 == ref.table && $0.1 == ref.area } ?? known.count
            if i == known.count { known.append((ref.table, ref.area)) }
            return (ref, colors[i % colors.count])
        }
    }
}
