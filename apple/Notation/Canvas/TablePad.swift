import UIKit

/// Colors of the keyboard of the app and of the bar that stands on it, from those of the theme.
struct PadColors: Equatable {
    /// Behind the keys; keys that write, that do something else, and functions; what is on them.
    var panel, key, special, chip, ink: UInt32
    /// Under the keys; where the formula is written.
    var shadow, well: UInt32
    var accent, onAccent: UInt32
    var pressed, line: UInt32

    init(_ p: Palette) {
        let isDark = Palette.contrast(p.background, 0xFFFFFF) > Palette.contrast(p.background, 0)
        func mix(_ a: UInt32, _ b: UInt32, _ t: Double) -> UInt32 {
            [16, 8, 0].reduce(0) { sum, s in
                let x = Double(a >> s & 255), y = Double(b >> s & 255)
                return sum | UInt32((x + (y - x) * t).rounded()) << s
            }
        }
        (accent, onAccent, line) = (p.accent, p.onAccent, p.line)
        if isDark {
            (panel, key, special, chip) = (p.rail, mix(p.background, p.ink, 0.29), mix(p.background, p.ink, 0.155), mix(p.background, p.ink, 0.12))
            ink = mix(p.ink, 0xFFFFFF, 0.6)
            (shadow, well, pressed) = (mix(p.background, 0, 0.3), mix(p.background, 0, 0.22), mix(p.background, 0, 0.3))
        } else {
            (panel, key, special, chip) = (p.desk, mix(p.background, 0xFFFFFF, 0.7), mix(p.background, p.ink, 0.21), mix(p.background, p.ink, 0.05))
            ink = p.ink
            (shadow, well, pressed) = (mix(p.background, p.ink, 0.38), mix(p.background, 0xFFFFFF, 0.7), mix(p.background, p.ink, 0.32))
        }
    }
}

/// The keyboard of the app for a cell. On an iPad letters and numbers are side by side; on an iPhone,
/// and where there is no room for both, one of them at a time.
final class TablePad: UIInputView, UIInputViewAudioFeedback {
    private weak var tables: TableEditor?
    var enableInputClicksWhenVisible: Bool { true }

    enum Page { case both, numbers, letters }
    /// Of the two, where there is no room for both.
    var showsNumbers = true { didSet { if showsNumbers != oldValue { setNeedsLayout() } } }
    var colors: PadColors { didSet { if colors != oldValue { recolor() } } }

    private struct Row {
        /// Name and width, in parts of the row; nil is an empty place.
        var keys: [(String?, CGFloat)]
        var parts: CGFloat
    }

    private var page: Page?
    /// Over the edge that the system draws, where the bar begins.
    private let edge = UIView()
    private var isLow = false
    private var chips: [PadKey] = [], functions = 0
    private var panes: [[(Row, [PadKey?])]] = []
    private var tall: NSLayoutConstraint?
    private var isShifted = false, isLocked = false, shiftTime: TimeInterval = 0
    private var held: PadHeld?
    private var repeats: Timer?

    init(tables: TableEditor, colors: PadColors) {
        self.tables = tables
        self.colors = colors
        super.init(frame: CGRect(x: 0, y: 0, width: 390, height: 312), inputViewStyle: .keyboard)
        allowsSelfSizing = true
        let h = heightAnchor.constraint(equalToConstant: 312)
        h.priority = .init(999)
        h.isActive = true
        tall = h
        backgroundColor = UIColor(rgb: colors.panel)
        accessibilityIdentifier = "table.pad"
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    // MARK: - Which keys

    /// Letters with accents that have a key of their own, by the first language of the person; without any, signs.
    static let accents: [String] = {
        let known: [String: String] = [
            "it": "àèìòù", "fr": "éèàçù", "de": "äöüß", "es": "ñáéíó", "pt": "ãçéáõ", "ca": "çàéèò", "sv": "åäö", "fi": "åäö", "da": "æøå", "nb": "æøå", "nn": "æøå", "no": "æøå",
            "pl": "ąćęłó", "cs": "ěščřž", "sk": "áčéšž", "hu": "áéöőü", "tr": "çğıöş", "ro": "ăâîșț", "hr": "čćđšž", "sl": "čšž", "is": "áðéþæ", "et": "äöõü", "nl": "éëï",
        ]
        let language = Locale.preferredLanguages.first.map { String($0.prefix { $0 != "-" }) } ?? "en"
        return (known[language] ?? "?!/&\"").map(String.init)
    }()

    /// What else a key has, when it is held.
    private static let more: [String: String] = [
        "a": "àáâäãåąăæ", "c": "çćč", "d": "ďđð", "e": "éèêëęě", "g": "ğ", "i": "ìíîïı", "l": "łľ", "n": "ñńň", "o": "òóôöõøőœ", "r": "řŕ", "s": "śšşșß", "t": "ťţțþ",
        "u": "ùúûüůű", "y": "ýÿ", "z": "źżž", ".": ",;?!…", "'": "\"’", "-": "–_/", "à": "áâä", "è": "éêë", "é": "èêë", "ì": "íîï", "ò": "óôö", "ù": "úûü",
    ]

    /// A row of the page of letters of an iPhone can not have the numbers too: they are under the first row.
    private var hasDigits: Bool { page == .letters && !Self.accents.contains("?") }

    private func variants(_ k: String) -> [String] {
        var out = (Self.more[k] ?? "").map(String.init)
        if page == .letters, let i = Array("qwertyuiop").firstIndex(where: { String($0) == k }), hasDigits || isLow { out.insert(String((i + 1) % 10), at: 0) }
        return isShifted ? out.map { $0 == "ß" ? $0 : $0.uppercased() } : out
    }

    private func rows(_ page: Page) -> [[Row]] {
        func row(_ s: String, _ parts: CGFloat, _ width: CGFloat = 2) -> [(String?, CGFloat)] { s.map { (String($0), width) } }
        let decimal = Core.decimalSeparator, comma = Core.argumentSeparator, accents = Self.accents
        switch page {
        case .both:
            let before = accents.count / 2, space = 22 - CGFloat(accents.count) * 2
            let letters = [
                Row(keys: row("qwertyuiop⌫", 22), parts: 22),
                Row(keys: [(nil, 1)] + row("asdfghjkl", 22) + [("⏎", 3)], parts: 22),
                Row(keys: row("⇧zxcvbnm'.-", 22), parts: 22),
                Row(keys: accents[..<before].map { ($0, 2) } + [(" ", space)] + accents[before...].map { ($0, 2) }, parts: 22),
            ]
            let numbers = [["7", "8", "9", "÷", "("], ["4", "5", "6", "×", ")"], ["1", "2", "3", "−", ":"], ["0", decimal, "=", "+", comma]].map { Row(keys: $0.map { ($0, 1) }, parts: 5) }
            return [letters, numbers]
        case .numbers:
            return [[["7", "8", "9", "÷", "(", "⌫"], ["4", "5", "6", "×", ")", "ABC"], ["1", "2", "3", "−", ":", comma], ["0", decimal, "=", "+", "⏎"]].map { keys in
                Row(keys: keys.map { ($0, $0 == "⏎" ? 2 : 1) }, parts: 6)
            }]
        case .letters:
            var out = [
                Row(keys: row("qwertyuiop", 20), parts: 20),
                Row(keys: [(nil, 1)] + row("asdfghjkl", 20) + [(nil, 1)], parts: 20),
                Row(keys: [("⇧", 3)] + row("zxcvbnm", 20) + [("⌫", 3)], parts: 20),
                Row(keys: [("123", 3), ("'", 2), (" ", 6), (".", 2), ("-", 2), ("⏎", 5)], parts: 20),
            ]
            if !isLow {
                let first = hasDigits ? accents + [",", ":", "/", "(", ")", "?", "!"].prefix(10 - accents.count) : "1234567890".map(String.init)
                out.insert(Row(keys: first.map { ($0, 2) }, parts: 20), at: 0)
            }
            return [out]
        }
    }

    // MARK: - Making and placing them

    private static let usual = ["SUM", "AVERAGE", "IF", "SUMIF", "ROUND"]

    private func make(_ page: Page) {
        self.page = page
        (isShifted, isLocked) = (false, false)
        stop()
        subviews.forEach { $0.removeFromSuperview() }
        let known = Core.functions
        let names = Self.usual.compactMap { n in known.first { $0.english == n } }
        functions = names.count
        chips = names.map { f in chip(f.name, label: f.name, hint: TableHelp.about(f.english)) { $0.insertFunction(f.english) } }
        let all = chip("ƒ(x)", label: loc("Functions")) { _ in }
        all.menuItems = { [weak self] in
            Core.functions.map { f in UIAction(title: f.name, subtitle: TableHelp.about(f.english)) { _ in self?.tables?.insertFunction(f.english) } }
        }
        chips.append(all)
        chips.append(chip("%", label: loc("Percentage")) { $0.isFresh && !$0.draft.isEmpty ? $0.toggle(.percent) : $0.insert("%") })
        chips.append(chip("€", label: loc("Euro")) { $0.isFresh && !$0.draft.isEmpty ? $0.toggle(.currency) : $0.insert(" €") })
        for (sign, label, step) in [("←", loc("Cell to the Left"), TableEditor.Step.left), ("↑", loc("Cell Above"), .up), ("↓", loc("Cell Below"), .down), ("→", loc("Cell to the Right"), .right)] {
            chips.append(chip(sign, label: label) { $0.step(step) })
        }
        panes = rows(page).map { $0.map { row in (row, row.keys.map { $0.0.map(key) }) } }
        // In the order they are read.
        addSubview(edge)
        for k in chips + panes.flatMap({ $0.flatMap { $0.1.compactMap { $0 } } }) { addSubview(k) }
        recolor()
    }

    private func chip(_ title: String, label: String, hint: String? = nil, _ run: @escaping (TableEditor) -> Void) -> PadKey {
        let b = PadKey(title, kind: .chip, label: label)
        b.accessibilityHint = hint
        b.onPress = { [weak self] in
            UIDevice.current.playInputClick()
            if let tables = self?.tables { run(tables) }
        }
        return b
    }

    private func key(_ k: String) -> PadKey {
        let isPhonePage = page != .both
        let b: PadKey
        switch k {
        case "⌫": b = PadKey(k, kind: .special, symbol: "delete.left", label: loc("Delete"))
        case "⇧": b = PadKey(k, kind: .special, symbol: "shift", label: loc("Shift"))
        case "⏎": b = PadKey(k, kind: .special, title: loc("Return"), size: 16, label: loc("Return"))
        case " ": b = PadKey("space", kind: .plain, title: loc("Space").lowercased(), size: 16, label: loc("Space"))
        case "ABC": b = PadKey(k, kind: .special, size: 16, label: loc("Letters"))
        case "123": b = PadKey(k, kind: .special, size: 16, label: loc("Numbers"))
        case "=": b = PadKey(k, kind: .accent, size: 26, label: loc("Equals"))
        case _ where page != .letters && ["÷", "×", "−", "+", "(", ")", ":", Core.argumentSeparator].contains(k):
            let names = ["÷": loc("Divided by"), "×": loc("Times"), "−": loc("Minus"), "+": loc("Plus"), ":": loc("To")]
            b = PadKey(k, kind: .special, size: 24, label: names[k] ?? k)
        default: b = PadKey(k, kind: .plain, size: k.first?.isNumber == true && page != .letters ? 26 : isPhonePage ? 22 : 24, label: k)
        }
        b.onPress = { [weak self] in self?.pressed(k) }
        if k == "⌫" { b.onRelease = { [weak self] in self?.stop() } }
        if !variants(k).isEmpty {
            if page == .letters, let digit = variants(k).first, digit.first?.isNumber == true { b.corner = digit }
            b.onHold = { [weak self, weak b] x in if let self, let b { hold(k, over: b, x) } }
            b.onSlide = { [weak self] x in self?.held?.choose(at: x) }
            b.onEnd = { [weak self] isDone in self?.endHold(isDone) }
            b.accessibilityCustomActions = variants(k).map { v in
                UIAccessibilityCustomAction(name: v) { [weak self] _ in self?.tables?.insert(v); return true }
            }
        }
        return b
    }

    private func recolor() {
        backgroundColor = UIColor(rgb: colors.panel)
        edge.backgroundColor = backgroundColor
        for k in subviews { (k as? PadKey)?.colors = colors }
        held?.removeFromSuperview()
    }

    /// The one of the system says no for all of them.
    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool { bounds.contains(p) }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let screen = window?.windowScene?.screen.bounds.size ?? UIScreen.main.bounds.size
        let low = isPhone && min(screen.width, screen.height) == screen.height && screen.height < 500
        // Both need keys as wide as those of the smallest iPad.
        let now: Page = !isPhone && bounds.width >= 700 ? .both : showsNumbers ? .numbers : .letters
        if now != page || low != isLow {
            isLow = low
            make(now)
        }
        let side: CGFloat = isPhone ? 5 : 14, gap: CGFloat = isPhone ? 6 : 8, top: CGFloat = low ? 38 : 46
        // 54 on the display of an iPad of 970 points; a little less on lower ones.
        let key: CGFloat = low ? 31 : isPhone ? 44 : min(54, max(46, screen.height * 54 / 970))
        let count = CGFloat(panes.first?.count ?? 4), under = max(isPhone ? 8 : 22, safeAreaInsets.bottom + (isPhone ? 2 : 0))
        let height = top + 4 + count * key + (count - 1) * gap + under
        if let tall, abs(tall.constant - height) > 0.5 { tall.constant = height }
        let left = safeAreaInsets.left + side, width = bounds.width - left - safeAreaInsets.right - side
        edge.frame = CGRect(x: 0, y: -2, width: bounds.width, height: 6)
        placeChips(CGRect(x: left, y: 0, width: width, height: top))
        let between: CGFloat = panes.count > 1 ? 22 : 0
        var x = left
        for (n, pane) in panes.enumerated() {
            let w = panes.count > 1 ? (width - between) * (n == 0 ? 11 : 5) / 16 : width
            // What can be touched goes to the middle of what is between the keys, and to the edges.
            let from = n == 0 ? 0 : x - between / 2, to = n == panes.count - 1 ? bounds.width : x + w + between / 2
            for (i, (row, keys)) in pane.enumerated() {
                let part = (w - (row.parts - 1) * gap) / row.parts, y = top + 4 + CGFloat(i) * (key + gap)
                let y0 = i == 0 ? top : y - gap / 2, y1 = i == pane.count - 1 ? bounds.height : y + key + gap / 2
                var at: CGFloat = 0
                let firstKey = keys.firstIndex { $0 != nil }, lastKey = keys.lastIndex { $0 != nil }
                for (j, k) in keys.enumerated() {
                    let span = row.keys[j].1
                    let cap = CGRect(x: x + at * (part + gap), y: y, width: span * part + (span - 1) * gap, height: key)
                    at += span
                    guard let k else { continue }
                    let x0 = j == firstKey ? from : cap.minX - gap / 2, x1 = j == lastKey ? to : cap.maxX + gap / 2
                    k.frame = CGRect(x: x0, y: y0, width: x1 - x0, height: y1 - y0)
                    k.cap = cap.offsetBy(dx: -x0, dy: -y0)
                }
            }
            x += w + between
        }
    }

    /// Functions from the left, as many as there is room for (the others are in the menu); the rest from the right.
    private func placeChips(_ r: CGRect) {
        guard chips.count > functions + 6 else { return }
        var padding: CGFloat = isPhone ? 9 : 14
        let gap: CGFloat = isPhone ? 5 : 8, apart: CGFloat = isPhone ? 8 : 12
        func width(_ k: PadKey) -> CGFloat { max(isPhone ? 32 : 38, ceil(k.textWidth) + padding * 2) }
        let menu = chips[functions], signs = Array(chips[(functions + 1)...(functions + 2)]), arrows = Array(chips[(functions + 3)...])
        var shown = functions
        func needed() -> CGFloat { (chips[..<shown] + chips[functions...]).reduce(0) { $0 + width($1) + gap } + apart * 2 - gap }
        while needed() > r.width, padding > 7 { padding -= 1 }
        while needed() > r.width, shown > 1 { shown -= 1 }
        // Away from the arrows, if there is room.
        let before = apart + min(90, max(0, r.width - needed()))
        func place(_ k: PadKey, _ x: CGFloat) {
            let w = width(k), h: CGFloat = min(30, r.height - 6)
            k.frame = CGRect(x: x - gap / 2, y: r.minY, width: w + gap, height: r.height)
            k.cap = CGRect(x: gap / 2, y: (r.height - h) / 2, width: w, height: h)
        }
        var x = r.minX
        for (i, k) in chips[..<functions].enumerated() {
            k.isHidden = i >= shown
            if !k.isHidden { place(k, x); x += width(k) + gap }
        }
        place(menu, x)
        x = r.maxX
        for k in arrows.reversed() { x -= width(k); place(k, x); x -= gap }
        x -= before
        for k in signs.reversed() { x -= width(k); place(k, x); x -= gap }
    }

    // MARK: - Pressed

    private func pressed(_ k: String) {
        guard let tables else { return }
        UIDevice.current.playInputClick()
        switch k {
        case "⇧":
            let now = CACurrentMediaTime()
            if isShifted, !isLocked, now - shiftTime < 0.4 { isLocked = true } else { (isShifted, isLocked) = (!isShifted, false) }
            shiftTime = now
            showShift()
        case "⌫":
            tables.deleteBackward()
            repeats?.invalidate()
            let timer = Timer(fire: .now + 0.45, interval: 0.08, repeats: true) { [weak self] _ in
                MainActor.assumeIsolated {
                    guard let tables = self?.tables, self?.window != nil, !tables.isFresh, !tables.draft.isEmpty else { return self?.stop() ?? () }
                    UIDevice.current.playInputClick()
                    tables.deleteBackward()
                }
            }
            RunLoop.main.add(timer, forMode: .common)
            repeats = timer
        case "⏎": tables.step(.enter)
        case "ABC": tables.useKeypad(false)
        case "123": tables.useKeypad(true)
        case "=", "+", "−", "×", "÷": tables.insertOperator(k)
        default:
            tables.insert(isShifted ? (k == "ß" ? k : k.uppercased()) : k)
            if isShifted, !isLocked, k.first?.isLetter == true {
                wasShifted = true
                isShifted = false
                showShift()
            } else { wasShifted = isLocked }
        }
    }

    /// The last letter was a capital: so are those under it.
    private var wasShifted = false

    private func stop() {
        repeats?.invalidate()
        repeats = nil
    }

    private func showShift() {
        for (row, keys) in panes.flatMap({ $0 }) {
            for (name, k) in zip(row.keys, keys) {
                guard let n = name.0, let k else { continue }
                if n == "⇧" {
                    k.show(symbol: isLocked ? "capslock.fill" : isShifted ? "shift.fill" : "shift")
                    k.accessibilityValue = isLocked ? loc("Locked") : isShifted ? loc("On") : nil
                } else if n.count == 1, n != "ß", n.first?.isLetter == true { k.show(title: isShifted ? n.uppercased() : n) }
            }
        }
    }

    private func hold(_ k: String, over key: PadKey, _ x: CGFloat) {
        let all = variants(k).map { wasShifted && $0 != "ß" ? $0.uppercased() : $0 }
        let strip = PadHeld(all, colors: colors), cap = key.convert(key.cap, to: self)
        let w = strip.width
        strip.frame = CGRect(x: min(max(4, cap.midX - 22), max(4, bounds.width - w - 4)), y: max(0, cap.minY - 54), width: w, height: 50)
        addSubview(strip)
        held = strip
        strip.choose(at: x)
    }

    private func endHold(_ isDone: Bool) {
        guard let strip = held else { return }
        held = nil
        strip.removeFromSuperview()
        guard isDone, let v = strip.chosen, let tables else { return }
        // The key itself was already written.
        tables.deleteBackward()
        tables.insert(v)
    }
}

/// A key. It takes touches also around what is drawn of it, so that none is lost between two keys.
final class PadKey: UIControl {
    enum Kind { case plain, special, accent, chip }

    let kind: Kind
    /// Where it is drawn, in it.
    var cap = CGRect.zero { didSet { if cap != oldValue { setNeedsLayout() } } }
    var onPress: () -> Void = {}
    var onRelease: (() -> Void)?
    var onHold: ((CGFloat) -> Void)?
    var onSlide: ((CGFloat) -> Void)?
    var onEnd: ((Bool) -> Void)?
    /// Instead of being pressed it opens these.
    var menuItems: (() -> [UIMenuElement])? {
        didSet {
            isContextMenuInteractionEnabled = menuItems != nil
            showsMenuAsPrimaryAction = menuItems != nil
        }
    }
    /// What it writes when it is held, in small.
    var corner: String? { didSet { small.text = corner } }
    var colors: PadColors? { didSet { recolor() } }

    private let face = UIView(), text = UILabel(), image = UIImageView(), small = UILabel()
    private var hold: DispatchWorkItem?

    init(_ name: String, kind: Kind, title: String? = nil, symbol: String? = nil, size: CGFloat = 24, label: String) {
        self.kind = kind
        super.init(frame: .zero)
        face.isUserInteractionEnabled = false
        face.layer.cornerRadius = 9
        face.layer.cornerCurve = .continuous
        face.layer.shadowOpacity = kind == .chip ? 0 : 1
        face.layer.shadowRadius = 0
        face.layer.shadowOffset = CGSize(width: 0, height: 1.5)
        addSubview(face)
        text.font = .systemFont(ofSize: kind == .chip ? (isPhone ? 14 : 15.5) : size, weight: kind == .chip || kind == .accent ? .semibold : .regular)
        text.textAlignment = .center
        text.adjustsFontSizeToFitWidth = true
        text.minimumScaleFactor = 0.6
        small.font = .systemFont(ofSize: 10, weight: .medium)
        image.contentMode = .center
        for v in [text, image, small] { face.addSubview(v) }
        if let symbol { show(symbol: symbol) } else { text.text = title ?? name }
        isAccessibilityElement = true
        accessibilityLabel = label
        accessibilityIdentifier = "key.\(name)"
        accessibilityTraits = .keyboardKey
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    var textWidth: CGFloat { text.intrinsicContentSize.width }

    func show(title: String) { text.text = title }
    func show(symbol: String) { image.image = UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 18, weight: .medium)) }

    override func layoutSubviews() {
        super.layoutSubviews()
        face.frame = cap
        face.layer.shadowPath = UIBezierPath(roundedRect: face.bounds, cornerRadius: 9).cgPath
        text.frame = face.bounds.insetBy(dx: 2, dy: 0)
        image.frame = face.bounds
        small.sizeToFit()
        small.frame.origin = CGPoint(x: face.bounds.width - small.bounds.width - 4, y: 2)
    }

    private func recolor() {
        guard let c = colors else { return }
        let fill: UInt32, ink: UInt32
        switch kind {
        case .plain: (fill, ink) = (c.key, c.ink)
        case .special: (fill, ink) = (c.special, c.ink)
        case .chip: (fill, ink) = (c.chip, c.ink)
        case .accent: (fill, ink) = (c.accent, c.onAccent)
        }
        face.backgroundColor = UIColor(rgb: isHighlighted ? c.pressed : fill)
        face.layer.shadowColor = UIColor(rgb: c.shadow).cgColor
        text.textColor = UIColor(rgb: isHighlighted ? c.ink : ink)
        image.tintColor = UIColor(rgb: c.ink)
        small.textColor = UIColor(rgb: c.ink)
    }

    override var isHighlighted: Bool { didSet { if isHighlighted != oldValue { recolor() } } }

    // MARK: Touches

    override func beginTracking(_ touch: UITouch, with event: UIEvent?) -> Bool {
        guard menuItems == nil else { return super.beginTracking(touch, with: event) }
        onPress()
        if let onHold {
            let work = DispatchWorkItem { [weak self] in
                guard let self, let superview else { return }
                onHold(touch.location(in: superview).x)
            }
            hold = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4, execute: work)
        }
        return true
    }

    override func continueTracking(_ touch: UITouch, with event: UIEvent?) -> Bool {
        if menuItems != nil { return super.continueTracking(touch, with: event) }
        onSlide?(touch.location(in: superview).x)
        return true
    }

    override func endTracking(_ touch: UITouch?, with event: UIEvent?) {
        super.endTracking(touch, with: event)
        end(true)
    }

    override func cancelTracking(with event: UIEvent?) {
        super.cancelTracking(with: event)
        end(false)
    }

    private func end(_ isDone: Bool) {
        hold?.cancel()
        hold = nil
        onRelease?()
        onEnd?(isDone)
    }

    override func accessibilityActivate() -> Bool {
        guard menuItems == nil else { return super.accessibilityActivate() }
        onPress()
        onRelease?()
        return true
    }

    override func contextMenuInteraction(_ interaction: UIContextMenuInteraction, configurationForMenuAtLocation location: CGPoint) -> UIContextMenuConfiguration? {
        guard let menuItems else { return nil }
        return UIContextMenuConfiguration(actionProvider: { _ in UIMenu(children: menuItems()) })
    }
}

/// What a key has when it is held: the finger slides over them.
private final class PadHeld: UIView {
    private let all: [String], colors: PadColors
    private var labels: [UILabel] = []
    private(set) var chosen: String?
    private static let one: CGFloat = 44
    var width: CGFloat { CGFloat(all.count) * Self.one + 8 }

    init(_ all: [String], colors: PadColors) {
        (self.all, self.colors) = (all, colors)
        super.init(frame: .zero)
        isUserInteractionEnabled = false
        backgroundColor = UIColor(rgb: colors.key)
        layer.cornerRadius = 11
        layer.borderWidth = 1
        layer.borderColor = UIColor(rgb: colors.line).cgColor
        (layer.shadowOpacity, layer.shadowRadius, layer.shadowOffset) = (0.3, 6, CGSize(width: 0, height: 2))
        labels = all.enumerated().map { i, s in
            let l = UILabel(frame: CGRect(x: 4 + CGFloat(i) * Self.one, y: 4, width: Self.one, height: 42))
            l.text = s
            l.textAlignment = .center
            l.font = .systemFont(ofSize: 24)
            l.layer.cornerRadius = 8
            l.clipsToBounds = true
            addSubview(l)
            return l
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    /// At a point of the keyboard.
    func choose(at x: CGFloat) {
        let i = min(max(0, Int((x - frame.minX - 4) / Self.one)), all.count - 1)
        chosen = all[i]
        for (j, l) in labels.enumerated() {
            l.backgroundColor = j == i ? UIColor(rgb: colors.accent) : .clear
            l.textColor = UIColor(rgb: j == i ? colors.onAccent : colors.ink)
        }
    }
}
