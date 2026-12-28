import QuartzCore
import UIKit

/// Tables with invented data and the steps of a person in them, for tests (`-testTables`,
/// `-testTableSteps`): see `NotebookView`.
extension CanvasView {
    /// As typed by whoever uses this language: `1.5` and `,` between arguments become theirs.
    private static func typed(_ s: String) -> String {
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
        func t(_ name: String) -> TableInfo? { pages(named: name) }
        func shown(_ name: String, _ cell: String) -> String {
            guard let table = t(name), let p = Self.place(cell) else { return "?" }
            return table.cell(p)?.text.replacingOccurrences(of: "\u{a0}", with: " ").replacingOccurrences(of: "\u{202f}", with: " ") ?? ""
        }
        func check(_ what: String, _ got: String, _ wanted: String) { if got != Self.typed(wanted) { out.append("\(what): \(got), not \(Self.typed(wanted))") } }
        func type(_ text: String) { (UIResponder.edited as? UIKeyInput).map { $0.insertText(Self.typed(text)) } ?? out.append("no keyboard for \(text)") }

        // Materials with taxes, typed cell by cell with Tab and Return.
        addTable(rows: 6, columns: 4)
        await pause(700)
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
        await pause(500)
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

        // Undo first takes back what is typed.
        let before = shown("Costs", "B2")
        tables.insert("12")
        session.undo()
        if tables.isChanged || shown("Costs", "B2") != before { out.append("undo of what is typed") }
        // Rows, columns and formats.
        tables.toggle(.percent)
        check("percent", shown("Costs", "B2"), "43%")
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

    private func addLarge(on page: String) -> TableInfo? {
        let rows = [["Part", "Pieces", "Price", "Total"]] + (2...499).map { ["Part \($0)", "\($0 % 17 + 1)", "\($0 % 90 + 1).25 €", "=B\($0)*C\($0)"] } + [["Total", "", "", "=SUM(D2:D499)"]]
        addSample("Large", page: page, at: CGPoint(x: 60, y: 300), widths: [160, 80, 90, 110], rows: rows, footers: 1)
        session?.didEdit()
        documentChanged()
        return pages(named: "Large")
    }
}
