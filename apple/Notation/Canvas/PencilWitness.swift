#if PENCIL_DIAGNOSTICS
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Watches the contacts of the Pencil without taking part: it never recognizes anything,
/// and holds up, cancels and prevents nothing. It tells whether a contact goes on
/// for a gesture recognizer after the system cancelled it for the view.
final class PencilWitness: UIGestureRecognizer {
    /// Where lengths are measured.
    private weak var space: UIView?
    private var contact: ObjectIdentifier?
    private var watch = PencilWatch()
    private var onChange: ((PencilTrace.Witness) -> Void)?

    init(space: UIView, touches: UITouch.TouchType = .pencil) {
        self.space = space
        super.init(target: nil, action: nil)
        allowedTouchTypes = [NSNumber(value: touches.rawValue)]
        requiresExclusiveTouchType = false
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    override func shouldRequireFailure(of other: UIGestureRecognizer) -> Bool { false }
    override func shouldBeRequiredToFail(by other: UIGestureRecognizer) -> Bool { false }

    /// What it saw of a contact that ended for the view; nil if nothing.
    func seen(_ t: UITouch) -> PencilTrace.Witness? {
        contact == ObjectIdentifier(t) ? watch.result : nil
    }

    /// The view lost this contact. `change` is called now, and again when it is over here too.
    func follow(_ t: UITouch, change: @escaping (PencilTrace.Witness) -> Void) {
        guard contact == ObjectIdentifier(t) else { return }
        watch.lost(at: t.timestamp)
        change(watch.result)
        if watch.result.end == nil { onChange = change }
    }

    private func add(_ t: UITouch, _ event: UIEvent) {
        let batch = event.coalescedTouches(for: t) ?? []
        for c in batch.isEmpty ? [t] : batch {
            let p = c.preciseLocation(in: space)
            watch.add(x: Double(p.x), y: Double(p.y), time: c.timestamp)
        }
    }

    private func finish(_ end: String, at time: TimeInterval) {
        guard contact != nil, watch.result.end == nil else { return }
        watch.end(end, at: time)
        onChange?(watch.result)
        onChange = nil
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first else { return }
        finish("replaced", at: t.timestamp)
        contact = ObjectIdentifier(t)
        watch = PencilWatch()
        add(t, event)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        for t in touches where contact == ObjectIdentifier(t) { add(t, event) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        for t in touches where contact == ObjectIdentifier(t) {
            add(t, event)
            finish("ended", at: t.timestamp)
        }
        // Never recognized: ready for the next contact.
        state = .failed
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        for t in touches where contact == ObjectIdentifier(t) { finish("cancelled", at: t.timestamp) }
        state = .failed
    }

    /// Also when the system takes it out of the contact without a word.
    override func reset() {
        super.reset()
        finish("reset", at: ProcessInfo.processInfo.systemUptime)
    }
}
#endif
