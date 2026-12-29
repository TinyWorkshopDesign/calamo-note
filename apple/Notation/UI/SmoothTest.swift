#if DEBUG
import UIKit

/// How smoothly the screen follows, measured on the device itself: `-testSmooth YES` moves an
/// open notebook, `-testPassword YES` writes in the sheet for a new password. The results go to
/// smooth.txt, in the caches folder.
@MainActor
final class SmoothTest: NSObject {
    private var link: CADisplayLink?
    private var last: CFTimeInterval = 0
    private var gaps: [Double] = []
    private var step: (Int) -> Void = { _ in }
    private var lines: [String] = []

    private static var file: URL {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("smooth.txt")
    }

    private func save() { try? (lines.joined(separator: "\n") + "\n").write(to: Self.file, atomically: true, encoding: .utf8) }

    @objc private func tick(_ link: CADisplayLink) {
        let now = CACurrentMediaTime()
        if last > 0 { gaps.append((now - last) * 1000) }
        last = now
        step(gaps.count)
    }

    /// Calls `step` at every frame and says how regularly they came.
    private func run(_ name: String, seconds: Double, step: @escaping (Int) -> Void = { _ in }) async -> [Double] {
        (gaps, last, self.step) = ([], 0, step)
        let link = CADisplayLink(target: self, selector: #selector(tick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        try? await Task.sleep(for: .seconds(seconds))
        link.invalidate()
        let sorted = gaps.sorted()
        guard let worst = sorted.last else { return [] }
        lines.append(String(format: "%@: %.0f frames a second, usual gap %.1f ms, worst %.1f, over 20 ms: %d of %d", name,
                            1000 * Double(gaps.count) / gaps.reduce(0, +), sorted[sorted.count / 2], worst, gaps.filter { $0 > 20 }.count, gaps.count))
        return gaps
    }

    func canvas(_ canvas: CanvasView) async {
        lines = ["screen: up to \(canvas.window?.windowScene?.screen.maximumFramesPerSecond ?? 0) frames a second"]
        for (name, step) in canvas.smoothSteps() {
            canvas.renderStats = (0, 0)
            let frames = await run(name, seconds: 3, step: step).count
            let (n, time) = canvas.renderStats
            lines.append(String(format: "    drawn %.2f times a frame, %.2f ms each", Double(n) / Double(max(1, frames)), time * 1000 / Double(max(1, n))))
        }
        save()
    }

    func password() async {
        func fields(_ v: UIView) -> [UITextField] { (v as? UITextField).map { [$0] } ?? v.subviews.flatMap(fields) }
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first else { return }
        let plain = UITextField(frame: CGRect(x: 0, y: -100, width: 100, height: 30))
        let secure = windows.flatMap(fields).filter(\.isSecureTextEntry)
        lines = ["password fields: \(secure.count)"]
        var all: [(String, UITextField)] = secure.prefix(1).map { ("password", $0) }
        if UserDefaults.standard.string(forKey: "testPassword") == "plain" {
            window.addSubview(plain)
            all.insert(("plain field first", plain), at: 0)
        }
        for (name, field) in all {
            let start = CACurrentMediaTime()
            var shown: CFTimeInterval?
            let token = NotificationCenter.default.addObserver(forName: UIResponder.keyboardDidShowNotification, object: nil, queue: nil) { _ in
                shown = shown ?? CACurrentMediaTime()
            }
            field.becomeFirstResponder()
            let asked = CACurrentMediaTime() - start
            _ = await run("\(name), keyboard coming", seconds: 3)
            NotificationCenter.default.removeObserver(token)
            lines.append(String(format: "    asking took %.0f ms, keyboard there after %.0f ms", asked * 1000, ((shown ?? .nan) - start) * 1000))
            let typed = await run("\(name), a letter every 10 frames", seconds: 2) { if $0 % 10 == 0 { field.insertText("a") } }
            _ = typed
        }
        plain.removeFromSuperview()
        save()
    }
}
#endif
