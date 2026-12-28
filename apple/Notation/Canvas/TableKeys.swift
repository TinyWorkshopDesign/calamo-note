import GameController
import UIKit

/// What is on the screen to type in a cell.
///
/// With a keyboard connected, also the one of a Mac beside the iPad, the system keeps its own off the
/// screen and no app can call it. A keyboard of the app stays: when a person asks for one and nothing
/// comes, that is the one shown. What the keyboard connected is, and where, can not be known.
extension TableEditor {
    enum Pad { case numbers, letters }

    /// The keyboard of the app in use; nil for the one of the system.
    var pad: Pad? {
        guard !isMac, showsKeys else { return nil }
        if usesKeypad, isPhone || systemHides { return .numbers }
        return systemHides ? .letters : nil
    }

    /// With keys to press, the ones on the screen were closed: they come again only from their button.
    private static var isClosed: Bool {
        get { hasKeys && UserDefaults.standard.bool(forKey: "notation.table.keysClosed") }
        set { UserDefaults.standard.set(newValue, forKey: "notation.table.keysClosed") }
    }

    /// Something to type with has to be on the screen. `chosen`: from the button, whatever was closed before.
    func askForKeys(chosen: Bool = false) {
        guard !isMac, isOpen else { return }
        if chosen { Self.isClosed = false }
        guard !Self.isClosed else { return }
        makePad()
        showsKeys = true
        reloadKeys()
        lookForKeys()
    }

    /// Before they are shown: the system asks the field for its keyboard also while one is being made.
    private func makePad() {
        guard padView == nil else { return }
        let made = TablePad(tables: self, colors: padColors)
        made.showsNumbers = usesKeypad
        padView = made
    }

    /// After a moment: whether the system shows its keyboard.
    func lookForKeys() {
        keysCheck?.cancel()
        guard showsKeys, pad == nil else { return }
        let check = DispatchWorkItem { [weak self] in
            guard let self, showsKeys, pad == nil, !areKeysUp, activeField != nil else { return }
            makePad()
            systemHides = true
            reloadKeys()
        }
        keysCheck = check
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: check)
    }

    var activeField: CellField? { [barField, cellField].lazy.compactMap { $0 }.first { $0.isFirstResponder } }

    func reloadKeys() {
        for field in [barField, cellField] { field?.placeAssistant() }
        activeField?.reloadInputViews()
        placeBar()
    }

    /// On the keyboard of the app while this is on the screen.
    func placeBar() {
        let isOnKeys = areKeysUp && pad != nil && isTyping
        if isJoined != isOnKeys { isJoined = isOnKeys }
    }

    /// The button of the bar.
    func toggleKeys() {
        guard isTyping, areKeysUp else { return startTyping(chosen: true) }
        if pad != nil, Self.hasKeys { Self.isClosed = true }
        restKeys()
    }

    /// Nothing is typed on the screen for now. A cell goes on waiting for keys to press, if there are.
    func restKeys() {
        keysCheck?.cancel()
        guard Self.hasKeys, !areKeysUp || pad != nil else { return stopTyping() }
        guard showsKeys else { return }
        showsKeys = false
        reloadKeys()
    }

    /// From numbers to letters on an iPhone: those of the app at once, and not after the keys went
    /// down to see whether the system has its own.
    func keepKeys() {
        if isJoined, Self.hasKeys, !systemShows { systemHides = true }
    }

    /// Numbers, or letters: of the system if it shows them.
    func useKeypad(_ on: Bool) {
        usesKeypad = on
        // Without keys to press nothing says that they are still kept off.
        if !on, !Self.hasKeys { systemHides = false }
        keepKeys()
        reloadKeys()
        lookForKeys()
    }

    /// Writing by hand in a field needs no keys.
    func writesByHand() {
        keysCheck?.cancel()
        guard showsKeys, !areKeysUp || pad != nil else { return }
        showsKeys = false
        reloadKeys()
    }

    func watchKeys() {
        guard !isMac else { return }
        let center = NotificationCenter.default
        for name in [UIResponder.keyboardWillShowNotification, UIResponder.keyboardDidShowNotification, UIResponder.keyboardWillHideNotification, UIResponder.keyboardDidChangeFrameNotification] {
            center.addObserver(self, selector: #selector(keysMoved(_:)), name: name, object: nil)
        }
        for name in [Notification.Name.GCKeyboardDidConnect, .GCKeyboardDidDisconnect, UIApplication.didBecomeActiveNotification] {
            center.addObserver(self, selector: #selector(keysMayHaveChanged(_:)), name: name, object: nil)
        }
    }

    @objc private func keysMoved(_ n: Notification) {
        guard n.userInfo?[UIResponder.keyboardIsLocalUserInfoKey] as? Bool != false, let end = n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let screen = (canvas?.window?.screen ?? .main).bounds
        // Floating it has no place. With keys to press a strip of suggestions may stay, which is no keyboard.
        let isUp = n.name != UIResponder.keyboardWillHideNotification && (end == .zero || end.intersection(screen).height > 120)
        if isUp, activeField != nil, pad == nil, systemHides { systemHides = false }
        if areKeysUp != isUp { areKeysUp = isUp }
        if isUp, showsKeys, activeField != nil, pad == nil, !isJoined, Self.hasKeys { systemShows = true }
        keysPlace?.cancel()
        let top = isUp && end != .zero ? canvas?.window.map { $0.convert(end, from: $0.screen.coordinateSpace).minY } : nil
        // Not while it moves: the view is making room for it.
        let place = DispatchWorkItem { [weak self] in if let self, keysTop != top { keysTop = top } }
        keysPlace = place
        DispatchQueue.main.asyncAfter(deadline: .now() + (top == nil ? 0 : 0.6), execute: place)
        placeBar()
    }

    @objc private func keysMayHaveChanged(_ n: Notification) {
        let isGone = n.name == .GCKeyboardDidDisconnect
        if n.name != UIApplication.didBecomeActiveNotification { systemShows = false }
        guard systemHides, isGone || !isTyping else { return }
        systemHides = false
        guard isTyping else { return }
        reloadKeys()
        lookForKeys()
    }
}
