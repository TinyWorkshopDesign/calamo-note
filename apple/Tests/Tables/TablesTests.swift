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
        thing("key.Done").tap()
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

    func testHandleWhenZoomedIn() {
        launch(["-testTables", "all", "-testCell", "Materiali!B2", "-testKeyboard", "NO", "-testZoom", "3"])
        let handle = thing("table.move")
        XCTAssert(handle.waitForExistence(timeout: 12), "no handle")
        wait("the handle can not be touched") { handle.isHittable && app.windows.firstMatch.frame.contains(handle.frame) }
        XCTAssertEqual(handle.frame.width, 44, accuracy: 0.5)
        picture("handle zoomed")
    }
}
