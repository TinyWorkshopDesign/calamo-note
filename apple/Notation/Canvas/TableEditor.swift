import GameController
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
    /// All of it is selected, as one thing: `cell` and `end` are its corners.
    @Published private(set) var isWhole = false
    /// Cells are to be filled by dragging the end of those selected, and which.
    @Published private(set) var isFilling = false
    private(set) var filled: TableArea?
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
    /// Numbers and formulas are more likely than letters.
    var usesKeypad = true { didSet { padView?.showsNumbers = usesKeypad } }
    /// Something to type with was asked for, and is on the screen if it can be. See `pad`.
    var showsKeys = false
    /// The system keeps its keyboard off the screen, for the one connected or for the Pencil.
    var systemHides = false
    /// With the keyboard connected now the system was seen to show its own all the same.
    var systemShows = false
    /// A keyboard is on the screen, of the system or of the app.
    @Published var areKeysUp = false
    var keysCheck: DispatchWorkItem?
    var keysPlace: DispatchWorkItem?
    /// Of the app, for both the fields.
    var padView: TablePad?
    var padColors = PadColors(AppTheme.current.palette(isDark: false)) { didSet { padView?.colors = padColors } }
    /// Where the keyboard begins, from the top of the window, once it stands still.
    @Published var keysTop: CGFloat?
    /// The keyboard of the app is on the screen: the bar stands on it.
    @Published var isJoined = false
    /// A field takes the keyboard by itself, and not for a touch in it.
    private(set) var isTaking = false
    /// The table fills the screen: what moves it is in the bar.
    @Published private(set) var hasHandleInBar = false
    private var wantsHandleInBar = false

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

    init() { watchKeys() }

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
    var address: String { isWhole ? "" : place.map { a in area.map { $0.count > 1 ? "\(a.name):\(TablePlace(row: $0.rows.upperBound, column: $0.columns.upperBound).name)" : a.name } ?? a.name } ?? "" }

    /// As it is drawn: with room to write by hand.
    func shown(_ t: TableInfo) -> TableInfo {
        guard isByHand, t.id == table?.id, let row = place.flatMap({ $0.row }) else { return resized?(t) ?? t }
        return t.with(row: row, height: max(t.rows[row].size, 52 * t.scale))
    }

    /// While a line is being dragged.
    var resized: ((TableInfo) -> TableInfo)?

    /// With keys to press: a cell can wait for them without covering the page.
    static var hasKeys: Bool {
        if isMac { return true }
        #if DEBUG
        if ProcessInfo.processInfo.arguments.contains("-noKeys") { return false }
        #endif
        return GCKeyboard.coalesced != nil
    }

    // MARK: - Choosing a cell

    /// `asks`: for something to type with on the screen, and not only for the keys there are.
    func open(_ t: TableInfo, at p: TablePlace, types: Bool = true, asks: Bool = true, byHand: Bool = false) {
        commit()
        guard let core, let now = canvas?.table(t.id), let id = now.id(TablePlace(row: min(p.row, now.rows.count - 1), column: min(p.column, now.columns.count - 1))) else { return }
        let wasOpen = isOpen
        (table, cell, end, picked, original) = (now, id, nil, nil, nil)
        leaveModes()
        homePage = canvas?.pageOf(now.id) ?? 0
        load(core)
        isByHand = byHand
        hidesError = false
        usesKeypad = !isTextual(p, in: now)
        keepKeys()
        canvas?.tableChanged(opened: !wasOpen)
        // What went wrong comes before the keyboard.
        if types, !byHand, look?.error == nil { startTyping(asks: asks) } else { stopTyping() }
    }

    private func leaveModes() {
        if isWhole { isWhole = false }
        endFilling()
    }

    /// The table as one thing: to move, to resize, to copy or to delete.
    func selectWhole() {
        guard let table, let first = table.id(TablePlace(row: 0, column: 0)), let last = table.id(TablePlace(row: table.rows.count - 1, column: table.columns.count - 1)), let core else { return }
        commit()
        endFilling()
        (cell, end, isByHand, isWhole) = (first, last, false, true)
        load(core)
        stopTyping()
        canvas?.tableChanged()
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
        leaveModes()
        end = id == cell ? nil : id
        canvas?.tableChanged()
    }

    func select(_ a: TableArea) {
        guard let table, let first = table.id(TablePlace(row: a.rows.lowerBound, column: a.columns.lowerBound)),
              let last = table.id(TablePlace(row: a.rows.upperBound, column: a.columns.upperBound)), let core else { return }
        commit()
        leaveModes()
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
        leaveModes()
        canvas?.tableClosed()
    }

    /// The notebook changed, here or on another device.
    func refresh() {
        guard let table, let core else { return }
        guard let now = canvas?.table(table.id) else { return forget() }
        let was = place ?? TablePlace(row: 0, column: 0)
        self.table = now
        homePage = canvas?.pageOf(now.id) ?? homePage
        if isWhole { (cell, end) = (now.id(TablePlace(row: 0, column: 0)), now.id(TablePlace(row: now.rows.count - 1, column: now.columns.count - 1))) }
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

    /// `edits`: in what is there, from its end; else what is typed takes its place. `asks`: for something
    /// to type with on the screen; `chosen`: from its button.
    func startTyping(edits: Bool = false, asks: Bool = true, chosen: Bool = false) {
        guard isOpen else { return }
        isByHand = false
        if isWhole { (end, isWhole) = (nil, false) }
        endFilling()
        if edits, isFresh {
            (isFresh, end) = (false, nil)
            caret = NSRange(location: (draft as NSString).length, length: 0)
            showDraft()
        }
        if asks || !Self.hasKeys { askForKeys(chosen: chosen) }
        if let field = barField ?? cellField { take(field) } else { wantsKeyboard = true }
        canvas?.tableChanged()
    }

    func take(_ field: CellField) {
        isTaking = true
        _ = field.becomeFirstResponder()
        isTaking = false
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
        placeBar()
        lookForKeys()
        canvas?.tableTypingChanged()
    }

    func ended(_ field: CellField) {
        // The other one may be taking its place.
        DispatchQueue.main.async { [weak self] in
            guard let self, isTyping, barField?.isFirstResponder != true, cellField?.isFirstResponder != true else { return }
            isTyping = false
            showsKeys = false
            keysCheck?.cancel()
            placeBar()
            if !Self.hasKeys { systemHides = false }
            canvas?.tableTypingChanged()
        }
    }

    // MARK: - Writing

    func typed(_ text: String, caret: NSRange, in field: CellField) {
        guard isOpen else { return }
        picked = nil
        // What writes by hand can put the text before it moves the cursor: this is after what was added.
        let was = isFresh ? NSRange(location: 0, length: (draft as NSString).length) : self.caret
        let added = (text as NSString).length - ((draft as NSString).length - was.length)
        let isLate = caret.length == 0 && added > 0 && caret.location <= was.location
            && (text as NSString).substring(to: was.location) == (draft as NSString).substring(to: was.location)
            && (text as NSString).substring(from: was.location + added) == (draft as NSString).substring(from: NSMaxRange(was))
        set(text, caret: isLate ? NSRange(location: was.location + added, length: 0) : caret, from: field)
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
        leaveModes()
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
    /// Known while the canvas is laid out, which can be while the bar is too.
    func setHandleInBar(_ on: Bool) {
        guard on != wantsHandleInBar else { return }
        wantsHandleInBar = on
        DispatchQueue.main.async { [weak self] in
            guard let self, hasHandleInBar != wantsHandleInBar else { return }
            hasHandleInBar = wantsHandleInBar
        }
    }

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
        // Without room for all of it what is written is still there.
        core.setLineSize(id, columns: false, cell.row, min(height, t.rows[p.row].size + max(0, core.tableRoom(id) - 0.01)), scale: t.scale)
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
        if isFilling { endFilling() } else if !revert() {
            if !isFresh, let core {
                // Back from what is in the cell to the cell.
                load(core)
            } else if isTyping, areKeysUp || !Self.hasKeys { restKeys() } else { close() }
        }
        canvas?.tableChanged()
    }

    /// The check of the bar, or Done.
    func done() {
        commit()
        if let core { load(core) }
        isByHand = false
        // With keys the cell waits for the next ones.
        if isWhole { stopTyping() } else { restKeys() }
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
        var last = TablePlace(row: now.rows.count - 1, column: now.columns.count - 1)
        switch step {
        case .up: p.row = max(0, p.row - 1)
        case .down: p.row = min(last.row, p.row + 1)
        case .left: p.column = max(0, p.column - 1)
        case .right: p.column = min(last.column, p.column + 1)
        case .enter, .back:
            if step == .enter, p.row == last.row, now.footerRows == 0, isUsed(now, columns: false, p.row) {
                // The list goes on.
                let kept = tabColumn
                insertLine(columns: false, after: true, at: p.row)
                tabColumn = kept
                last.row = (self.table?.rows.count ?? 1) - 1
            }
            p.row = min(max(0, p.row + (step == .enter ? 1 : -1)), last.row)
            if let tabColumn, let c = now.columns.firstIndex(where: { $0.id == tabColumn }) { p.column = c }
        case .tab:
            if tabColumn == nil { tabColumn = column }
            if p.column < last.column {
                p.column += 1
            } else if isUsed(now, columns: true, p.column) {
                let kept = tabColumn
                insertLine(columns: true, after: true, at: p.column)
                tabColumn = kept
                p.column = (self.table?.columns.count ?? 1) - 1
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

    /// Whether something was written in a line. The formulas a new row takes from the one above are not.
    private func isUsed(_ t: TableInfo, columns: Bool, _ i: Int) -> Bool {
        if columns { return t.cells.contains { $0.column == i && !$0.text.isEmpty } }
        return t.cells(in: i...i).contains { c in
            guard c.isFormula, i > 0, let core else { return !c.text.isEmpty }
            func relative(_ row: Int) -> String? {
                t.id(TablePlace(row: row, column: c.column)).map { core.cellInput(t.id, $0) }.map { s in
                    s.replacing(/([A-Z])([0-9]+)/) { "\($0.1)[\((Int($0.2) ?? 0) - row)]" }
                }
            }
            return relative(i) != relative(i - 1)
        }
    }

    /// How many lines at the end, before the totals, have nothing in them. One always stays.
    private func spare(_ t: TableInfo, columns: Bool) -> Int {
        let end = columns ? t.columns.count : t.rows.count - t.footerRows, least = max(1, columns ? t.headerColumns : t.headerRows)
        var n = 0
        while end - n > least, !isUsed(t, columns: columns, end - n - 1) { n += 1 }
        return n
    }

    /// To another cell, with the keyboard still there.
    private func go(to p: TablePlace, in t: TableInfo) {
        guard let id = t.id(p), let core else { return }
        (cell, end, hidesError, isByHand) = (id, nil, false, false)
        leaveModes()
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

    // MARK: Filling by dragging

    func startFilling() {
        guard isOpen, !isWhole else { return }
        commit()
        isFilling = true
        canvas?.tableChanged()
    }

    func endFilling() {
        if isFilling { isFilling = false }
        filled = nil
    }

    /// The cells selected and those up to `p`, in one direction. `ends`: they are filled.
    func fill(to p: TablePlace, ends: Bool) {
        guard let area else { return }
        let down = max(p.row - area.rows.upperBound, area.rows.lowerBound - p.row), right = max(p.column - area.columns.upperBound, area.columns.lowerBound - p.column)
        var all = area
        if max(down, right) > 0 {
            if down >= right { all.rows = min(area.rows.lowerBound, p.row)...max(area.rows.upperBound, p.row) }
            else { all.columns = min(area.columns.lowerBound, p.column)...max(area.columns.upperBound, p.column) }
        }
        if ends {
            if all != area { fill(from: area, to: all) }
            endFilling()
        } else {
            filled = all
        }
        canvas?.tableChanged()
    }

    private func fill(from area: TableArea, to all: TableArea) {
        guard let table, let core else { return }
        commit()
        let isDown = all.rows != area.rows
        let from = isDown ? area.rows : area.columns, to = isDown ? all.rows : all.columns, across = isDown ? area.columns : area.rows
        core.beginGroup()
        for i in across {
            func id(_ v: Int) -> TableCellID? { table.id(isDown ? TablePlace(row: v, column: i) : TablePlace(row: i, column: v)) }
            let sources = from.compactMap(id), series = Series(sources.map { core.cellInput(table.id, $0) })
            guard sources.count == from.count else { continue }
            var targets: [Int: [TableCellID]] = [:], numbers: [(TableCellID, String)] = []
            for v in to where !from.contains(v) {
                guard let cell = id(v) else { continue }
                let n = v - from.lowerBound
                targets[((n % sources.count) + sources.count) % sources.count, default: []].append(cell)
                if let series { numbers.append((cell, series.text(n))) }
            }
            for (n, cells) in targets { core.fillCells(table.id, from: sources[n], to: cells) }
            // What repeats gave them the look.
            if !numbers.isEmpty { core.writeCells(table.id, numbers) }
        }
        core.endGroup()
        canvas?.tableEdited()
        select(all)
    }

    /// Two or more numbers at the same distance, with the same sign after or before them.
    struct Series {
        private let first: Decimal, step: Decimal, before: String, after: String

        init?(_ texts: [String]) {
            guard texts.count > 1 else { return nil }
            func parts(_ s: String) -> (String, Decimal, String)? {
                let digits = s.drop { !$0.isNumber && $0 != "-" }.prefix { $0.isNumber || $0 == "-" || String($0) == Core.decimalSeparator }
                let before = String(s[..<digits.startIndex]), after = String(s[digits.endIndex...])
                let signs = CharacterSet(charactersIn: "€$£% \u{a0}\u{202f}")
                guard !digits.isEmpty, (before + after).unicodeScalars.allSatisfy(signs.contains),
                      digits.wholeMatch(of: /-?[0-9]+([.,][0-9]+)?/) != nil,
                      let v = Decimal(string: digits.replacingOccurrences(of: Core.decimalSeparator, with: "."), locale: Locale(identifier: "en_US_POSIX")) else { return nil }
                return (before, v, after)
            }
            let all = texts.compactMap(parts)
            guard all.count == texts.count, all.allSatisfy({ $0.0 == all[0].0 && $0.2 == all[0].2 }) else { return nil }
            step = all[1].1 - all[0].1
            for i in 1..<all.count where all[i].1 - all[i - 1].1 != step { return nil }
            (first, before, after) = (all[0].1, all[0].0, all[0].2)
        }

        func text(_ i: Int) -> String { before + "\(first + step * Decimal(i))".replacingOccurrences(of: ".", with: Core.decimalSeparator) + after }
    }

    // MARK: The clipboard

    func copyCells(cut: Bool = false) {
        guard let table, let area, let core, let canvas, isOpen else { return }
        commit()
        if isWhole { return canvas.copyTable(table.id, cut: cut) }
        let rows = area.rows.map { table.rows[$0].id }, columns = area.columns.map { table.columns[$0].id }
        guard let cells = core.copyCells(table.id, rows: rows, columns: columns) else { return }
        // A formula alone is given to other apps as it is written.
        TableClipboard.put(TableClipboard.Cells(notebook: canvas.notebookKey, table: table.id, rows: rows, columns: columns, cells: cells),
                           text: area.count == 1 && isFormula ? draft : copied, cut: cut, isSecure: canvas.isSecureSession)
        if cut { clear() }
    }

    /// Cells of this notebook with their formulas and formats, or text; false if there is nothing to paste.
    @discardableResult
    func paste(values: Bool = false) -> Bool {
        guard let table, let cell, let core, let canvas else { return false }
        commit()
        if !values, let copied = TableClipboard.cells, copied.notebook == canvas.notebookKey {
            // Undone, the cut left them where they were.
            let isCut = TableClipboard.isCut && copied.rows.allSatisfy { r in copied.columns.allSatisfy { core.cellInput(copied.table, TableCellID(row: r, column: $0)).isEmpty } }
            let isPasted = core.pasteCells(table.id, at: cell, copied.cells, isCut: isCut)
            if !isPasted, let place, place.row + copied.rows.count > table.rows.count { canvas.sayNoRoom() } else if isPasted || isCut {
                TableClipboard.wasPasted()
                let from = place
                canvas.tableEdited()
                if let from, let now = self.table {
                    select(TableArea(rows: from.row...min(from.row + copied.rows.count, now.rows.count) - 1, columns: from.column...min(from.column + copied.columns.count, now.columns.count) - 1))
                }
            }
            return true
        }
        guard let text = InkClipboard.board.string else { return false }
        if !pasteCells(text) {
            insert(text)
            commit()
        }
        return true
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
        if moreRows > 0, core.insertLines(table.id, columns: false, beside: table.rows.last?.id, after: true, count: moreRows).isEmpty {
            canvas?.sayNoRoom()
            return true
        }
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
        if !core.insertLines(table.id, columns: columns, beside: line, after: after).isEmpty { canvas?.tableEdited() } else if !columns { canvas?.sayNoRoom() }
    }

    /// After the last one that is not a total.
    func addRow() {
        guard let table, let core else { return }
        commit()
        guard let id = core.insertLines(table.id, columns: false, beside: nil, after: true).first else { return canvas?.sayNoRoom() ?? () }
        canvas?.tableEdited()
        guard let now = self.table, let row = now.rows.firstIndex(where: { $0.id == id }) else { return }
        go(to: TablePlace(row: row, column: 0), in: now)
        if Self.hasKeys { startTyping(asks: false) }
    }

    func addColumn() {
        guard let table, let core else { return }
        commit()
        guard let id = core.insertLines(table.id, columns: true, beside: nil, after: true).first else { return }
        canvas?.tableEdited()
        guard let now = self.table, let column = now.columns.firstIndex(where: { $0.id == id }) else { return }
        go(to: TablePlace(row: 0, column: column), in: now)
    }

    /// Adds lines at the end, before the totals, or takes away those with nothing in them. Without `ends` it is only shown.
    func changeLines(columns: Bool, by n: Int, ends: Bool) {
        guard let table, let core else { return }
        commit()
        let count = columns ? table.columns.count : table.rows.count
        var n = min(max(n, -spare(table, columns: columns)), (columns ? 50 : 1000) - count)
        if !columns, n > 0, let row = table.rows.last(where: { $0.role != .footer }) ?? table.rows.last {
            n = min(n, Int((core.tableRoom(table.id) + 0.01) / max(1, row.size)))
            if ends, n == 0 { canvas?.sayNoRoom() }
        }
        resized = ends || n == 0 ? nil : { $0.id == table.id ? $0.with(more: n, columns: columns) : $0 }
        guard ends, n != 0 else { return canvas?.tableChanged() ?? () }
        commit()
        if n > 0 {
            core.insertLines(table.id, columns: columns, beside: nil, after: true, count: n)
        } else {
            let lines = columns ? table.columns : table.rows, end = lines.count - (columns ? 0 : table.footerRows)
            core.removeLines(table.id, columns: columns, lines[(end + n)..<end].map(\.id))
        }
        canvas?.tableEdited()
        canvas?.tableChanged()
    }

    /// All the lines as they are shown while the table is resized, in one step to undo.
    func keepSizes() {
        guard let table, let core, let shown = resized?(table) else { return }
        resized = nil
        core.beginGroup()
        for (old, new) in zip(table.columns, shown.columns) where old.size != new.size { core.setLineSize(table.id, columns: true, old.id, new.size, scale: table.scale) }
        let rows = zip(table.rows, shown.rows).filter { $0.size != $1.size }.map { (line: $0.id, size: $1.size) }
        if !rows.isEmpty { core.setLineSizes(table.id, columns: false, rows, scale: table.scale) }
        core.endGroup()
        canvas?.tableEdited()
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
        if core.setLineSize(table.id, columns: columns, lines[i].id, columns ? size : min(size, most(row: i)), scale: table.scale) { canvas?.tableEdited() }
    }

    /// How high a row can get with nothing leaving the page.
    func most(row i: Int) -> CGFloat {
        guard let table, let core, table.rows.indices.contains(i) else { return .infinity }
        return table.rows[i].size + max(0, core.tableRoom(table.id) - 0.01)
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
final class CellField: UITextField, UITextFieldDelegate, UIGestureRecognizerDelegate, UIScribbleInteractionDelegate {
    private weak var tables: TableEditor?
    let isInBar: Bool
    /// Not while it only waits over the cell for the keyboard.
    var takesTouches = true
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
        if !isMac {
            let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
            (tap.delegate, tap.cancelsTouchesInView, tap.delaysTouchesEnded) = (self, false, false)
            addGestureRecognizer(tap)
            touches = tap
            addInteraction(scribble)
        }
        show()
    }

    // MARK: Touches in it

    private weak var touches: UITapGestureRecognizer?
    private lazy var scribble = UIScribbleInteraction(delegate: self)
    private var isPencil = false

    func scribbleInteractionWillBeginWriting(_ interaction: UIScribbleInteraction) { tables?.writesByHand() }

    override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool { g === touches || super.gestureRecognizerShouldBegin(g) }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        isPencil = touch.type == .pencil
        return true
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { g === touches }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        guard let tables, !scribble.isHandlingWriting else { return }
        if isInBar { tables.askForKeys() } else { tables.canvas?.cellTapped(at: g.location(in: tables.canvas), byHand: isPencil) }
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

    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool { takesTouches && super.point(inside: p, with: event) }

    override func becomeFirstResponder() -> Bool {
        // Before the system chooses what to show. On an iPad the cell itself can be for the Pencil.
        if let tables, !tables.isTaking, !isFirstResponder, isPhone || isInBar, !scribble.isHandlingWriting { tables.askForKeys() }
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
        if window != nil, isInBar, tables?.wantsKeyboard == true { DispatchQueue.main.async { [weak self] in if let self { tables?.take(self) } } }
    }

    // MARK: Keyboards of the app

    private lazy var signs = TableSigns(tables: tables)

    override var inputView: UIView? {
        get { tables?.pad == nil ? nil : tables?.padView }
        set {}
    }

    /// Undo, redo and paste of the system, over the keyboard: not over the one of the app.
    private lazy var assistant = (inputAssistantItem.leadingBarButtonGroups, inputAssistantItem.trailingBarButtonGroups)

    func placeAssistant() {
        let (leading, trailing) = assistant, hides = tables?.pad != nil
        inputAssistantItem.leadingBarButtonGroups = hides ? [] : leading
        inputAssistantItem.trailingBarButtonGroups = hides ? [] : trailing
    }

    override var inputAccessoryView: UIView? {
        get { isPhone && tables?.showsKeys == true && tables?.pad == nil ? signs : nil }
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
        }
    }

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
        if [#selector(copy(_:)), #selector(cut(_:)), #selector(selectAll(_:))].contains(action), tables?.isFresh == true { return true }
        if action == #selector(paste(_:)), tables?.isFresh == true { return TableClipboard.hasContent || InkClipboard.board.hasStrings }
        return super.canPerformAction(action, withSender: sender)
    }

    /// Of a cell that was only chosen, what it shows.
    override func copy(_ sender: Any?) {
        guard let tables, tables.isFresh else { return super.copy(sender) }
        tables.copyCells()
    }

    override func cut(_ sender: Any?) {
        guard let tables, tables.isFresh else { return super.cut(sender) }
        tables.copyCells(cut: true)
    }

    override func paste(_ sender: Any?) {
        if let tables, tables.isFresh, tables.paste() { return }
        super.paste(sender)
    }

    /// Of a cell that was only chosen, all the table.
    override func selectAll(_ sender: Any?) {
        guard let tables, tables.isFresh else { return super.selectAll(sender) }
        tables.selectWhole()
    }
}

/// Cells copied, for tables of the same notebook; as text for everything else.
enum TableClipboard {
    struct Cells: Codable {
        /// The one they come from, whose ids they have.
        var notebook: String
        var table: String
        var rows: [String]
        var columns: [String]
        /// See `CoreNotebook.copyCells`.
        var cells: String
    }

    static let type = "design.tinyworkshop.notation.cells"
    /// What the clipboard counted when they were cut: only the first time they are pasted they move.
    private static var cut: Int?
    private static var secureChangeCount: Int?

    static func put(_ cells: Cells, text: String, cut isCut: Bool, isSecure: Bool = false) {
        var item: [String: Any] = ["public.utf8-plain-text": text]
        if let data = try? JSONEncoder().encode(cells) { item[type] = data }
        if isSecure {
            InkClipboard.board.setItems([item], options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
            secureChangeCount = InkClipboard.board.changeCount
        } else {
            InkClipboard.board.setItems([item])
            secureChangeCount = nil
        }
        cut = isCut ? InkClipboard.board.changeCount : nil
    }

    static func clearSecure() {
        if let count = secureChangeCount, InkClipboard.board.changeCount == count {
            InkClipboard.board.items = []
        }
        secureChangeCount = nil
    }

    static var hasContent: Bool { InkClipboard.board.contains(pasteboardTypes: [type]) }
    static var cells: Cells? { InkClipboard.board.data(forPasteboardType: type).flatMap { try? JSONDecoder().decode(Cells.self, from: $0) } }
    static var isCut: Bool { cut == InkClipboard.board.changeCount }
    static func wasPasted() { cut = nil }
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
