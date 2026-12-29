#if DEBUG
import QuartzCore
import UIKit

/// Tables with invented data and the steps of a person in them, for tests (`-testTables`,
/// `-testTableSteps`): see `NotebookView`.
extension CanvasView {
    /// As typed by whoever uses this language: `1.5` and `,` between arguments become theirs.
    static func typed(_ s: String) -> String {
        guard Core.decimalSeparator == "," else { return s }
        return s.replacingOccurrences(of: ",", with: ";").replacingOccurrences(of: ".", with: ",").replacingOccurrences(of: "PI,GRECO", with: "PI.GRECO")
            .replacingOccurrences(of: "SOMMA,SE", with: "SOMMA.SE")
    }

    @discardableResult
    private func addSample(_ name: String, page: String, at p: CGPoint, widths: [CGFloat], rows: [[String]], footers: Int = 0) -> String? {
        guard let core = session?.core,
              let id = core.addTable(page: page, at: p, width: widths.reduce(0, +), rows: rows.count, columns: widths.count, name: name),
              let t = core.info.pages.lazy.flatMap(\.tables).first(where: { $0.id == id }) else { return nil }
        for (c, w) in widths.enumerated() { core.setLineSize(id, columns: true, t.columns[c].id, w, scale: 1) }
        if footers > 0 { core.setSections(id, columns: false, headers: 1, footers: footers) }
        var cells: [(TableCellID, String)] = []
        for (r, row) in rows.enumerated() {
            for (c, text) in row.enumerated() where !text.isEmpty { if let cell = t.id(TablePlace(row: r, column: c)) { cells.append((cell, Self.typed(text))) } }
        }
        core.writeCells(id, cells)
        return id
    }

    /// `all`: the three uses, on two pages. `error`: one that divides by an empty cell. `large`: 500 rows.
    func addSampleTables(_ which: String) {
        guard let session, session.info.pages.allSatisfy(\.tables.isEmpty), let first = session.info.pages.first?.id else { return }
        let core = session.core
        core.setTemplate(.dotted, page: first)
        if which == "large" {
            let rows = [["Part", "Pieces", "Price", "Total"]] + (2...499).map { ["Part \($0)", "\($0 % 17 + 1)", "\($0 % 90 + 1).25 €", "=B\($0)*C\($0)"] } + [["Total", "", "", "=SUM(D2:D499)"]]
            addSample("Large", page: first, at: CGPoint(x: 60, y: 70), widths: [160, 80, 90, 110], rows: rows, footers: 1)
        } else {
            addSample("Materiali", page: first, at: CGPoint(x: 82, y: 100), widths: [142, 74, 82, 92], rows: [
                ["Pezzo", "Quantità", "Prezzo", "Totale"], ["Profilato 20x20", "4", "7.35 €", "=B2*C2"], ["Vite M5x12", "48", "0.07 €", "=B3*C3"],
                ["Resistenza 0603", "25", "0.012 €", "=B4*C4"], ["Totale", "", "", "=SUM(D2:D4)"], ["IVA", "", "22%", "=D5*C6"], ["Totale con IVA", "", "", "=D5+D6"]], footers: 3)
            addSample("Spese", page: first, at: CGPoint(x: 82, y: 350), widths: [142, 90, 100], rows: [
                ["Voce", "Importo", "Categoria"], ["Filo PLA", "21.90 €", "Stampa 3D"], ["Punte 3 mm", "8.40 €", "Officina"], ["Saldatore", "64.50 €", "Elettronica"],
                ["Stagno", "11.20 €", "Elettronica"], ["Totale", "=SUM(B2:B5)", ""]], footers: 1)
            addSample("Per categoria", page: first, at: CGPoint(x: 82, y: 560), widths: [142, 90], rows: [
                ["Categoria", "Importo"], ["Elettronica", "=SUMIF(Spese!C2:C5,A2,Spese!B2:B5)"], ["Officina", "=SUMIF(Spese!C2:C5,A3,Spese!B2:B5)"], ["Stampa 3D", "=SUMIF(Spese!C2:C5,A4,Spese!B2:B5)"]])
            let second = core.addPage(after: first, template: .dotted) ?? first
            let isBroken = which == "error"
            addSample("Calcoli tecnici", page: second, at: CGPoint(x: 82, y: 100), widths: [142, 110], rows: isBroken
                ? [["Grandezza", "Valore"], ["Costo per pezzo", "=B4/B3"], ["Pezzi", ""], ["Costo totale", "=Materiali!D7"]]
                : [["Grandezza", "Valore"], ["Costo per pezzo", "=Materiali!D7/SUM(Materiali!B2:B4)"], ["Raggio", "2.5"], ["Area", "=PI()*B3^2"], ["Forza", "=100*SIN(30°)"]])
        }
        session.didEdit()
        documentChanged()
    }

    /// `Table!D5` in use; `=…` or anything else is typed in it.
    func openSample(_ cell: String, typing text: String?, keyboard: Bool) {
        let parts = cell.split(separator: "!"), name = parts.first.map(String.init) ?? ""
        guard parts.count == 2, let t = pages(named: name), let p = Self.place(String(parts[1])) else { return }
        openTable(t, at: p)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in
            guard let self, let tables else { return }
            if !keyboard { tables.stopTyping() }
            // As when it is tapped with the Pencil.
            if UserDefaults.standard.bool(forKey: "testByHand") { tables.open(t, at: p, byHand: true) }
            if let id = tables.cell { revealCell(t.id, id) }
            if let text { tables.insert(text) }
        }
    }

    private func pages(named name: String) -> TableInfo? { session?.info.pages.lazy.flatMap(\.tables).first { $0.name == name } }

    static func place(_ s: String) -> TablePlace? {
        let letters = s.prefix { $0.isLetter }.uppercased()
        guard let row = Int(s.dropFirst(letters.count)), row > 0, !letters.isEmpty else { return nil }
        return TablePlace(row: row - 1, column: letters.unicodeScalars.reduce(0) { $0 * 26 + Int($1.value) - 64 } - 1)
    }

    /// Does what a person would with keys and taps, for the Mac, where a test that uses the real ones
    /// would take the computer. Returns what was not as expected, and how long things took.
    func tableSteps() async -> String {
        guard let session, let tables, let page = session.info.pages.first?.id else { return "no page" }
        var out: [String] = []
        func pause(_ ms: Int = 60) async { try? await Task.sleep(for: .milliseconds(ms)) }
        /// Of a new table, that takes some time to appear.
        func keyboard() async {
            for _ in 0..<60 where ![tables.barField, tables.cellField].contains(where: { $0?.isFirstResponder == true }) { await pause(50) }
            await pause(150)
        }
        func t(_ name: String) -> TableInfo? { pages(named: name) }
        func shown(_ name: String, _ cell: String) -> String {
            guard let table = t(name), let p = Self.place(cell) else { return "?" }
            return table.cell(p)?.text.replacingOccurrences(of: "\u{a0}", with: " ").replacingOccurrences(of: "\u{202f}", with: " ") ?? ""
        }
        func check(_ what: String, _ got: String, _ wanted: String) {
            // Some put the euro before the number.
            let got = got.hasPrefix("€") ? got.dropFirst().trimmingCharacters(in: .whitespaces) + " €" : got
            if got != Self.typed(wanted) { out.append("\(what): \(got), not \(Self.typed(wanted))") }
        }
        // Of the tables and not of the app: on the Mac the test is never in front.
        func type(_ text: String) { [tables.barField, tables.cellField].compactMap { $0 }.first(where: \.isFirstResponder).map { $0.insertText(Self.typed(text)) } ?? out.append("no keyboard for \(text)") }

        // What is on the keys of the app can be read, in every theme.
        for theme in AppTheme.allCases {
            for isDark in [false, true] {
                let c = PadColors(theme.palette(isDark: isDark))
                for (ink, on) in [(c.ink, c.key), (c.ink, c.special), (c.ink, c.chip), (c.ink, c.pressed), (c.onAccent, c.accent), (c.ink, c.panel)] where Palette.contrast(ink, on) < 4.5 {
                    out.append("\(theme.rawValue): \(String(ink, radix: 16)) on \(String(on, radix: 16)) of the keys, \(Palette.contrast(ink, on))")
                }
            }
        }

        // A text that comes before the cursor moves.
        addTable(rows: 2, columns: 2)
        await keyboard()
        if let field = [tables.barField, tables.cellField].compactMap({ $0 }).first(where: \.isFirstResponder) {
            for (text, at) in [(")", 1), (")7", 2)] {
                let now = field.selectedTextRange
                field.text = text
                field.selectedTextRange = at == 1 ? field.textRange(from: field.beginningOfDocument, to: field.beginningOfDocument) : now
                field.sendActions(for: .editingChanged)
                if tables.caret != NSRange(location: at, length: 0) { out.append("the cursor is at \(tables.caret.location) after \(text)") }
            }
        } else { out.append("no field for the cursor") }
        tables.revert()
        if let id = tables.table?.id { session.core.deleteTable(id); tableEdited() }
        await pause(200)

        // Materials with taxes, typed cell by cell with Tab and Return.
        addTable(rows: 6, columns: 4)
        await keyboard()
        guard let made = tables.table else { return "no table" }
        tables.rename("Materials")
        if !tables.isTyping { out.append("the first cell does not wait for the keyboard") }
        let lines = [["Part", "Pieces", "Price", "Total"], ["Profile 20x20", "4", "7.35 €", "=B2*C2"], ["Screw M5x12", "48", "0.07 €", "=B3*C3"], ["Resistor 0603", "25", "0.012 €", "=B4*C4"]]
        for line in lines {
            for (i, text) in line.enumerated() {
                type(text)
                tables.step(i == line.count - 1 ? .enter : .tab)
                await pause(15)
            }
        }
        check("materials D2", shown("Materials", "D2"), "29.40 €")
        check("materials D4", shown("Materials", "D4"), "0.30 €")
        check("cell after Return", tables.address, "A5")
        type("Total")
        for _ in 0..<3 { tables.step(.tab) }
        // The function takes the numbers above.
        tables.insertFunction("SUM")
        check("sum", tables.draft, "=\(Core.functions.first { $0.english == "SUM" }?.name ?? "SUM")(D2:D4)")
        tables.step(.enter)
        check("materials D5", shown("Materials", "D5"), "33.06 €")
        type("Tax")
        tables.step(.tab)
        tables.step(.tab)
        type("22%")
        tables.step(.tab)
        type("=")
        // Cells taken by touching them.
        if let now = t("Materials") {
            if !tables.canPick { out.append("no cell can be taken after =") }
            tables.pick(now, TablePlace(row: 4, column: 3), TablePlace(row: 4, column: 3))
            type("*")
            tables.pick(now, TablePlace(row: 5, column: 2), TablePlace(row: 5, column: 2))
        }
        check("picked", tables.draft, "=D5*C6")
        if tables.colored().count != 2 { out.append("references without a color: \(tables.colored().count)") }
        tables.done()
        check("materials D6", shown("Materials", "D6"), "7.27 €")

        // Another page, with a formula that reads the first.
        guard let next = session.insertPage(after: page) else { return "no second page" }
        await pause(300)
        scrollToPage(next, animated: false)
        await pause(300)
        addTable(rows: 3, columns: 2)
        await keyboard()
        tables.rename("Costs")
        for text in ["What", "How much", "Per part", "="] { type(text); if text != "=" { tables.step(text == "How much" ? .enter : .tab) } }
        await pause()
        if let materials = t("Materials"), let costs = t("Costs"), tables.address == "B2" {
            scrollToPage(0, animated: false)
            await pause(200)
            if !tables.isAway { out.append("no way back from the first page") }
            tables.pick(materials, TablePlace(row: 4, column: 3), TablePlace(row: 4, column: 3))
            type("/SUM(")
            tables.pick(materials, TablePlace(row: 1, column: 1), TablePlace(row: 3, column: 1))
            tables.commit()
            check("other page", shown("Costs", "B2"), "0.43 €")
            tables.goHome()
            await pause(600)
            if tables.isAway { out.append("still on the other page") }
            // What is read is deleted, then comes back.
            if session.core.tableReaders([materials.id]) != 1 { out.append("readers: \(session.core.tableReaders([materials.id]))") }
            session.core.deleteTable(materials.id)
            tableEdited()
            check("deleted", shown("Costs", "B2"), Core.missingCell)
            if tables.look?.cause == nil, tables.look?.error != .reference { out.append("no explanation of the missing cell") }
            session.undo()
            check("back", shown("Costs", "B2"), "0.43 €")
            _ = costs
        } else { out.append("cell of the second table: \(tables.address)") }

        // The whole table moved by its handle.
        if let table = t("Materials"), let read = t("Costs") {
            tables.open(table, at: TablePlace(row: 1, column: 0))
            await pause(200)
            let from = table.origin, cell = tables.address, isTyping = tables.isTyping
            func at() -> CGPoint { t("Materials")?.origin ?? .zero }
            func near(_ a: CGPoint, _ b: CGPoint) -> Bool { hypot(a.x - b.x, a.y - b.y) < 0.05 }
            func drag(_ d: CGPoint, cancelled: Bool = false) {
                if !beginMovingTable() { out.append("the table can not be moved") }
                for i in 1...5 { moveTable(by: CGPoint(x: d.x * CGFloat(i) / 5, y: d.y * CGFloat(i) / 5)) }
                endMovingTable(cancelled: cancelled)
            }
            drag(CGPoint(x: 13, y: 21), cancelled: true)
            if !near(at(), from) { out.append("a cancelled drag moved the table") }
            drag(CGPoint(x: 13, y: 21))
            if !near(at(), CGPoint(x: from.x + 13, y: from.y + 21)) { out.append("moved to \(at()) from \(from)") }
            if tables.address != cell || tables.isTyping != isTyping { out.append("moving changed the cell in use") }
            check("read from elsewhere after moving", shown("Costs", "B2"), "0.43 €")
            session.undo()
            if !near(at(), from) { out.append("moving is not one step to undo: \(at())") }
            check("after undoing", shown("Materials", "D5"), "33.06 €")
            session.redo()
            if !near(at(), CGPoint(x: from.x + 13, y: from.y + 21)) { out.append("moving not done again") }
            // Not out of the page, on any side.
            let page = CGRect(origin: .zero, size: pageSizeOfFirst).insetBy(dx: -0.05, dy: -0.05)
            for d in [CGPoint(x: -5000, y: -5000), CGPoint(x: 5000, y: 5000)] {
                drag(d)
                if let now = t("Materials"), !page.contains(TableDrawing.outline(now).applying(now.toPage)) { out.append("out of the page: \(now.origin)") }
            }
            nudgeTable(CGPoint(x: -10, y: 0))
            // Always there to be touched, and never over the table unless this fills the screen.
            let room = CGRect(x: 0, y: 60, width: 400, height: 600)
            for r in [CGRect(x: 80, y: 200, width: 200, height: 100), CGRect(x: 5, y: 200, width: 200, height: 100), CGRect(x: 5, y: 70, width: 200, height: 100), CGRect(x: -100, y: -100, width: 300, height: 400),
                      CGRect(x: -100, y: -100, width: 900, height: 400), CGRect(x: 60, y: -900, width: 900, height: 3000)] {
                guard let c = TableHandle.place(table: r, top: r.minY + 30, below: 34, room: room) else { out.append("no handle for \(r)"); continue }
                let touch = CGRect(x: c.x - 22, y: c.y - 22, width: 44, height: 44)
                if !room.contains(touch) || touch.insetBy(dx: 1, dy: 1).intersects(r) { out.append("handle at \(c) for \(r)") }
            }
            if TableHandle.place(table: CGRect(x: -100, y: -100, width: 900, height: 3000), top: 0, below: 34, room: room) != nil { out.append("a handle over a table larger than the screen") }
            tables.open(read, at: TablePlace(row: 1, column: 1))
            await pause(300)
        }

        await wholeSteps(&out)
        roomSteps(&out)
        if let read = t("Costs") {
            tables.open(read, at: TablePlace(row: 1, column: 1))
            await pause(300)
        }

        // Undo first takes back what is typed.
        let before = shown("Costs", "B2")
        tables.insert("12")
        session.undo()
        if tables.isChanged || shown("Costs", "B2") != before { out.append("undo of what is typed") }
        // Rows, columns and formats.
        tables.toggle(.percent)
        check("percent", shown("Costs", "B2"), "42.94%")
        session.undo()
        tables.select(TableArea(rows: 0...2, columns: 1...1))
        tables.insertLine(columns: true, after: false)
        if t("Costs")?.columns.count != 3 { out.append("column not added") }
        session.undo()
        if t("Costs")?.columns.count != 2 { out.append("column not undone") }
        tables.close()
        if tables.isOpen { out.append("still open") }

        // Large ones.
        _ = made
        scrollToPage(next, animated: false)
        if let large = t("Large") ?? addLarge(on: session.info.pages[next].id) {
            func ms(_ body: () -> Void) -> Double { let s = CACurrentMediaTime(); body(); return (CACurrentMediaTime() - s) * 1000 }
            tables.open(large, at: TablePlace(row: 1, column: 1))
            await pause(300)
            let typing = ms { for i in 0..<20 { tables.insert("\(i)") } } / 20
            let edit = ms { for i in 0..<10 { tables.insert("\(i + 3)"); tables.commit() } } / 10
            out.append(String(format: "time: %d rows, %.1f ms for a key, %.1f ms to write a cell", large.rows.count, typing, edit))
            tables.close()
        }
        return out.isEmpty ? "ok" : out.joined(separator: "\n")
    }

    /// The whole table, its ends, the clipboard and what is filled by dragging.
    private func wholeSteps(_ out: inout [String]) async {
        guard let session, let tables, let second = session.info.pages.last else { return }
        let core = session.core
        // The clipboard of who uses the computer stays as it is.
        let board = InkClipboard.board
        InkClipboard.board = UIPasteboard.withUniqueName()
        defer { InkClipboard.board = board }
        func t(_ name: String) -> TableInfo? { pages(named: name) }
        func input(_ name: String, _ cell: String) -> String { Self.place(cell).flatMap { t(name)?.id($0) }.map { core.cellInput(t(name)?.id ?? "", $0) } ?? "?" }
        func text(_ name: String, _ cell: String) -> String { Self.place(cell).flatMap { t(name)?.cell($0)?.text } ?? "" }
        func check(_ what: String, _ got: String, _ wanted: String) { if got != wanted { out.append("\(what): \(got), not \(wanted)") } }
        func size(_ name: String) -> String { t(name).map { "\($0.rows.count)x\($0.columns.count)" } ?? "none" }
        func select(_ name: String, _ a: String, _ b: String) {
            guard let table = t(name), let a = Self.place(a), let b = Self.place(b) else { return }
            if tables.table?.id != table.id { tables.open(table, at: a) }
            tables.select(TableArea(a, b))
        }
        tables.close()
        guard addSample("Ends", page: second.id, at: CGPoint(x: 60, y: 420), widths: [80, 80], rows: [["1", "2"], ["4", "=A2*2"]]) != nil else { return out.append("no table for the ends") }
        session.didEdit()
        documentChanged()

        // Return in the last row and Tab in the last column go on, if there is something there.
        if let table = t("Ends") { tables.open(table, at: TablePlace(row: 1, column: 0)) }
        tables.step(.enter)
        check("Return at the end", "\(size("Ends")) \(tables.address)", "3x2 A3")
        tables.step(.enter)
        check("Return in an empty row", size("Ends"), "3x2")
        tables.step(.right)
        tables.step(.tab)
        check("Tab at the end", "\(size("Ends")) \(tables.address)", "3x3 C3")
        tables.step(.tab)
        check("Tab in an empty column", size("Ends"), "3x3")
        // Dragging the ends: only empty ones go away.
        tables.changeLines(columns: false, by: 4, ends: false)
        if let table = t("Ends") { check("rows shown", "\(tables.shown(table).rows.count) \(table.rows.count)", "7 3") }
        tables.changeLines(columns: false, by: 4, ends: true)
        check("rows added", size("Ends"), "7x3")
        tables.changeLines(columns: false, by: -20, ends: true)
        tables.changeLines(columns: true, by: -20, ends: true)
        check("empty ones taken away", size("Ends"), "2x2")
        session.undo()
        check("undone", size("Ends"), "2x3")
        session.undo()
        check("undone again", size("Ends"), "7x3")

        // As one thing.
        tables.selectWhole()
        guard let table = t("Ends") else { return }
        try? await Task.sleep(for: .milliseconds(100))
        if !tables.isWhole || tables.isTyping || tables.address != "" { out.append("the whole table is not selected") }
        resizeTable(.corner, by: CGPoint(x: 60, y: 42))
        if t("Ends")?.size != table.size { out.append("resizing is saved before its end") }
        resizeTable(.corner, by: CGPoint(x: 60, y: 42), ends: true)
        if let now = t("Ends"), abs(now.size.width - table.size.width - 60) > 0.5 || abs(now.size.height - table.size.height - 42) > 0.5 { out.append("resized to \(now.size) from \(table.size)") }
        session.undo()
        if t("Ends")?.size != table.size { out.append("resizing is not one step") }
        resizeTable(.right, by: CGPoint(x: -900, y: 0), ends: true)
        if let least = t("Ends")?.columns.map(\.size).min(), least < 11.9 { out.append("a column of \(least)") }
        session.undo()
        // In line with another one.
        if let other = t("Costs"), beginMovingTable() {
            moveTable(by: CGPoint(x: other.origin.x - table.origin.x + 2, y: 60), snaps: true)
            endMovingTable()
            if let now = t("Ends"), abs(now.origin.x - other.origin.x) > 0.05 { out.append("not in line: \(now.origin.x), \(other.origin.x)") }
            session.undo()
        }
        if !tables.isWhole { out.append("undo leaves the whole table") }

        // Filled by dragging.
        select("Ends", "A1", "A2")
        tables.fill(to: TablePlace(row: 4, column: 0), ends: true)
        check("numbers go on", ["A3", "A4", "A5"].map { input("Ends", $0) }.joined(separator: " "), "7 10 13")
        select("Ends", "B2", "B2")
        tables.fill(to: TablePlace(row: 3, column: 1), ends: true)
        check("formulas go on", "\(input("Ends", "B4")) \(text("Ends", "B4"))", "=A4*2 20")

        // Cells: copied, then cut with what reads them.
        select("Ends", "A2", "B2")
        tables.copyCells()
        check("text for others", InkClipboard.board.string ?? "", "4\t8")
        select("Ends", "A6", "A6")
        tables.paste()
        check("pasted", "\(input("Ends", "B6")) \(tables.address)", "=A6*2 A6:B6")
        select("Ends", "A1", "A1")
        tables.copyCells(cut: true)
        select("Ends", "C1", "C1")
        tables.paste()
        check("cut", "\(input("Ends", "A1"))|\(input("Ends", "C1"))", "|1")

        // The table read by another, to the second page.
        if let materials = t("Materials"), let from = pageOf(materials.id) {
            let before = text("Costs", "B2")
            tables.open(materials, at: TablePlace(row: 0, column: 0))
            tables.selectWhole()
            tables.copyCells(cut: true)
            if t("Materials") != nil || tables.isOpen { out.append("cut leaves the table") }
            check("read while it is cut", text("Costs", "B2"), Core.missingCell)
            if let json = InkClipboard.json { core.paste(json: json, page: second.id, at: CGPoint(x: 250, y: 600)); core.clearSelection(); tableEdited() }
            if pageOf(t("Materials")?.id ?? "") == from { out.append("pasted on the page it was on") }
            check("read after it is pasted", text("Costs", "B2"), before)
            session.undo()
            session.undo()
            check("back on its page", "\(pageOf(materials.id) ?? -1) \(text("Costs", "B2"))", "\(from) \(before)")
        }
        if let ends = t("Ends") { core.deleteTable(ends.id); tableEdited() }
    }

    /// Ink on a table goes with it, and those under one that gets longer go down.
    private func roomSteps(_ out: inout [String]) {
        guard let session, let tables, let n = session.insertPage(after: session.info.pages.last?.id) else { return }
        let core = session.core, page = session.info.pages[n], height = CGFloat(page.paper.height)
        let board = InkClipboard.board
        InkClipboard.board = UIPasteboard.withUniqueName()
        defer { InkClipboard.board = board }
        func draw(_ a: CGPoint, _ b: CGPoint) {
            _ = core.beginStroke(page: page.id, style: InkStyle(tool: .pen, color: 0x1C1C1EFF, width: 2))
            let samples = (0...20).map { (k: Int) -> InkSample in
                let part = CGFloat(k) / 20, x = a.x + (b.x - a.x) * part, y = a.y + (b.y - a.y) * part
                return InkSample(x: Float(x), y: Float(y), pressure: 0.5, altitude: 1.2, azimuth: 0, timestamp: Double(k) * 0.01)
            }
            core.addSamples(samples)
            _ = core.endStroke()
        }
        guard addSample("Above", page: page.id, at: CGPoint(x: 60, y: 100), widths: [80, 80], rows: [["1", "2"], ["3", "4"], ["5", "6"]]) != nil,
              addSample("Under", page: page.id, at: CGPoint(x: 80, y: 230), widths: [80, 80], rows: [["1", "2"], ["3", "4"]]) != nil else { return out.append("no tables for the room") }
        draw(CGPoint(x: 70, y: 110), CGPoint(x: 150, y: 150))
        draw(CGPoint(x: 90, y: 240), CGPoint(x: 150, y: 250))
        // Only starts on it.
        draw(CGPoint(x: 210, y: 120), CGPoint(x: 400, y: 120))
        session.didEdit()
        documentChanged()
        func t(_ name: String) -> TableInfo? { pages(named: name) }
        /// Where a table and its ink are, from where they were.
        func at(_ name: String) -> String {
            guard let table = t(name) else { return "none" }
            defer { core.clearSelection() }
            let ink = core.selectTable(table.id, itself: false, ink: true) ? core.selectionBounds : nil
            return "\(Int(table.origin.x.rounded())) \(Int(table.origin.y.rounded())), \(ink.map { "\(Int($0.midX.rounded())) \(Int($0.midY.rounded()))" } ?? "no ink")"
        }
        func check(_ what: String, _ above: String, _ under: String) {
            let got = (at("Above"), at("Under"))
            if got != (above, under) { out.append("\(what): \(got.0) | \(got.1), not \(above) | \(under)") }
        }
        guard let above = t("Above") else { return }
        tables.open(above, at: TablePlace(row: 0, column: 0))
        let start = ("60 100, 110 130", "80 230, 120 245")
        check("ink at first", start.0, start.1)
        for (cancelled, wanted) in [(true, start.0), (false, "73 121, 123 151")] {
            if !beginMovingTable() { out.append("can not be moved") }
            moveTable(by: CGPoint(x: 5, y: 5))
            moveTable(by: CGPoint(x: 13, y: 21))
            endMovingTable(cancelled: cancelled)
            check(cancelled ? "ink of a cancelled drag" : "ink moved", wanted, start.1)
        }
        session.undo()
        check("ink after undoing", start.0, start.1)
        // Not with ink out of the page either.
        nudgeTable(CGPoint(x: -5000, y: 0))
        check("ink on the page", "2 100, 52 130", start.1)
        session.undo()

        tables.changeLines(columns: false, by: 2, ends: true)
        check("rows push", start.0, "80 272, 120 287")
        session.undo()
        check("pushing undone", start.0, start.1)
        // With less than all the page there is nothing that goes out of it.
        tables.setSize(columns: false, 0, 5000)
        tables.changeLines(columns: false, by: 900, ends: true)
        if let under = t("Under"), let now = t("Above") {
            if under.origin.y + under.size.height > height + 0.05 || now.origin.y + now.size.height > under.origin.y { out.append("no room: \(now.origin.y + now.size.height), \(under.origin.y), \(height)") }
            if under.origin.y + under.size.height < height - 25 { out.append("room left: \(under.origin.y + under.size.height) of \(height)") }
        }
        let full = (at("Above"), at("Under"), t("Above")?.rows.count ?? 0)
        tables.insertLine(columns: false, after: true)
        if session.lastError == nil || (t("Above")?.rows.count ?? 0) != full.2 { out.append("nothing says that there is no room") }
        session.lastError = nil
        check("a row without room", full.0, full.1)
        session.undo()
        check("no more higher", start.0, start.1)

        // With its ink to the clipboard and back.
        copyTable(above.id, cut: true)
        check("cut", "none", start.1)
        if let json = InkClipboard.json { core.paste(json: json, page: page.id, at: CGPoint(x: 300, y: 500)); core.clearSelection(); tableEdited() }
        if at("Above").contains("no") { out.append("pasted without its ink: \(at("Above"))") }
        session.undo()
        session.undo()
        check("cut undone", start.0, start.1)
    }

    private var pageSizeOfFirst: CGSize { session?.info.pages.first.map { CGSize(width: $0.paper.width, height: $0.paper.height) } ?? .zero }

    private func addLarge(on page: String) -> TableInfo? {
        let rows = [["Part", "Pieces", "Price", "Total"]] + (2...499).map { ["Part \($0)", "\($0 % 17 + 1)", "\($0 % 90 + 1).25 €", "=B\($0)*C\($0)"] } + [["Total", "", "", "=SUM(D2:D499)"]]
        addSample("Large", page: page, at: CGPoint(x: 60, y: 300), widths: [160, 80, 90, 110], rows: rows, footers: 1)
        session?.didEdit()
        documentChanged()
        return pages(named: "Large")
    }
}
#endif
