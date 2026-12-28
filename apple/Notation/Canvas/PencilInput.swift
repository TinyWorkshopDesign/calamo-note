import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Gives the contacts of the Pencil on a view to the canvas. The view itself is not enough:
/// iPadOS at times takes the Pencil away from it a moment after it touched, for a gesture
/// of its own that there is not (seen on iPadOS 27.4, with the hand on the screen), and the line
/// would stop there. A gesture recognizer keeps getting the contact until the Pencil is lifted.
/// It never recognizes anything, and cancels, delays and prevents nothing.
final class PencilInput: UIGestureRecognizer {
    private let handle: (Set<UITouch>, UIEvent, UITouch.Phase) -> Void
    /// The contact was taken from here too, and nothing else will come.
    private let onLost: () -> Void
    private var contacts = 0

    init(handle: @escaping (Set<UITouch>, UIEvent, UITouch.Phase) -> Void, onLost: @escaping () -> Void) {
        self.handle = handle
        self.onLost = onLost
        super.init(target: nil, action: nil)
        allowedTouchTypes = [NSNumber(value: UITouch.TouchType.pencil.rawValue)]
        // Whatever the fingers and the palm do meanwhile.
        requiresExclusiveTouchType = false
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    override func shouldRequireFailure(of other: UIGestureRecognizer) -> Bool { false }
    override func shouldBeRequiredToFail(by other: UIGestureRecognizer) -> Bool { false }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        contacts += touches.count
        handle(touches, event, .began)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) { handle(touches, event, .moved) }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { finish(touches, event, .ended) }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { finish(touches, event, .cancelled) }

    private func finish(_ touches: Set<UITouch>, _ event: UIEvent, _ phase: UITouch.Phase) {
        contacts = max(0, contacts - touches.count)
        handle(touches, event, phase)
        // Ready for the next contact.
        if contacts == 0 { state = .failed }
    }

    override func reset() {
        super.reset()
        guard contacts > 0 else { return }
        contacts = 0
        onLost()
    }
}
