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
        makePads(letters: false)
        showsKeys = true
        reloadKeys()
        lookForKeys()
    }

    /// Before they are shown: the system asks the field for its keyboard also while one is being made.
    private func makePads(letters needsLetters: Bool) {
        if keypad == nil { keypad = TableKeypad(tables: self) }
        if needsLetters, letters == nil { letters = TableLetters(tables: self) }
    }

    /// After a moment: whether the system shows its keyboard.
    func lookForKeys() {
        keysCheck?.cancel()
        guard showsKeys, pad == nil else { return }
        let check = DispatchWorkItem { [weak self] in
            guard let self, showsKeys, pad == nil, !areKeysUp, activeField != nil else { return }
            makePads(letters: true)
            systemHides = true
            reloadKeys()
        }
        keysCheck = check
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5, execute: check)
    }

    var activeField: CellField? { [barField, cellField].lazy.compactMap { $0 }.first { $0.isFirstResponder } }

    func reloadKeys() { activeField?.reloadInputViews() }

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

    /// Numbers, or letters: of the system if it shows them.
    func useKeypad(_ on: Bool) {
        usesKeypad = on
        // Without keys to press nothing says that they are still kept off.
        if !on, !Self.hasKeys { systemHides = false }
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
    }

    @objc private func keysMayHaveChanged(_ n: Notification) {
        let isGone = n.name == .GCKeyboardDidDisconnect
        guard systemHides, isGone || !isTyping else { return }
        systemHides = false
        guard isTyping else { return }
        reloadKeys()
        lookForKeys()
    }
}

/// Letters, for a cell, where the system keeps its keyboard off the screen.
final class TableLetters: UIInputView, UIInputViewAudioFeedback {
    private weak var tables: TableEditor?
    var enableInputClicksWhenVisible: Bool { true }

    private enum Shift { case off, once, locked }
    private var shift = Shift.off { didSet { if shift != oldValue { showShift() } } }
    private var shiftTime: TimeInterval = 0
    private var letters: [(button: UIButton, letter: String)] = []
    private weak var shiftKey: UIButton?

    /// Held, a letter has these too.
    private static let more: [String: String] = [
        "a": "àáâäãåąæ", "c": "çćč", "d": "ďđ", "e": "èéêëęě", "g": "ğ", "i": "ìíîïı", "l": "łľ", "n": "ñńň", "o": "òóôöõøőœ", "r": "řŕ", "s": "śšşß", "t": "ťţ",
        "u": "ùúûüůű", "y": "ýÿ", "z": "źżž", ".": "?!…", ",": ";", "'": "\"’", "-": "–_/",
    ]

    init(tables: TableEditor?) {
        self.tables = tables
        super.init(frame: CGRect(x: 0, y: 0, width: 390, height: 330), inputViewStyle: .keyboard)
        allowsSelfSizing = true
        let isLow = UIScreen.main.bounds.height < 500
        let rows = (isLow ? [] : ["1234567890"]) + ["qwertyuiop", "asdfghjkl", "⇧zxcvbnm⌫"]
        let keys = UIStackView()
        (keys.axis, keys.spacing, keys.distribution) = (.vertical, 7, .fillEqually)
        // Every row is ten keys wide.
        for row in rows {
            let line = UIView()
            let count = CGFloat(row.count), isLast = row.hasPrefix("⇧")
            var at: CGFloat = (10 - count - (isLast ? 1 : 0)) / 2
            for c in row {
                let k = String(c), width: CGFloat = k == "⇧" || k == "⌫" ? 1.5 : 1
                put(key(k), in: line, from: at, width: width)
                at += width
            }
            keys.addArrangedSubview(line)
        }
        let last = UIView()
        var at: CGFloat = 0
        for (k, width) in [("123", 1.5), (",", 1), ("'", 1), (" ", 3), ("-", 1), (".", 1), ("Done", 1.5)] as [(String, CGFloat)] {
            put(key(k), in: last, from: at, width: width)
            at += width
        }
        keys.addArrangedSubview(last)
        TableKeypad.lay(TableSigns.row(tables, switches: false), keys, in: self, height: isLow ? 152 : 262, width: 720)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    private func put(_ b: UIButton, in line: UIView, from: CGFloat, width: CGFloat) {
        b.translatesAutoresizingMaskIntoConstraints = false
        line.addSubview(b)
        // As a part of the line: a constraint has no other way to say where in it.
        let start = UILayoutGuide()
        line.addLayoutGuide(start)
        NSLayoutConstraint.activate([
            start.leadingAnchor.constraint(equalTo: line.leadingAnchor), start.widthAnchor.constraint(equalTo: line.widthAnchor, multiplier: max(from, 0.0001) / 10),
            b.leadingAnchor.constraint(equalTo: start.trailingAnchor, constant: 2.5), b.widthAnchor.constraint(equalTo: line.widthAnchor, multiplier: width / 10, constant: -5),
            b.topAnchor.constraint(equalTo: line.topAnchor), b.bottomAnchor.constraint(equalTo: line.bottomAnchor),
        ])
    }

    private func key(_ k: String) -> UIButton {
        let b: UIButton
        switch k {
        case "⇧":
            b = TableKeypad.button(k, symbol: "shift", label: loc("Shift"), isGray: true)
            shiftKey = b
        case "⌫": b = TableKeypad.button(k, symbol: "delete.left", label: loc("Delete"), isGray: true)
        case "123": b = TableKeypad.button(k, label: loc("Numbers"), isGray: true)
        case "Done": b = TableKeypad.button(k, title: loc("Done"), label: loc("Done"), isGray: true)
        case " ": b = TableKeypad.button("space", title: "", label: loc("Space"), isGray: false)
        default: b = TableKeypad.button(k, label: k, isGray: false)
        }
        b.addAction(UIAction { [weak self] _ in self?.pressed(k) }, for: .touchDown)
        if k == "⌫" { b.addGestureRecognizer(UILongPressGestureRecognizer(target: self, action: #selector(held(_:)))) }
        if k.count == 1, k.first?.isLetter == true { letters.append((b, k)) }
        if let more = Self.more[k] {
            // The key itself was already written.
            b.menu = UIMenu(options: .displayInline, children: [UIDeferredMenuElement.uncached { [weak self] done in
                done(more.map { c in
                    let s = self?.wasCapital == true && c != "ß" ? String(c).uppercased() : String(c)
                    return UIAction(title: s) { [weak self] _ in
                        self?.tables?.deleteBackward()
                        self?.tables?.insert(s)
                    }
                })
            }])
        }
        return b
    }

    /// The last letter written, for those it has when it is held.
    private var wasCapital = false

    private func pressed(_ k: String) {
        guard let tables else { return }
        UIDevice.current.playInputClick()
        switch k {
        case "⇧":
            let now = CACurrentMediaTime()
            shift = shift == .off ? .once : shift == .once && now - shiftTime < 0.4 ? .locked : .off
            shiftTime = now
        case "⌫": tables.deleteBackward()
        case "123": tables.useKeypad(true)
        case "Done": tables.done()
        default:
            wasCapital = shift != .off
            tables.insert(wasCapital ? k.uppercased() : k)
            if shift == .once { shift = .off }
        }
    }

    private func showShift() {
        for (b, letter) in letters { TableKeypad.title(shift == .off ? letter : letter.uppercased(), of: b) }
        shiftKey?.configuration?.image = UIImage(systemName: shift == .off ? "shift" : shift == .once ? "shift.fill" : "capslock.fill", withConfiguration: UIImage.SymbolConfiguration(pointSize: 18))
        shiftKey?.isSelected = shift != .off
    }

    /// Held: all of it.
    @objc private func held(_ g: UILongPressGestureRecognizer) { if g.state == .began { tables?.deleteToStart() } }
}
