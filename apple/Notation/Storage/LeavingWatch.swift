import UIKit

/// Tells when the app was left for long enough, and hides what is shown in the app
/// switcher. On the Mac an app is left when another one is used.
@MainActor
final class LeavingWatch {
    /// Whether there is something to lock.
    var isNeeded: () -> Bool = { false }
    /// Whether it is on the screen.
    var isSeen: () -> Bool = { false }
    var lock: () -> Void = {}
    /// Called when the app is back, before it is seen.
    var returned: () -> Void = {}
    /// The question of the system about face or finger takes the app's place too.
    var isAsking = false

    private var left: Date?
    private var timer: Timer?
    private var curtain: UIWindow?
    /// The windows under it.
    private var covered: [UIWindow] = []

    init() {
        let center = NotificationCenter.default
        let leaving = isMac ? Notification.Name("NSApplicationDidResignActiveNotification") : UIApplication.didEnterBackgroundNotification
        let back = isMac ? Notification.Name("NSApplicationDidBecomeActiveNotification") : UIApplication.didBecomeActiveNotification
        center.addObserver(self, selector: #selector(leave), name: leaving, object: nil)
        center.addObserver(self, selector: #selector(comeBack), name: back, object: nil)
        if !isMac { center.addObserver(self, selector: #selector(hide), name: UIApplication.willResignActiveNotification, object: nil) }
    }

    @objc private func leave() {
        guard isNeeded(), !isAsking else { return }
        let wait = AutoLock.current.rawValue
        guard wait > 0 else { return lock() }
        left = .now
        timer = Timer.scheduledTimer(withTimeInterval: TimeInterval(wait), repeats: false) { [weak self] _ in MainActor.assumeIsolated { self?.expire() } }
    }

    @objc private func comeBack() {
        // Timers stand still with the app.
        if let left, Date.now.timeIntervalSince(left) >= TimeInterval(AutoLock.current.rawValue) || left > .now { expire() }
        timer?.invalidate()
        (left, timer) = (nil, nil)
        returned()
        guard curtain != nil else { return }
        Task {
            // What was open is closed only now, and must not be seen: no longer than a second.
            for _ in 0..<20 where !isNeeded() && isCovered { try? await Task.sleep(for: .milliseconds(50)) }
            // Left again meanwhile.
            guard UIApplication.shared.applicationState == .active else { return }
            for w in covered { w.alpha = 1 }
            (curtain, covered) = (nil, [])
        }
    }

    /// Something is still over the library.
    private var isCovered: Bool {
        UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows).contains { $0.rootViewController?.presentedViewController != nil }
    }

    private func expire() {
        left = nil
        if isNeeded() { lock() }
    }

    /// In time for the picture the system takes of the app: once it is in the background,
    /// a new window is not in it any more.
    @objc private func hide() {
        guard isSeen(), !isAsking, curtain == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first else { return }
        let window = UIWindow(windowScene: scene)
        let cover = UIViewController()
        cover.view.backgroundColor = .systemBackground
        let icon = UIImageView(image: UIImage(systemName: "lock.fill", withConfiguration: UIImage.SymbolConfiguration(pointSize: 64)))
        icon.tintColor = .tertiaryLabel
        icon.translatesAutoresizingMaskIntoConstraints = false
        cover.view.addSubview(icon)
        NSLayoutConstraint.activate([icon.centerXAnchor.constraint(equalTo: cover.view.centerXAnchor), icon.centerYAnchor.constraint(equalTo: cover.view.centerYAnchor)])
        window.rootViewController = cover
        window.windowLevel = .alert + 1
        window.isHidden = false
        window.layoutIfNeeded()
        curtain = window
        // Coming back, the system shows what is under it for a moment.
        covered = scene.windows.filter { $0 !== window && $0.alpha > 0 }
        for w in covered { w.alpha = 0 }
    }
}
