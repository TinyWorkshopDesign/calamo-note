import XCTest

/// Tables as a person uses them, on iPad, iPhone and iPhone Duo: scripts/test-tables.sh. Every test has a
/// library of its own, in the simulator, with invented data.
final class TablesTests: XCTestCase {
    private var app: XCUIApplication!
    private var library = ""

    override func setUp() {
        continueAfterFailure = false
        library = "ui-\(UUID().uuidString.prefix(8))"
    }

    override func tearDown() { app?.terminate() }

    private func launch(_ more: [String] = []) {
        app = XCUIApplication()
        app.launchArguments = ["-testLibrary", library, "-openFirst", "YES", "-noKeys", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
                               "-notation.dock.regular", "bottom", "-notation.dock.compact", "bottom"] + more
        app.launch()
    }

    private func thing(_ id: String) -> XCUIElement { app.descendants(matching: .any).matching(identifier: id).firstMatch }

    private func wait(_ what: String, _ seconds: TimeInterval = 10, file: StaticString = #filePath, line: UInt = #line, _ isTrue: () -> Bool) {
        let end = Date().addingTimeInterval(seconds)
        while !isTrue() {
            guard Date() < end else { picture("failed"); return XCTFail(what, file: file, line: line) }
            RunLoop.current.run(until: Date().addingTimeInterval(0.1))
        }
    }

    private func plain(_ s: String) -> String { s.replacingOccurrences(of: "\u{a0}", with: " ").replacingOccurrences(of: "\u{202f}", with: " ") }

    /// What a cell shows.
    private func expect(_ cell: String, _ text: String, file: StaticString = #filePath, line: UInt = #line) {
        let e = thing(cell)
        wait("\(cell) is not \(text)", file: file, line: line) { e.exists && plain(e.value as? String ?? "") == text }
    }

    /// Moves the page with a finger; the numbers are parts of the height.
    private func drag(from: CGFloat, to: CGFloat) {
        let w = app.windows.firstMatch
        w.coordinate(withNormalizedOffset: CGVector(dx: 0.45, dy: from)).press(forDuration: 0.05, thenDragTo: w.coordinate(withNormalizedOffset: CGVector(dx: 0.45, dy: to)))
    }

    /// Taps when it stopped moving: the bar follows the keyboard.
    private func tapStill(_ id: String, file: StaticString = #filePath, line: UInt = #line) {
        let e = thing(id)
        var last = CGRect.null
        wait("\(id) can not be touched", file: file, line: line) {
            guard e.exists, e.isHittable else { return false }
            defer { last = e.frame }
            return e.frame == last
        }
        e.tap()
    }

    private func picture(_ name: String) {
        let a = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        a.name = name
        a.lifetime = .keepAlways
        add(a)
    }

    private func button(_ name: String) -> XCUIElement { app.buttons[name].firstMatch }

    /// The table size is chosen from the plus; closed, an iPhone Duo has it in its menu.
    private func insertTable(columns: Int, rows: Int) {
        let plus = button("Insert")
        if plus.waitForExistence(timeout: 8), plus.isHittable {
            plus.tap()
        } else {
            button("More").tap()
            let insert = button("Insert")
            XCTAssert(insert.waitForExistence(timeout: 5))
            insert.tap()
            XCTAssert(button("Table…").waitForExistence(timeout: 5))
            button("Table…").tap()
        }
        XCTAssert(thing("table.insert").waitForExistence(timeout: 5), "no choice of the size")
        // The grid itself, dragged over: it stands where VoiceOver has its steppers.
        let corner = app.steppers.matching(NSPredicate(format: "label CONTAINS 'columns'")).firstMatch.coordinate(withNormalizedOffset: .zero)
        func box(_ column: Int, _ row: Int) -> XCUICoordinate { corner.withOffset(CGVector(dx: column * 30 - 17, dy: row * 26 - 15)) }
        box(1, 1).press(forDuration: 0.05, thenDragTo: box(columns, rows), withVelocity: .slow, thenHoldForDuration: 0.2)
        XCTAssert(thing("table.formula").waitForExistence(timeout: 8), "the new table does not open")
    }

    /// What waits for the keyboard.
    private var keyboard: XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "hasKeyboardFocus == true")).firstMatch }

    /// As a hardware keyboard, when a cell waits for it.
    private func type(_ text: String) {
        XCTAssert(keyboard.waitForExistence(timeout: 8), "nothing to type in")
        app.typeText(text)
    }

    /// One string for each cell, line by line; Tab goes to the next, Return to the start of the next line.
    private func write(_ lines: [[String]]) {
        for line in lines { type(line.joined(separator: "\t") + "\n") }
    }

    /// Its menu, of the item with this name.
    private func choose(_ name: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssert(button(name).waitForExistence(timeout: 5), "no \(name)", file: file, line: line)
        button(name).tap()
    }

    /// From the middle of something, by so many points.
    private func pull(_ id: String, _ x: CGFloat, _ y: CGFloat) {
        let start = thing(id).coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: x, dy: y)), withVelocity: .slow, thenHoldForDuration: 0.15)
    }

    private var isPhone: Bool { UIDevice.current.userInterfaceIdiom == .phone }

    func testMaterialsWithTaxAndReopening() {
        launch()
        insertTable(columns: 4, rows: 6)
        // One more line.
        if isPhone { drag(from: 0.3, to: 0.25) }
        tapStill("table.addRow")
        picture("one more row")
        XCTAssert(thing("Table 1.B7").waitForExistence(timeout: 3), "no new row")
        thing("Table 1.A1").doubleTap()
        write([["Part", "Pieces", "Price", "Total"], ["Profile", "4", "€7.35", "=B2*C2"], ["Screw", "48", "€0.07", "=B3*C3"], ["Resistor", "25", "€0.012", "=B4*C4"],
               ["Total", "", "", "=SUM(D2:D4)"], ["Tax", "", "22%", "=D5*C6"], ["With tax", "", "", "=D5+D6"]])
        picture("materials")
        tapStill("table.done")
        for (cell, text) in [("D2", "€29.40"), ("C4", "€0.012"), ("D4", "€0.30"), ("D5", "€33.06"), ("D6", "€7.27"), ("D7", "€40.33")] { expect("Table 1.\(cell)", text) }
        // Undone and done again.
        app.terminate()
        launch()
        expect("Table 1.D7", "€40.33")
        picture("reopened")
        // A change goes through all the formulas.
        thing("Table 1.B3").tap()
        if !thing("table.formula").waitForExistence(timeout: 2) {
            // Fingers write: it takes the tool, which a closed iPhone Duo has in its menu.
            if !button("Table").exists { button("More").tap() }
            XCTAssert(button("Table").waitForExistence(timeout: 5))
            button("Table").tap()
            XCTAssert(thing("Table 1.B3").waitForExistence(timeout: 5))
            thing("Table 1.B3").tap()
        }
        XCTAssert(thing("table.formula").waitForExistence(timeout: 5))
        thing("table.formula").tap()
        type("100\n")
        expect("Table 1.D7", "€44.77")
    }

    func testExpensesByCategory() {
        launch()
        insertTable(columns: 3, rows: 6)
        write([["Item", "Amount", "Category"], ["Filament", "€21.90", "Printing"], ["Drill bits", "€8.40", "Workshop"], ["Iron", "€64.50", "Electronics"], ["Solder", "€11.20", "Electronics"]])
        // Beside them what each category took.
        write([["Electronics", "=SUMIF(C2:C5,A6,B2:B5)", ""]])
        tapStill("table.done")
        expect("Table 1.B6", "€75.70")
    }

    func testCellTakenFromAnotherPage() {
        launch(["-testTables", "all", "-testCell", "Calcoli tecnici!B3"])
        XCTAssert(thing("table.formula").waitForExistence(timeout: 12))
        type("=")
        let there = thing("Materiali.D7")
        for _ in 0..<8 where !(there.exists && there.isHittable && there.frame.minY > 130) {
            drag(from: 0.25, to: 0.42)
        }
        XCTAssert(there.exists, "the first page does not come into view")
        there.tap()
        picture("other page")
        XCTAssert(thing("table.home").waitForExistence(timeout: 3), "no way back")
        XCTAssertEqual(thing("table.formula").value as? String, "=Materiali!D7")
        // On an iPhone moving the page puts the keyboard away; the bar brings it back.
        if !keyboard.exists { thing("table.formula").tap() }
        type("/2")
        tapStill("table.home")
        wait("still away") { !thing("table.home").exists }
        tapStill("table.done")
        expect("Calcoli tecnici.B3", "€20.17")
    }

    func testErrorIsExplained() {
        launch(["-testTables", "error", "-testCell", "Calcoli tecnici!B2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.goToCause").waitForExistence(timeout: 12))
        XCTAssert(app.staticTexts["Division by Zero"].exists)
        expect("Calcoli tecnici.B2", "Division by Zero")
        picture("error")
        thing("table.goToCause").tap()
        wait("the card stays") { !thing("table.goToCause").exists }
        thing("table.formula").tap()
        type("77\n")
        expect("Calcoli tecnici.B2", "€0.52")
    }

    func testDeletingAsksFirstAndUndoBringsBack() {
        launch(["-testTables", "all", "-testCell", "Materiali!A2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.name").waitForExistence(timeout: 12))
        thing("table.name").tap()
        XCTAssert(button("Delete Table").waitForExistence(timeout: 5))
        button("Delete Table").tap()
        XCTAssert(app.alerts.firstMatch.waitForExistence(timeout: 5), "no question")
        picture("question")
        app.alerts.buttons["Cancel"].tap()
        expect("Materiali.D7", "€40.33")
        thing("table.name").tap()
        button("Delete Table").tap()
        XCTAssert(app.alerts.firstMatch.waitForExistence(timeout: 5))
        app.alerts.buttons["Delete"].tap()
        wait("the table is still there") { !thing("Materiali.D7").exists }
        button("Undo").tap()
        expect("Materiali.D7", "€40.33")
    }

    /// The Pencil can not be tried here: a finger that writes goes through the same tools.
    func testWritingOverATable() {
        launch(["-testTables", "all", "-testTool", "pen", "-fingerDraws", "YES"])
        let cell = thing("Materiali.B3")
        XCTAssert(cell.waitForExistence(timeout: 12))
        let undo = button("Undo")
        let from = cell.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.3)), to = thing("Materiali.D5").coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.6))
        from.press(forDuration: 0.02, thenDragTo: to)
        XCTAssertFalse(thing("table.formula").exists, "writing opened the table")
        picture("ink over a table")
        XCTAssert(undo.isEnabled)
        expect("Materiali.D7", "€40.33")
    }

    func testKeypad() throws {
        try XCTSkipUnless(isPhone, "only on iPhone")
        launch(["-testTables", "all", "-testCell", "Calcoli tecnici!B3"])
        XCTAssert(thing("key.7").waitForExistence(timeout: 12), "no keypad")
        for key in ["=", "7", "×", "6"] { tapStill("key.\(key)") }
        picture("keypad")
        thing("table.done").tap()
        expect("Calcoli tecnici.B3", "42")
    }

    func testLargeTextAndVoiceOver() throws {
        launch(["-testTables", "all", "-testCell", "Materiali!D5", "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityL"])
        XCTAssert(thing("table.formula").waitForExistence(timeout: 12))
        picture("large text")
        let screen = app.windows.firstMatch.frame
        for id in ["table.formula", "table.done"] { XCTAssert(screen.contains(thing(id).frame), "\(id) is out of the screen") }
        XCTAssertGreaterThan(thing("table.formula").frame.width, 80)
        XCTAssertEqual(thing("Materiali.B2").label, "Materiali, B2")
        XCTAssert(thing("table.Spese").exists)
    }

    func testMovingByTheHandle() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        let handle = thing("table.move"), cell = thing("Materiali.D7")
        XCTAssert(handle.waitForExistence(timeout: 12), "no handle")
        wait("the cell is not there") { cell.exists }
        XCTAssertGreaterThanOrEqual(min(handle.frame.width, handle.frame.height), 44)
        XCTAssertFalse(handle.frame.insetBy(dx: 1, dy: 1).intersects(thing("Materiali.A1").frame))
        picture("handle")
        let from = cell.frame, other = thing("Spese.B2").frame
        let start = handle.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: 30, dy: 40)), withVelocity: .slow, thenHoldForDuration: 0.1)
        // Without the first points, that make it a drag, and maybe in line with the table below.
        wait("the table did not move") { abs(cell.frame.minX - from.minX - 25) < 18 && abs(cell.frame.minY - from.minY - 35) < 18 }
        picture("moved")
        // The page stayed, the same cell is in use, nothing was drawn and what is calculated is as before.
        XCTAssertEqual(thing("Spese.B2").frame.minY, other.minY, accuracy: 1)
        XCTAssertEqual(thing("table.formula").value as? String, "4")
        expect("Materiali.D7", "€40.33")
        button("Undo").tap()
        wait("undo does not bring it back") { abs(cell.frame.minX - from.minX) < 1 && abs(cell.frame.minY - from.minY) < 1 }
    }

    /// One tap chooses a cell, two write in it, another on the same one opens its menu.
    func testTapsOnCells() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        let cell = thing("Materiali.B3")
        XCTAssert(cell.waitForExistence(timeout: 12))
        cell.tap()
        wait("the cell is not chosen") { thing("table.formula").value as? String == "48" }
        XCTAssertFalse(keyboard.exists, "one tap opens the keyboard")
        sleep(1)
        cell.tap()
        picture("menu of a cell")
        choose("Copy")
        sleep(1)
        cell.doubleTap()
        // What is there stays, with the cursor at its end.
        type("0\n")
        expect("Materiali.B3", "480")
        // An iPhone Duo puts it away while the keyboard is there.
        tapStill("table.done")
        button("Undo").tap()
        expect("Materiali.B3", "48")
    }

    func testWholeTableAndItsSize() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.move").waitForExistence(timeout: 12))
        tapStill("table.move")
        XCTAssert(thing("table.whole").waitForExistence(timeout: 5), "the table is not selected")
        XCTAssert(thing("table.corner").exists)
        picture("whole table")
        let cell = thing("Materiali.A7"), from = cell.frame
        pull("table.bottom", 0, 60)
        wait("the table is as high as before") { cell.frame.height > from.height + 3 }
        picture("higher")
        button("Undo").tap()
        wait("undo does not bring its size back") { abs(cell.frame.height - from.height) < 1 }
        expect("Materiali.D7", "€40.33")
    }

    func testAddingAndTakingAwayByDragging() {
        launch(["-testTables", "all", "-testCell", "Spese!A2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.addRow").waitForExistence(timeout: 12))
        let rows = { self.app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'Spese.A'")).count }
        // The cell in use is there once nobody types in it.
        wait("no rows") { thing("Spese.A2").exists }
        let before = rows(), height = thing("Spese.A3").frame.height
        pull("table.addRow", 0, height * 3)
        wait("no rows added") { rows() > before }
        let more = rows()
        picture("rows added by dragging")
        pull("table.addRow", 0, -height * 12)
        wait("the empty rows are still there: \(more), \(rows())") { rows() == before }
    }

    /// Cut on a page and pasted on another: what reads it goes on.
    func testCutAndPasteOnAnotherPage() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.name").waitForExistence(timeout: 12))
        thing("table.name").tap()
        choose("Cut")
        wait("the table is still there") { !thing("Materiali.D7").exists }
        let reader = thing("Calcoli tecnici.A1")
        for _ in 0..<10 where !(reader.exists && reader.isHittable) { drag(from: 0.75, to: 0.4) }
        XCTAssert(reader.exists, "the second page does not come into view")
        for _ in 0..<3 { drag(from: 0.75, to: 0.55) }
        app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.6)).tap()
        choose("Paste")
        expect("Materiali.D7", "€40.33")
        picture("pasted on the second page")
        let cells = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'Calcoli tecnici.' AND value == 'Missing Cell'"))
        XCTAssertEqual(cells.count, 0, "a formula lost its cell")
    }

    func testAutofill() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        let cell = thing("Materiali.B2")
        XCTAssert(cell.waitForExistence(timeout: 12))
        cell.tap()
        choose("Autofill Cells")
        XCTAssert(thing("table.fill").waitForExistence(timeout: 5))
        picture("autofill")
        pull("table.fill", 0, cell.frame.height * 2)
        expect("Materiali.B3", "4")
        expect("Materiali.B4", "4")
        button("Undo").tap()
        expect("Materiali.B3", "48")
    }

    /// One of the names of the lines: the number of a row, or the letter over a column.
    private func grip(row: Int, of table: String) -> XCUICoordinate { grip(thing("\(table).A\(row)"), row: true) }
    private func grip(column: String, of table: String) -> XCUICoordinate { grip(thing("\(table).\(column)1"), row: false) }

    private func grip(_ cell: XCUIElement, row: Bool) -> XCUICoordinate {
        // Rows are 24 points high.
        let f = cell.frame, zoom = f.height / 24
        return app.windows.firstMatch.coordinate(withNormalizedOffset: .zero).withOffset(row ? CGVector(dx: f.minX - 11 * zoom, dy: f.midY) : CGVector(dx: f.midX, dy: f.minY - 8 * zoom))
    }

    private func drag(_ from: XCUICoordinate, by x: CGFloat, _ y: CGFloat) {
        from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: x, dy: y)), withVelocity: .slow, thenHoldForDuration: 0.2)
    }

    private func openMaterials() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO"])
        XCTAssert(thing("table.formula").waitForExistence(timeout: 12))
        wait("no cells") { thing("Materiali.D7").exists }
    }

    private var chosen: String { app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'Cell ' AND label ENDSWITH ' of Materiali'")).firstMatch.label }

    func testReorderingRowsAndColumns() {
        openMaterials()
        let height = thing("Materiali.A2").frame.height
        drag(grip(row: 2, of: "Materiali"), by: 0, height * 1.45)
        expect("Materiali.A3", "Profilato 20x20")
        expect("Materiali.A2", "Vite M5x12")
        expect("Materiali.D7", "€40.33")
        picture("row moved")
        button("Undo").tap()
        expect("Materiali.A2", "Profilato 20x20")
        let from = thing("Materiali.B1").frame, to = thing("Materiali.C1").frame
        drag(grip(column: "B", of: "Materiali"), by: to.maxX - from.midX - 6, 0)
        expect("Materiali.C1", "Quantità")
        expect("Materiali.B1", "Prezzo")
        expect("Materiali.D7", "€40.33")
        picture("column moved")
        button("Undo").tap()
        expect("Materiali.B1", "Quantità")
    }

    func testColumnBorder() {
        openMaterials()
        let cell = thing("Materiali.A1"), from = cell.frame, next = thing("Materiali.B1").frame
        drag(grip(cell, row: false).withOffset(CGVector(dx: from.width / 2, dy: 0)), by: 44, 0)
        wait("the column is as wide as before") { cell.frame.width > from.width + 20 }
        XCTAssertEqual(thing("Materiali.B1").frame.width, next.width, accuracy: 1, "the next one changed too")
        XCTAssertEqual(cell.frame.minX, from.minX, accuracy: 1)
        picture("wider column")
        button("Undo").tap()
        wait("undo does not bring its width back") { abs(cell.frame.width - from.width) < 1 }
    }

    /// The first tap on a number or a letter selects, the second opens the menu.
    func testMenusOfRowsAndColumns() {
        openMaterials()
        grip(row: 3, of: "Materiali").tap()
        wait("the row is not selected: \(chosen)") { chosen.contains("A3:D3") }
        XCTAssertFalse(button("Add Row Below").exists && button("Add Row Above").exists, "the first tap opens the menu")
        sleep(1)
        grip(row: 3, of: "Materiali").tap()
        XCTAssert(button("Add Row Above").waitForExistence(timeout: 5), "no menu of the row")
        picture("menu of a row")
        choose("Add Row Above")
        expect("Materiali.A4", "Vite M5x12")
        expect("Materiali.D8", "€40.33")
        button("Undo").tap()
        expect("Materiali.A3", "Vite M5x12")
        sleep(1)
        grip(column: "C", of: "Materiali").tap()
        wait("the column is not selected: \(chosen)") { chosen.contains("C1:C7") }
        sleep(1)
        grip(column: "C", of: "Materiali").tap()
        choose("Move Left")
        expect("Materiali.B1", "Prezzo")
        expect("Materiali.D7", "€40.33")
    }

    /// The corners of the cells selected take more of them.
    func testDraggedSelection() {
        openMaterials()
        let cell = thing("Materiali.B2"), to = thing("Materiali.C4").frame
        let corner = cell.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 1)), from = cell.frame
        drag(corner, by: to.midX - from.maxX, to.midY - from.maxY)
        wait("not selected: \(chosen)") { chosen.contains("B2:C4") }
        picture("dragged selection")
        XCTAssertFalse(button("Undo").isEnabled && thing("Materiali.B3").value as? String != "48", "dragging changed a cell")
    }

    /// How many dark points there are in the left half of a cell, where nothing is written.
    private func ink(in frame: CGRect) -> Int {
        guard let image = XCUIScreen.main.screenshot().image.cgImage else { return 0 }
        let screen = app.windows.firstMatch.frame, k = CGFloat(image.width) / screen.width
        let r = CGRect(x: frame.minX + 3, y: frame.minY + 2, width: frame.width * 0.5, height: frame.height - 4)
        guard let part = image.cropping(to: CGRect(x: r.minX * k, y: r.minY * k, width: r.width * k, height: r.height * k).integral) else { return 0 }
        let w = part.width, h = part.height
        var gray = [UInt8](repeating: 255, count: w * h)
        guard let ctx = CGContext(data: &gray, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0) else { return 0 }
        ctx.draw(part, in: CGRect(x: 0, y: 0, width: w, height: h))
        return gray.count { $0 < 90 }
    }

    /// Where it is exactly is checked by the steps in the app.
    func testInkGoesWithTheTable() {
        launch(["-testTables", "all", "-testTool", "pen", "-fingerDraws", "YES"])
        let cell = thing("Materiali.D7")
        XCTAssert(cell.waitForExistence(timeout: 12))
        thing("Materiali.A2").coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.3)).press(forDuration: 0.02, thenDragTo: thing("Materiali.C5").coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.6)))
        if !button("Table").exists { button("More").tap() }
        XCTAssert(button("Table").waitForExistence(timeout: 5))
        button("Table").tap()
        sleep(1)
        thing("Materiali.A6").tap()
        XCTAssert(thing("table.move").waitForExistence(timeout: 5), "no handle")
        sleep(1)
        picture("ink before")
        let from = cell.frame
        pull("table.move", 30, 40)
        wait("the table did not move") { abs(cell.frame.minX - from.minX - 25) < 18 && abs(cell.frame.minY - from.minY - 35) < 18 }
        picture("ink moved")
        // This one is now just over the other: what adds a row leaves the name of that alone.
        let add = thing("table.addRow").frame, under = thing("Spese.A1").frame, scale = under.height / 24
        XCTAssertFalse(CGRect(x: add.midX - 6, y: add.midY - 6, width: 18, height: 10).intersects(CGRect(x: under.minX, y: under.minY - 18 * scale, width: 34 * scale, height: 18 * scale)), "the plus is over a name")
        XCTAssertGreaterThan(ink(in: thing("Materiali.B3").frame), 30, "the ink is not on it")
        tapStill("table.done")
        button("Undo").tap()
        wait("undo does not bring it back") { abs(cell.frame.minX - from.minX) < 1 && abs(cell.frame.minY - from.minY) < 1 }
        picture("ink undone")
    }

    /// Selected with the arrow, by its handle and by itself.
    func testInkGoesWithASelectedTable() {
        launch(["-testTables", "all", "-testTool", "pen", "-fingerDraws", "YES"])
        let cell = thing("Materiali.D7")
        XCTAssert(cell.waitForExistence(timeout: 12))
        thing("Materiali.A2").coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.3)).press(forDuration: 0.02, thenDragTo: thing("Materiali.C5").coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.6)))
        if !button("Table").exists { button("More").tap() }
        XCTAssert(button("Table").waitForExistence(timeout: 5))
        button("Table").tap()
        sleep(1)
        thing("Materiali.A6").tap()
        XCTAssert(thing("table.name").waitForExistence(timeout: 5))
        sleep(1)
        thing("table.name").tap()
        choose("Move or Resize")
        XCTAssert(thing("table.move").waitForExistence(timeout: 5), "no handle")
        sleep(1)
        let from = cell.frame
        pull("table.move", 30, 40)
        wait("the handle does not move it") { cell.frame.minY - from.minY > 15 }
        picture("selected and moved by the handle")
        XCTAssertGreaterThan(ink(in: thing("Materiali.B3").frame), 30, "the ink is not on it")
        XCTAssert(thing("table.move").exists, "the table is no longer the only thing selected")
        let then = cell.frame
        pull("Materiali.B4", 20, 30)
        wait("dragging does not move it") { cell.frame.minY - then.minY > 10 }
        XCTAssert(thing("table.move").waitForExistence(timeout: 3), "the table is no longer the only thing selected")
        picture("selected and dragged")
        XCTAssertGreaterThan(ink(in: thing("Materiali.B3").frame), 30, "the ink is not on it")
        button("Undo").tap()
        wait("not one step") { abs(cell.frame.minY - then.minY) < 1 }
        picture("selected and undone")
    }

    func testTablesUnderMakeRoom() {
        openMaterials()
        let under = thing("Spese.A1")
        wait("no table under it") { under.exists }
        let from = under.frame, height = thing("Materiali.A3").frame.height
        picture("before the rows")
        pull("table.addRow", 0, height * 5)
        wait("the table under it did not go down") { under.frame.minY > from.minY + height }
        XCTAssertEqual(under.frame.minX, from.minX, accuracy: 1)
        picture("after the rows")
        // An iPhone Duo puts it away while a table is in use.
        if !button("Undo").isHittable { tapStill("table.done") }
        button("Undo").tap()
        wait("undo does not bring both back") { abs(under.frame.minY - from.minY) < 1 }
        expect("Materiali.D7", "€40.33")
    }

    /// Nothing is free beside the table: the handle is in the bar, and not over a cell.
    func testHandleInTheBar() {
        launch(["-testTables", "large", "-testCell", "Large!B40", "-testKeyboard", "NO", "-testZoom", "3"])
        let handle = thing("table.move"), cell = thing("Large.B40")
        XCTAssert(handle.waitForExistence(timeout: 12), "no handle")
        wait("no cell") { cell.exists }
        wait("it is not in the bar: \(handle.frame), \(thing("table.done").frame)") { handle.isHittable && abs(handle.frame.midY - thing("table.done").frame.midY) < 8 }
        picture("handle in the bar")
        let from = cell.frame
        pull("table.move", 40, 0)
        wait("the table did not move") { abs(cell.frame.minX - from.minX) > 15 }
    }

    // MARK: Keys on the screen

    /// Touches of the Pencil, and a keyboard connected: see Tests/PencilInput/Stand.m. `known`: the app is told of it.
    private func launchKeys(connected: Bool = false, known: Bool = true, pencil: Bool = false, kept: Bool = false, language: String = "en", region: String = "en_US",
                            theme: String = "light", dock: String = "top", cell: String = "Materiali!B2", typing: String? = nil) throws {
        app?.terminate()
        let library = try XCTUnwrap(ProcessInfo.processInfo.environment["STAND_LIBRARY"], "scripts/test-tables.sh builds it")
        try "finger".write(toFile: touch, atomically: true, encoding: .utf8)
        app = XCUIApplication()
        app.launchEnvironment = ["DYLD_INSERT_LIBRARIES": library, "STAND": "none", "STAND_TOUCH": touch]
        if connected { app.launchEnvironment["STAND_KEYS"] = "1" }
        app.launchArguments = ["-testLibrary", self.library, "-openFirst", "YES", "-AppleLanguages", "(\(language))", "-AppleLocale", region, "-notation.dock.regular", dock, "-notation.dock.compact", "bottom",
                               "-notation.theme", theme, "-testTables", "all", "-testCell", cell]
        app.launchArguments += typing.map { ["-testDraft", $0] } ?? ["-testKeyboard", "NO"]
        if !connected || !known { app.launchArguments.append("-noKeys") }
        // What was closed before, by another test.
        if !kept { app.launchArguments += ["-notation.table.keysClosed", "NO"] }
        app.launch()
        XCTAssert(thing("table.formula").waitForExistence(timeout: 12))
        XCTAssert(thing("table.bar").waitForExistence(timeout: 5))
        sleep(1)
        try readPlaces()
        if pencil { try usePencil() }
    }

    /// Where the cells of the table are, read once: while one is written it is only a field.
    private var places: [String: CGRect] = [:]

    private func cell(_ name: String) -> XCUICoordinate {
        let r = places[name] ?? .zero
        XCTAssertGreaterThan(r.width, 0, "\(name) is not in view")
        return app.windows.firstMatch.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: r.midX, dy: r.midY))
    }

    private func readPlaces() throws {
        func read(_ e: XCUIElementSnapshot) {
            if e.identifier.hasPrefix("Materiali.") { places[String(e.identifier.dropFirst(10))] = e.frame }
            e.children.forEach(read)
        }
        try read(app.snapshot())
    }

    private var touch: String { NSTemporaryDirectory() + "touch-\(library)" }
    private func usePencil() throws { try "pencil".write(toFile: touch, atomically: true, encoding: .utf8) }
    private func useFinger() throws { try "finger".write(toFile: touch, atomically: true, encoding: .utf8) }

    /// The keyboards on the screen, all read at once: while one comes the other goes. What a person sees, not what has the focus.
    private var shown: (pad: Set<String>, system: Bool) {
        guard let all = try? app.snapshot() else { return ([], false) }
        var pad: Set<String> = [], system = false
        func read(_ e: XCUIElementSnapshot) {
            let seen = e.frame.intersection(all.frame).height
            if ["key.7", "key.q"].contains(e.identifier), seen > 20 { pad.insert(e.identifier) }
            if e.elementType == .keyboard, seen > 120 { system = true }
            e.children.forEach(read)
        }
        read(all)
        return (pad, system)
    }
    /// Of the app: numbers or letters.
    private var hasPad: Bool { !shown.pad.isEmpty }
    private var hasKeys: Bool { let now = shown; return now.system || !now.pad.isEmpty }

    private func keys(_ what: String, _ are: Bool = true, file: StaticString = #filePath, line: UInt = #line) {
        if are { wait("\(what): nothing to type with", 5, file: file, line: line) { hasKeys } } else {
            sleep(1)
            if hasKeys { picture("failed") }
            XCTAssertFalse(hasKeys, "\(what): keys on the screen", file: file, line: line)
        }
        picture(what)
    }

    func testKeysWithAKeyboardConnected() throws {
        for known in [true, false] {
            try launchKeys(connected: true, known: known)
            cell("B3").tap()
            keys("one tap, known \(known)", false)
            cell("B3").doubleTap()
            keys("two taps, known \(known)")
            XCTAssert(hasPad)
            tapStill("table.done")
            keys("done, known \(known)", false)
            thing("table.formula").tap()
            keys("the bar, known \(known)")
        }
    }

    func testWritingWithTheKeysOfTheApp() throws {
        try launchKeys(connected: true)
        cell("B3").doubleTap()
        keys("numbers")
        tapStill("key.⌫"); tapStill("key.⌫"); tapStill("key.5")
        // One tap goes to another cell, and the keys stay.
        cell("C3").tap()
        expect("Materiali.B3", "5")
        for key in ["=", "7", "×", "6"] { tapStill("key.\(key)") }
        if isPhone { tapStill("key.ABC") }
        wait("no letters", 5) { shown.pad.contains("key.q") }
        picture("letters")
        tapStill("key.⌫")
        tapStill("key.8")
        tapStill("table.done")
        // The cell itself waits for the keys connected.
        expect("Materiali.D3", "€280.00")
        cell("A3").doubleTap()
        wait("no letters for a text", 5) { shown.pad.contains("key.q") }
        let was = plain(thing("table.formula").value as? String ?? "")
        for key in ["space", "⇧", "m", "a", "-", "x"] { tapStill("key.\(key)") }
        tapStill("table.done")
        cell("B4").tap()
        expect("Materiali.A3", was + " Ma-x")
    }

    private var formula: String { plain(thing("table.formula").value as? String ?? "") }
    private func press(_ keys: String...) { for k in keys { tapStill("key.\(k)") } }
    private func written(_ text: String, file: StaticString = #filePath, line: UInt = #line) {
        wait("\(formula) is written, not \(text)", 4, file: file, line: line) { formula == text }
    }

    /// The bar, the keys and the cell stand where they have to, turned both ways and in more than one theme.
    func testPadAndItsBar() throws {
        defer { XCUIDevice.shared.orientation = .portrait }
        for (i, theme) in ["gruvbox", "light", "leonardo"].enumerated() {
            for turned in isPhone ? [false] : [true, false] {
                XCUIDevice.shared.orientation = turned ? .landscapeLeft : .portrait
                try launchKeys(connected: true, language: "it", region: "it_IT", theme: theme, dock: ["top", "bottom", "left"][i], cell: "Materiali!D3", typing: "=B3-C3")
                let what = "look \(theme) \(turned ? "landscape" : "portrait")"
                wait("no keys", 6) { hasPad }
                sleep(1)
                picture(what)
                let screen = app.windows.firstMatch.frame, bar = thing("table.bar").frame, pad = thing("table.pad").frame
                XCTAssertEqual(bar.maxY, pad.minY, accuracy: 6, "\(what): the bar is not on the keys")
                XCTAssert(bar.minX < 40 && bar.maxX > screen.width * 0.75, "\(what): \(bar)")
                XCTAssertEqual(pad.width, screen.width, accuracy: 1, what)
                XCTAssertLessThanOrEqual(thing("table.cell").frame.maxY, bar.minY + 1, "\(what): the cell is covered")
                XCTAssertEqual(thing("key.q").exists && thing("key.7").exists, !isPhone, "\(what): letters and numbers")
                let undo = app.buttons.matching(NSPredicate(format: "label IN {'Annulla', 'Undo'}")).allElementsBoundByIndex.filter { $0.frame.minY > bar.maxY }
                XCTAssert(undo.isEmpty, "\(what): the row of the system")
                for (key, label) in [("⌫", "Elimina"), ("⏎", "Invio"), ("SOMMA", "SOMMA"), ("→", "Cella a destra")] { XCTAssertEqual(thing("key.\(key)").label, label) }
                if isPhone {
                    press("ABC")
                    wait("no letters", 3) { thing("key.q").exists }
                    picture(what + " letters")
                }
                for k in ["à", "è", "ì", "ò", "ù"] { XCTAssert(thing("key.\(k)").isHittable, "no \(k)") }
                thing("table.keyboard").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
                keys(what + " closed", false)
                XCTAssertGreaterThan(abs(thing("table.bar").frame.maxY - pad.minY), 40)
                thing("table.keyboard").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
                keys(what + " again")
            }
        }
    }

    /// One at the end of the page comes over the keys.
    func testCellNearTheEndStaysInView() throws {
        try launchKeys(connected: true, cell: "Per categoria!B4", typing: "7")
        wait("no keys", 6) { hasPad }
        sleep(1)
        picture("low cell")
        let cell = thing("table.cell").frame, bar = thing("table.bar").frame
        XCTAssert(cell.height > 5 && cell.maxY <= bar.minY + 1 && cell.minY > 60, "\(cell) under \(bar)")
        // And those that come after it.
        press("⏎")
        press("8")
        sleep(1)
        XCTAssertLessThanOrEqual(thing("table.cell").frame.maxY, thing("table.bar").frame.minY + 1)
    }

    private func letters() { if isPhone, thing("key.ABC").exists { press("ABC") } }
    private func numbers() { if isPhone, thing("key.123").exists { press("123") } }

    /// The bar of a narrow window of an iPad. Only where windows are on.
    func testNarrowWindow() throws {
        try XCTSkipIf(isPhone, "only on iPad")
        try launchKeys(connected: true, cell: "Materiali!B2")
        let board = XCUIApplication(bundleIdentifier: "com.apple.springboard").windows.firstMatch
        let screen = board.frame
        let corner = board.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: screen.width - 4, dy: screen.height - 4))
        corner.press(forDuration: 0.3, thenDragTo: board.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 520, dy: screen.height - 60)), withVelocity: .slow, thenHoldForDuration: 0.3)
        sleep(2)
        picture("narrow window")
        try XCTSkipIf(app.windows.firstMatch.frame.width > screen.width * 0.8, "no windows here: \(app.windows.firstMatch.frame)")
        thing("table.formula").tap()
        keys("narrow")
        // The keys have all the display also then, with room for both.
        sleep(1)
        picture("narrow, with keys")
        XCTAssert(thing("key.q").exists && thing("key.7").exists)
        XCTAssertEqual(thing("table.pad").frame.width, screen.width, accuracy: 1)
        XCTAssertEqual(thing("table.bar").frame.maxY, thing("table.pad").frame.minY, accuracy: 6)
        XCTAssertGreaterThan(thing("table.formula").frame.width, 80)
    }

    func testKeysWriteAtTheCursor() throws {
        try launchKeys(connected: true, language: "it", region: "it_IT", cell: "Spese!C4", typing: "")
        wait("no keys", 6) { hasPad }
        numbers()
        press(")")
        written(")")
        picture("cursor after the first sign")
        press("7")
        written(")7")
        // On the simulator of the iPhone Duo keys pressed by a test come to no app: not even to those of the system.
        let screen = app.windows.firstMatch.frame.size
        try XCTSkipIf(isPhone && max(screen.width, screen.height) < 1.9 * min(screen.width, screen.height), "no arrows to press here: \(screen)")
        app.typeKey(.leftArrow, modifierFlags: [])
        app.typeKey(.leftArrow, modifierFlags: [])
        press("(", "8")
        written("(8)7")
        letters()
        press("è", "a")
        written("(8èa)7")
        // Held: the first of those under it.
        thing("key.à").press(forDuration: 0.9)
        written("(8èaá)7")
        press("⇧", "b", "c", "space", "⌫")
        written("(8èaáBc)7")
        // Instead of what is selected.
        app.typeKey(.leftArrow, modifierFlags: .shift)
        press("-", "x")
        written("(8èaáB-x)7")
        picture("cursor inside")
        // All of them, one after the other.
        app.typeKey(.rightArrow, modifierFlags: .command)
        for _ in 0..<12 { press("⌫") }
        written("")
        for k in "qwertyuiopasdfghjklzxcvbnm'.-" { thing("key.\(k)").tap() }
        written("qwertyuiopasdfghjklzxcvbnm'.-")
        // Held, it goes on.
        thing("key.⌫").press(forDuration: 4)
        written("")
        numbers()
        for k in ["=", "1", "+", "2", "−", "3", "×", "4", "÷", "5", "+"] { press(k) }
        written("=1+2-3*4/5+")
        press("SOMMA", "6", ";", "7")
        written("=1+2-3*4/5+SOMMA(6;7)")
        app.typeKey(.rightArrow, modifierFlags: [])
        press("+", "0", ",", "9")
        written("=1+2-3*4/5+SOMMA(6;7)+0,9")
        picture("function")
        press("⏎")
        written("Elettronica")
    }

    /// In the bar, in parts of its field: where the cursor is, and where what is written ends. The first is in the color of the accent.
    private func cursorInBar() -> (cursor: CGFloat, end: CGFloat)? {
        let field = thing("table.formula").frame, image = XCUIScreen.main.screenshot().image
        let turned = UIGraphicsImageRenderer(size: image.size).image { _ in image.draw(at: .zero) }
        let k = turned.scale, inside = field.insetBy(dx: -4, dy: 6)
        guard let cut = turned.cgImage?.cropping(to: CGRect(x: inside.minX * k, y: inside.minY * k, width: 220 * k, height: inside.height * k)) else { return nil }
        let w = cut.width, h = cut.height
        var px = [UInt8](repeating: 0, count: w * h * 4)
        let context = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.draw(cut, in: CGRect(x: 0, y: 0, width: w, height: h))
        var cursor: CGFloat?, end: CGFloat = 0
        for x in 0..<w {
            var accent = 0, ink = 0
            for y in 0..<h {
                let i = (y * w + x) * 4, (r, g, b) = (Int(px[i]), Int(px[i + 1]), Int(px[i + 2]))
                if g - r > 60, g > b { accent += 1 } else if r + g + b < 250 { ink += 1 }
            }
            if accent > h / 2 { cursor = CGFloat(x) / k }
            if ink > 1 { end = CGFloat(x) / k }
        }
        return cursor.map { ($0, end) }
    }

    /// The field of the bar has it after two taps: the cursor is seen after what the keys wrote.
    func testCursorIsSeenAfterEachKey() throws {
        for typed in [true, false] {
            try launchKeys(connected: true, cell: "Materiali!B2")
            cell(typed ? "B5" : "B3").doubleTap()
            keys("two taps")
            numbers()
            if !typed { for _ in 0..<2 { press("⌫") } }
            for (i, k) in [")", "7", "+", "SUM", "("].enumerated() {
                press(k)
                usleep(400_000)
                var seen: (cursor: CGFloat, end: CGFloat)?
                // It blinks.
                for _ in 0..<12 where seen == nil { seen = cursorInBar(); if seen == nil { usleep(130_000) } }
                picture("cursor \(i) \(typed)")
                let now = try XCTUnwrap(seen, "no cursor after \(k)")
                // Between the parentheses of a function.
                if k != "SUM", i < 3 { XCTAssertGreaterThan(now.cursor, now.end - 1, "the cursor is before \(k)") }
            }
        }
    }

    func testReturnAndArrowsOfTheKeys() throws {
        try launchKeys(connected: true, cell: "Materiali!B2", typing: "")
        wait("no keys", 6) { hasPad }
        func isIn(_ cell: String, line: UInt = #line) { wait("not in \(cell)", 3, line: line) { app.staticTexts["Cell \(cell) of Materiali"].exists } }
        numbers()
        press("5", "⏎")
        isIn("B3")
        expect("Materiali.B2", "5")
        press("6", "→")
        isIn("C3")
        expect("Materiali.B3", "6")
        press("↑"); isIn("C2")
        press("←"); isIn("B2")
        press("↓"); isIn("B3")
        XCTAssert(hasPad)
        // Between two keys it is one of them.
        press("7", "8", "9")
        let a = thing("key.7").frame, b = thing("key.8").frame, c = thing("key.4").frame
        XCTAssertEqual(a.maxX, b.minX, accuracy: 0.6)
        XCTAssertEqual(a.maxY, c.minY, accuracy: 0.6)
        app.windows.firstMatch.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: a.maxX, dy: a.maxY)).tap()
        wait("nothing between two keys", 3) { formula.count == 4 }
        press("%", "€")
        written(formula)
    }

    func testAccentsOfOtherLanguages() throws {
        for (language, accents) in [("de", ["ä", "ö", "ü", "ß"]), ("fr", ["é", "è", "à", "ç", "ù"]), ("en", ["?", "!"])] {
            try launchKeys(connected: true, language: language, region: language == "en" ? "en_US" : "\(language)_\(language.uppercased())", typing: "")
            wait("no keys", 6) { hasPad }
            letters()
            for k in accents where !(isPhone && language == "en") { XCTAssert(thing("key.\(k)").waitForExistence(timeout: 2), "\(language): no \(k)") }
            numbers()
            press(language == "en" ? "." : ",", language == "en" ? "," : ";")
            picture("keys \(language)")
        }
    }

    func testKeyboardButton() throws {
        try launchKeys(connected: true, kept: true)
        // As it was left by an earlier test: open.
        if !hasKeys { tapStill("table.keyboard") }
        keys("open")
        tapStill("table.keyboard")
        keys("closed", false)
        // The keys connected go on writing.
        app.typeText("12")
        XCTAssertEqual(thing("table.formula").value as? String, "12")
        cell("B3").doubleTap()
        keys("closed: two taps", false)
        try launchKeys(connected: true, kept: true)
        cell("B3").doubleTap()
        keys("closed: opened again", false)
        tapStill("table.keyboard")
        keys("from the button")
        app.typeText("3")
        tapStill("key.4")
        XCTAssert((thing("table.formula").value as? String ?? "").hasSuffix("34"))
        tapStill("table.done")
        cell("B4").doubleTap()
        keys("open: two taps")
    }

    func testKeysWithoutAKeyboard() throws {
        try launchKeys()
        cell("B3").tap()
        keys("one tap", false)
        cell("B3").doubleTap()
        keys("two taps")
        // The app has its own only on an iPhone.
        XCTAssertEqual(hasPad, isPhone)
        tapStill("table.keyboard")
        keys("closed", false)
        thing("table.formula").tap()
        keys("the bar")
        tapStill("table.keyboard")
        keys("closed again", false)
        tapStill("table.keyboard")
        keys("from the button")
        cell("B4").tap()
        keys("another cell")
        XCTAssertEqual(hasPad, isPhone)
    }

    func testKeysForThePencil() throws {
        for connected in [false, true] {
            try launchKeys(connected: connected, pencil: true)
            cell("B3").tap()
            keys("one tap of the Pencil, \(connected)", false)
            XCTAssert(app.staticTexts["Write by Hand"].exists || isPhone)
            tapStill("table.keyboard")
            keys("the button after writing by hand, \(connected)")
            tapStill("table.done")
            cell("B4").doubleTap()
            keys("two taps of the Pencil, \(connected)")
            tapStill("table.done")
            cell("B5").tap()
            sleep(1)
            thing("table.formula").tap()
            keys("the Pencil in the bar, \(connected)")
            tapStill("table.done")
            cell("B3").tap()
            sleep(1)
            try useFinger()
            cell("B3").doubleTap()
            keys("two taps of a finger after writing by hand, \(connected)")
        }
    }

    func testHandleWhenZoomedIn() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO", "-testZoom", "3"])
        let handle = thing("table.move")
        XCTAssert(handle.waitForExistence(timeout: 12), "no handle")
        wait("the handle can not be touched") { handle.isHittable && app.windows.firstMatch.frame.contains(handle.frame) }
        XCTAssertEqual(handle.frame.width, 44, accuracy: 0.5)
        picture("handle zoomed")
    }
}
