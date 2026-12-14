import SwiftUI
import WebKit

/// Web mode: a WKWebView with a bundled page drawing on a 2D canvas.
/// No messages cross the bridge while drawing; the page posts its stats line
/// once per second only so it shows up in the device console.
struct WebInkView: UIViewRepresentable {
    var probe: Bool
    var clearToken: Int
    /// Turns off WebKit's "rendering updates near 60 fps" preference through a
    /// private WKPreferences API. A Tauri app would have to do the same.
    var unlock120: Bool

    final class Coordinator: NSObject, WKScriptMessageHandler {
        var clearToken = 0
        var probe = false
        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            if let text = message.body as? String {
                print("[stats] " + text.replacingOccurrences(of: "\n", with: " | "))
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        let unlocked = unlock120 ? Self.disablePreferNear60FPS(config.preferences) : false
        #if targetEnvironment(simulator)
        let allowTouch = true
        #else
        let allowTouch = false
        #endif
        let script = "window.INK_CONFIG = {allowTouch: \(allowTouch), probe: \(probe), unlock120Requested: \(unlock120), unlock120Applied: \(unlocked), selftest: \(UserDefaults.standard.bool(forKey: "selftest"))};"
        config.userContentController.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        config.userContentController.add(context.coordinator, name: "stats")

        let web = WKWebView(frame: .zero, configuration: config)
        web.isOpaque = true
        web.backgroundColor = .white
        web.scrollView.isScrollEnabled = false
        web.scrollView.bounces = false
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.scrollView.pinchGestureRecognizer?.isEnabled = false
        web.isInspectable = true
        if let url = Bundle.main.url(forResource: "ink", withExtension: "html") {
            web.loadFileURL(url, allowingReadAccessTo: url.deletingLastPathComponent())
        }
        context.coordinator.clearToken = clearToken
        context.coordinator.probe = probe
        return web
    }

    func updateUIView(_ web: WKWebView, context: Context) {
        let c = context.coordinator
        if c.probe != probe {
            c.probe = probe
            web.evaluateJavaScript("window.ink && ink.setProbe(\(probe))")
        }
        if c.clearToken != clearToken {
            c.clearToken = clearToken
            web.evaluateJavaScript("window.ink && ink.clear()")
        }
    }

    static func dismantleUIView(_ web: WKWebView, coordinator: Coordinator) {
        web.configuration.userContentController.removeScriptMessageHandler(forName: "stats")
    }

    /// Private API (prototype only): WKPreferences._features / _setEnabled:forFeature:.
    static func disablePreferNear60FPS(_ prefs: WKPreferences) -> Bool {
        let featuresSel = NSSelectorFromString("_features")
        let setSel = NSSelectorFromString("_setEnabled:forFeature:")
        let cls: AnyObject = WKPreferences.self
        guard cls.responds(to: featuresSel), prefs.responds(to: setSel),
              let features = cls.perform(featuresSel)?.takeUnretainedValue() as? [NSObject]
        else {
            print("[web] private feature API not available")
            return false
        }
        guard let feature = features.first(where: { ($0.value(forKey: "key") as? String) == "PreferPageRenderingUpdatesNear60FPSEnabled" }) else {
            print("[web] PreferPageRenderingUpdatesNear60FPSEnabled feature not found")
            return false
        }
        typealias SetFn = @convention(c) (AnyObject, Selector, Bool, AnyObject) -> Void
        let fn = unsafeBitCast(prefs.method(for: setSel), to: SetFn.self)
        fn(prefs, setSel, false, feature)
        print("[web] PreferPageRenderingUpdatesNear60FPSEnabled = false")
        return true
    }
}
