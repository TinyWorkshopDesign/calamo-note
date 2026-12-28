#if targetEnvironment(macCatalyst)
import UIKit

/// The window of the Mac. The system ends an app with a single scene when its window is
/// closed, so on the Mac more than one is declared (see `project.yml`): the app then stays
/// in the Dock, and a click there makes the window again. There is still only one: two
/// could open the same notebook, and both would write to the log of this device.
final class MacWindow: UIResponder, UIApplicationDelegate {
    /// The scene of the window.
    private static weak var scene: UIScene?
    /// The content of the window.
    private static var content: Claim?

    /// Made with the content of a window, once.
    final class Claim: ObservableObject {
        /// Not for a second window, nor once the window is closed: the system keeps its views
        /// for a while, and they would answer to what is meant for the next one.
        @Published fileprivate(set) var isMain: Bool
        @MainActor init() {
            isMain = MacWindow.content == nil
            if isMain { MacWindow.content = self }
        }
    }

    func application(_ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(connected), name: UIScene.willConnectNotification, object: nil)
        center.addObserver(self, selector: #selector(disconnected), name: UIScene.didDisconnectNotification, object: nil)
        return true
    }

    override func buildMenu(with builder: UIMenuBuilder) {
        super.buildMenu(with: builder)
        if builder.system == .main { builder.remove(menu: .newScene) }
    }

    @objc private func connected(_ note: Notification) {
        // Only windows of the app. With more scenes declared, sheets, popovers and the search field
        // in the toolbar have scenes of their own: without them they are empty.
        guard let new = note.object as? UIWindowScene, new.session.role == .windowApplication else { return }
        guard let scene = Self.scene, scene !== new else {
            Self.scene = new
            // Tabs are windows too. Set by UIKit when it starts, and so not before.
            (NSClassFromString("NSWindow") as AnyObject?)?.setValue(false, forKey: "allowsAutomaticWindowTabbing")
            AppActions.shared.hasWindow = true
            return
        }
        // Another one, however it was asked for: the first comes forward instead.
        DispatchQueue.main.async {
            let app = UIApplication.shared
            app.requestSceneSessionDestruction(new.session, options: nil)
            app.requestSceneSessionActivation(scene.session, userActivity: nil, options: nil)
        }
    }

    @objc private func disconnected(_ note: Notification) {
        guard let old = note.object as? UIScene, old === Self.scene else { return }
        Self.scene = nil
        NotebookStore.shared.windowClosed()
        AppActions.shared.windowClosed()
        Self.content?.isMain = false
        Self.content = nil
    }
}
#endif
