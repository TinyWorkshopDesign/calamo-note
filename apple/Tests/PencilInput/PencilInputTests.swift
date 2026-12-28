// Run with scripts/test-pencil-input.sh, which then reads what each notebook was left with.
import XCTest

final class PencilInputTests: XCTestCase {
    /// Draws in the app with a library named after the case.
    private func draw(_ name: String, _ stand: String, tool: String = "pen", extra: [String] = [], undo: Bool = false, _ lines: [(CGVector, CGVector)]) {
        let app = XCUIApplication(bundleIdentifier: "design.tinyworkshop.notation")
        // Without it touches stay those of fingers.
        app.launchEnvironment = stand.isEmpty ? [:] : ["STAND": stand, "DYLD_INSERT_LIBRARIES": ProcessInfo.processInfo.environment["STAND_LIBRARY"]!]
        app.launchArguments = ["-testLibrary", "\(ProcessInfo.processInfo.environment["RUN"]!)-\(name)", "-openFirst", "YES", "-testTool", tool, "-ink.shapes", "NO", "-writingHand", "right"] + extra
        app.launch()
        sleep(3)
        for (a, b) in lines {
            app.coordinate(withNormalizedOffset: a).press(forDuration: 0.02, thenDragTo: app.coordinate(withNormalizedOffset: b), withVelocity: 700, thenHoldForDuration: 0)
        }
        if undo { app.buttons["Undo"].firstMatch.tap() }
        sleep(1)
        app.terminate()
    }

    private let row = [(CGVector(dx: 0.35, dy: 0.45), CGVector(dx: 0.6, dy: 0.45)), (CGVector(dx: 0.35, dy: 0.6), CGVector(dx: 0.6, dy: 0.6))]

    func testNormal() { draw("normal", "none", row) }
    func testTaken() { draw("taken", "take", row) }
    func testUndo() { draw("undo", "take", undo: true, row) }
    func testFinger() { draw("finger", "", extra: ["-fingerDraws", "YES"], row) }
    func testLeft() { draw("left", "leave", row) }
    func testLostToo() { draw("lost", "all", row) }
    func testRuler() { draw("ruler", "take", extra: ["-showRuler", "0"], [(CGVector(dx: 0.35, dy: 0.5), CGVector(dx: 0.6, dy: 0.5))]) }
    func testEdge() { draw("edge", "take", extra: ["-testZoom", "2"], [(CGVector(dx: 0.99, dy: 0.5), CGVector(dx: 0.7, dy: 0.5))]) }
    func testEraser() {
        draw("eraser", "none", row)
        draw("eraser", "take", tool: "eraser", [(CGVector(dx: 0.3, dy: 0.45), CGVector(dx: 0.65, dy: 0.45))])
    }
}
