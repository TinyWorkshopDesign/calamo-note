import UIKit

/// The text box being written: the text with the cursor, a frame around it, and
/// handles to move it, delete it and change its width. It lies in the zoomed
/// content of the canvas, in document points.
///
/// A box no wider than its text grows with it, up to `room`; one that was given a
/// width, or whose text has reached the edge of the page, wraps there.
final class TextBoxEditor: UIView, UITextViewDelegate {
    /// The box as it would be saved now.
    var box: TextBoxInfo {
        var b = written
        let r = shown
        b.origin = CGPoint(x: r.minX, y: 0).applying(base.toPage)
        b.size = r.size
        return b
    }

    /// With the text and its look, where `base` is.
    private var written: TextBoxInfo {
        var b = base
        b.take(storage, trailing: trailingList, style: typing)
        return b
    }

    /// Place and angle; its width is where the text wraps now.
    private var base: TextBoxInfo
    /// Of what is typed next.
    private var typing: TextStyle
    /// Of the last line when nothing is on it: no letter there can have it.
    private var trailingList: TextList?
    /// The box is as wide as the text.
    private var fitsText: Bool
    /// Paper the box is on.
    private let paper: CGSize
    /// Of the page, in document points.
    var pageOrigin: CGPoint { didSet { if pageOrigin != oldValue { place() } } }
    private let textView: BoxTextView
    private var storage: NSTextStorage { textView.textStorage }
    /// Bullets and numbers, under the text.
    private let markers = MarkerView()
    private let layoutManager = NSLayoutManager()
    private let outline = CAShapeLayer()
    private let mover = Handle(symbol: "arrow.up.and.down.and.arrow.left.and.right", label: loc("Move Text Box"))
    private let remover = Handle(symbol: "trash", label: loc("Delete Text Box"))
    private let widener = Handle(symbol: "arrow.left.and.right", label: loc("Width of Text Box"))
    /// `base` and `box` when a handle was grabbed.
    private var dragStart: (base: TextBoxInfo, box: TextBoxInfo)?

    /// Screen points per page point: the frame and the handles do not zoom.
    var zoom: CGFloat { didSet { if zoom != oldValue { setNeedsLayout() } } }
    /// Pixels per page point the text is drawn with.
    private var sharpness: CGFloat = 0

    /// Something was typed or moved.
    var onChange: () -> Void = {}
    var onDelete: () -> Void = {}
    /// Escape.
    var onDone: () -> Void = {}

    static let minWidth = TextBoxInfo.minWidth

    init(_ box: TextBoxInfo, paper: CGSize, pageOrigin: CGPoint, zoom: CGFloat) {
        base = box
        self.paper = paper
        self.pageOrigin = pageOrigin
        self.zoom = zoom
        fitsText = box.fitsText
        let storage = NSTextStorage(attributedString: box.attributed)
        typing = TextFormatting.style(storage, at: storage.length - 1) ?? box.style
        trailingList = box.trailingList
        let container = TextLayout.container(width: box.size.width)
        layoutManager.addTextContainer(container)
        storage.addLayoutManager(layoutManager)
        textView = BoxTextView(frame: .zero, textContainer: container)
        super.init(frame: .zero)

        layer.anchorPoint = .zero
        outline.fillColor = nil
        outline.strokeColor = UIColor.systemBlue.cgColor
        layer.addSublayer(outline)

        textView.delegate = self
        textView.backgroundColor = .clear
        textView.textContainerInset = .zero
        textView.isScrollEnabled = false
        textView.clipsToBounds = false
        // The paper is light also when the app is dark.
        textView.overrideUserInterfaceStyle = .light
        textView.tintColor = .systemBlue
        textView.accessibilityLabel = loc("Text Box")
        textView.onEscape = { [weak self] in self?.onDone() }
        textView.onDeleteBackward = { [weak self] in self?.leaveList() ?? false }
        textView.adjustCaret = { [weak self] in self?.caret($0, at: $1) ?? $0 }
        markers.isUserInteractionEnabled = false
        markers.backgroundColor = .clear
        markers.contentMode = .redraw
        markers.onDraw = { [weak self] in self?.drawMarkers() }
        addSubview(markers)
        addSubview(textView)

        for handle in [mover, remover, widener] { addSubview(handle) }
        mover.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(moved(_:))))
        widener.addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(widened(_:))))
        remover.addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(removed)))
        remover.onActivate = { [weak self] in self?.onDelete() }
        if fitsText { makeRoom() }
        place()
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    // MARK: - Layout

    private var used: CGRect {
        guard storage.length == 0 else { return TextLayout.used(layoutManager, textView.textContainer) }
        let x = TextLayout.emptyLineStart(typing, trailingList, width: base.size.width)
        return CGRect(x: x, y: 0, width: 0, height: typing.uiFont.lineHeight)
    }

    /// The box in the points of `base`.
    private var shown: CGRect {
        let u = used
        guard fitsText, !isWrapped else { return CGRect(x: 0, y: 0, width: base.size.width, height: u.height) }
        return CGRect(x: u.minX, y: 0, width: max(u.width + 1, Self.minWidth / 2), height: u.height)
    }

    /// Some line is broken by the width.
    private var isWrapped: Bool { written.naturalWidth > base.size.width }

    /// Lets a box that fits its text grow: from its left edge, its middle or its
    /// right edge, depending on how the text is aligned.
    private func makeRoom() { base = base.resized(width: base.room(on: paper)) }

    /// Puts the view where `base` says.
    private func place() {
        textView.textContainer.size = CGSize(width: base.size.width, height: .greatestFiniteMagnitude)
        transform = CGAffineTransform(rotationAngle: base.angle)
        center = CGPoint(x: pageOrigin.x + base.origin.x, y: pageOrigin.y + base.origin.y)
        bounds.size = CGSize(width: base.size.width, height: max(used.height, 1))
        markers.setNeedsDisplay()
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        textView.frame = bounds
        markers.frame = bounds
        let gap = 5 / zoom
        let r = shown.insetBy(dx: -gap, dy: -gap)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        outline.lineWidth = 1.2 / zoom
        outline.path = UIBezierPath(roundedRect: r, cornerRadius: 3 / zoom).cgPath
        CATransaction.commit()
        let away = 16 / zoom
        // Side by side over a narrow box they would cover each other.
        let half = max(r.width / 2, 24 / zoom)
        for (handle, x, y) in [(mover, r.midX - half, r.minY - away), (remover, r.midX + half, r.minY - away), (widener, r.maxX + away, r.midY)] {
            handle.transform = CGAffineTransform(scaleX: 1 / zoom, y: 1 / zoom)
            handle.center = CGPoint(x: x, y: y)
        }
        applySharpness()
    }

    /// Draws the text again for the present zoom.
    func sharpen(_ pixelsPerPoint: CGFloat) {
        sharpness = pixelsPerPoint
        applySharpness()
    }

    private func applySharpness() {
        // Beyond this a long text would take too much memory.
        let area = max(bounds.width * bounds.height, 1)
        let s = min(sharpness, (12_000_000 / area).squareRoot())
        guard s > 0 else { return }
        func apply(_ v: UIView) {
            if abs(v.contentScaleFactor - s) > 0.01 {
                v.contentScaleFactor = s
                v.setNeedsDisplay()
            }
            v.subviews.forEach(apply)
        }
        apply(textView)
        apply(markers)
    }

    private func drawMarkers() {
        TextLayout.drawMarkers(layoutManager, textView.textContainer, trailing: trailingList, style: typing)
    }

    /// The cursor is as tall as its line, without the space between lines; on a
    /// last line without text it is where writing will start.
    private func caret(_ r: CGRect, at i: Int) -> CGRect {
        var r = r
        if isEmptyLastLine(i) {
            r.origin.x = max(TextLayout.emptyLineStart(typing, trailingList, width: base.size.width) - r.width / 2, 0)
            r.size.height = typing.uiFont.lineHeight
        } else if storage.length > 0 {
            let glyph = layoutManager.glyphIndexForCharacter(at: min(i, storage.length - 1))
            let line = layoutManager.lineFragmentRect(forGlyphAt: glyph, effectiveRange: nil)
            let extra = (storage.attribute(.paragraphStyle, at: min(i, storage.length - 1), effectiveRange: nil) as? NSParagraphStyle)?.lineSpacing ?? 0
            if extra > 0, r.height > line.height - extra { r.size.height = line.height - extra }
        }
        return r
    }

    /// The end of the text, with nothing before it on its line.
    private func isEmptyLastLine(_ i: Int) -> Bool {
        i == storage.length && (i == 0 || storage.mutableString.character(at: i - 1) == 10)
    }

    override func willMove(toSuperview superview: UIView?) {
        super.willMove(toSuperview: superview)
        // It does not keep its targets alive.
        if superview == nil { textView.undoManager?.removeAllActions(withTarget: self) }
    }

    // The handles are outside the bounds.
    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool {
        bounds.contains(p) || subviews.contains { $0.point(inside: convert(p, to: $0), with: event) }
    }

    /// The cursor, in this view.
    var cursor: CGRect? { textView.selectedTextRange.map { convert(textView.caretRect(for: $0.end), from: textView) } }

    // MARK: - Editing

    @discardableResult
    func startTyping() -> Bool {
        textView.selectedRange = NSRange(location: storage.length, length: 0)
        selected = textView.selectedRange
        useTyping()
        isUntouched = storage.length > 0
        return textView.becomeFirstResponder()
    }

    /// After choosing something elsewhere.
    func resumeTyping() { if !textView.isFirstResponder { textView.becomeFirstResponder() } }

    var isEmpty: Bool { storage.length == 0 }

    /// The box was added to the notebook.
    func saved(as id: String) { base.id = id }

    var isTyping: Bool { textView.isFirstResponder }

    /// Undoes the last typing. False if there is none left.
    func undoTyping() -> Bool {
        guard let u = textView.undoManager, u.canUndo else { return false }
        u.undo()
        return true
    }

    func redoTyping() -> Bool {
        guard let u = textView.undoManager, u.canRedo else { return false }
        u.redo()
        return true
    }

    /// The cursor is still where it was when the box was opened, and nothing was typed.
    private var isUntouched = false
    /// Selection that `typing` belongs to.
    private var selected = NSRange(location: 0, length: 0)
    /// The text is changing: list of the paragraph it changes in.
    private var changing: TextList??
    /// The cursor moved, or its text looks different.
    var onSelection: () -> Void = {}

    private func useTyping() {
        guard textView.markedTextRange == nil else { return }
        var a = typing.attributes
        let list = self.list(at: textView.selectedRange.location)
        a[.boxList] = list?.rawValue
        a[.paragraphStyle] = typing.paragraph(list, lineHeight: typing.uiFont.lineHeight)
        textView.typingAttributes = a
    }

    /// Of the paragraph that has `i`.
    private func list(at i: Int) -> TextList? {
        isEmptyLastLine(i) ? trailingList : TextFormatting.list(storage, at: TextFormatting.paragraph(storage.mutableString, at: i).location)
    }

    /// How a letter typed at `i` looks: as the one before it, or as the one after it
    /// at the start of a line.
    private func style(at i: Int) -> TextStyle? {
        let start = TextFormatting.paragraph(storage.mutableString, at: i).location
        return TextFormatting.style(storage, at: i > start ? i - 1 : i)
    }

    /// What a format applies to: the selection; all of a box just opened; else the
    /// word the cursor is in. Nil: only what is typed next.
    private var formatted: NSRange? {
        let r = textView.selectedRange
        if r.length > 0 { return r }
        if isUntouched { return NSRange(location: 0, length: storage.length) }
        return TextFormatting.word(storage, around: r.location)
    }

    var look: TextLook {
        let r = textView.selectedRange
        if r.length > 0 || isUntouched, let range = formatted, let look = TextFormatting.look(storage, in: range) { return look }
        return TextLook(style: typing, list: list(at: r.location))
    }

    func format(_ format: TextFormat) {
        textView.unmarkText()
        let now = box, on = look.turnsOn(format)
        keepForUndo(format)
        let range = textView.selectedRange
        switch format {
        case .list(let list):
            let all = isUntouched ? NSRange(location: 0, length: storage.length) : range
            // Not the paragraph after a selected line break.
            if !isEmptyLastLine(all.location) { change { TextFormatting.apply(format, on: on, to: $0, in: all) } }
            if isEmptyLastLine(NSMaxRange(all)), all.length == 0 || isUntouched { trailingList = list }
        case .align, .spacing:
            change { TextFormatting.apply(format, on: on, to: $0, in: range) }
            TextFormatting.apply(format, on: on, to: &typing)
        default:
            if let formatted { change { TextFormatting.apply(format, on: on, to: $0, in: formatted) } }
            TextFormatting.apply(format, on: on, to: &typing)
        }
        changedLook(from: now)
    }

    private func change(_ body: (NSTextStorage) -> Void) {
        storage.beginEditing()
        body(storage)
        storage.endEditing()
    }

    /// The letters are wider or narrower, or aligned another way: a box that fits its
    /// text keeps its edge or its middle where it was.
    private func changedLook(from now: TextBoxInfo) {
        useTyping()
        base = now
        base.style = typing
        if fitsText {
            base = base.resized(width: min(max(written.naturalWidth + 1, Self.minWidth / 2), base.room(on: paper)))
            makeRoom()
        }
        place()
        onChange()
        onSelection()
    }

    // MARK: Undo

    private struct Look {
        var text: NSAttributedString
        var typing: TextStyle
        var trailingList: TextList?
    }

    /// Dragging in the color picker is one step.
    private var lastFormat: (format: TextFormat, range: NSRange)?

    private func keepForUndo(_ format: TextFormat) {
        let range = textView.selectedRange
        defer { lastFormat = (format, range) }
        if let last = lastFormat, last.range == range, last.format.isSameKind(as: format) { return }
        registerUndo()
    }

    private func registerUndo() {
        let look = Look(text: NSAttributedString(attributedString: storage), typing: typing, trailingList: trailingList)
        guard let u = textView.undoManager else { return }
        // A step of its own, apart from what was typed just before.
        if u.groupsByEvent, u.groupingLevel == 1, !u.isUndoing, !u.isRedoing {
            u.endUndoGrouping()
            // Closed at the end of the event, as the one before would have been.
            u.beginUndoGrouping()
        }
        u.registerUndo(withTarget: self) { $0.restore(look) }
    }

    /// Only the look: the text has its own steps, before and after this one.
    private func restore(_ look: Look) {
        let now = box
        registerUndo()
        lastFormat = nil
        let n = (storage.string as NSString).commonPrefix(with: look.text.string, options: .literal).utf16.count
        change { s in
            look.text.enumerateAttributes(in: NSRange(location: 0, length: n)) { a, r, _ in s.setAttributes(a, range: r) }
            TextFormatting.dress(s, in: NSRange(location: 0, length: s.length))
        }
        (typing, trailingList) = (look.typing, look.trailingList)
        changedLook(from: now)
    }

    // MARK: Lists

    private func setList(_ list: TextList?, at i: Int) {
        let now = box
        registerUndo()
        lastFormat = nil
        if isEmptyLastLine(i) { trailingList = list } else { change { TextFormatting.apply(.list(list), on: true, to: $0, in: NSRange(location: i, length: 0)) } }
        changedLook(from: now)
    }

    /// Backspace at the start of an item takes it out of the list.
    private func leaveList() -> Bool {
        let r = textView.selectedRange
        guard r.length == 0, textView.markedTextRange == nil, TextFormatting.paragraph(storage.mutableString, at: r.location).location == r.location,
              list(at: r.location) != nil else { return false }
        setList(nil, at: r.location)
        return true
    }

    func textView(_ textView: UITextView, shouldChangeTextIn range: NSRange, replacementText text: String) -> Bool {
        isUntouched = false
        lastFormat = nil
        let paragraph = TextFormatting.paragraph(storage.mutableString, at: range.location)
        let list = self.list(at: range.location)
        if range.length == 0, textView.markedTextRange == nil {
            let content = storage.mutableString.substring(with: paragraph)
            if text == "\n", list != nil, content.isEmpty || content == "\n" {
                // Return on an empty item ends the list.
                setList(nil, at: range.location)
                return false
            }
            if text == " ", list == nil {
                let start = NSRange(location: paragraph.location, length: range.location - paragraph.location)
                let kinds: [String: TextList] = ["-": .bullet, "*": .bullet, "•": .bullet, "1.": .number, "1)": .number]
                if let kind = kinds[storage.mutableString.substring(with: start)] {
                    replace(start, with: "")
                    setList(kind, at: start.location)
                    return false
                }
            }
        }
        changing = .some(list)
        useTyping()
        return true
    }

    /// As if typed, with its own undo.
    private func replace(_ range: NSRange, with text: String) {
        guard let from = textView.position(from: textView.beginningOfDocument, offset: range.location),
              let to = textView.position(from: from, offset: range.length), let place = textView.textRange(from: from, to: to) else { return }
        changing = .some(list(at: range.location))
        textView.replace(place, withText: text)
        changing = nil
    }

    func textViewDidChange(_ textView: UITextView) {
        isUntouched = false
        let end = textView.selectedRange.location
        // The item written is empty now, or a new one starts.
        if let list = changing, isEmptyLastLine(end) { trailingList = list }
        changing = nil
        if textView.markedTextRange == nil { tidy() }
        selected = textView.selectedRange
        useTyping()
        place()
        onChange()
        onSelection()
    }

    /// Letters that came without a style get that of what is typed; the paragraphs
    /// that were joined or split are in one list or none.
    private func tidy() {
        let all = NSRange(location: 0, length: storage.length)
        guard all.length > 0 else { return }
        change { s in
            var bare: [NSRange] = []
            s.enumerateAttribute(.boxStyle, in: all) { value, r, _ in if value == nil { bare.append(r) } }
            for r in bare { TextFormatting.restyle(s, typing, in: r) }
            TextFormatting.paragraphs(s, in: all) { r in
                var known = NSRange()
                let list = s.attribute(.boxList, at: r.location, longestEffectiveRange: &known, in: r)
                guard known != r else { return }
                if let list { s.addAttribute(.boxList, value: list, range: r) } else { s.removeAttribute(.boxList, range: r) }
            }
            TextFormatting.dress(s, in: all)
        }
    }

    func textViewDidChangeSelection(_ textView: UITextView) {
        // Typing moves the cursor too, before the text is in order.
        guard changing == nil, textView.markedTextRange == nil else { return onSelection() }
        if textView.selectedRange != selected {
            selected = textView.selectedRange
            isUntouched = false
            lastFormat = nil
            if let style = TextFormatting.look(storage, in: selected)?.style ?? style(at: selected.location) { typing = style }
        }
        useTyping()
        onSelection()
    }

    /// The system's own items, then those for the look of the text.
    func textView(_ textView: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
        let items = TextFormatMenu.items(look).map { $0.element { [weak self] in self?.format($0) } }
        return UIMenu(children: suggestedActions + [UIMenu(options: .displayInline, children: items)])
    }

    // MARK: - Handles

    @objc private func removed() { onDelete() }

    @objc private func moved(_ g: UIPanGestureRecognizer) {
        guard let superview else { return }
        if g.state == .began { dragStart = (base, box) }
        move(by: g.translation(in: superview))
        finishDrag(g)
    }

    /// From where it was when the drag started.
    private func move(by d: CGPoint) {
        guard let start = dragStart else { return }
        let to = Self.keep(start.box.moved(by: d), on: paper).origin
        base = start.base.moved(by: CGPoint(x: to.x - start.box.origin.x, y: to.y - start.box.origin.y))
        // Only the place changes: nothing to lay out again.
        center = CGPoint(x: pageOrigin.x + base.origin.x, y: pageOrigin.y + base.origin.y)
    }

    /// As the handle would, for timing it.
    func simulateMove(_ steps: Int) {
        dragStart = (base, box)
        for i in 0..<steps {
            move(by: CGPoint(x: CGFloat(i % 60), y: CGFloat(i % 40)))
            CATransaction.flush()
        }
        dragStart = nil
    }

    /// Writes and formats as typing and choosing would; returns what went wrong.
    func simulateFormatting() async -> String {
        var out: [String] = []
        func check(_ name: String, _ ok: Bool) { if !ok { out.append("\(name): \(box.text.debugDescription) \(box.style) \(box.runs) \(box.lists)") } }
        /// What is done at once is undone at once.
        func pause() async { try? await Task.sleep(for: .milliseconds(15)) }
        func format(_ f: TextFormat) async {
            self.format(f)
            await pause()
        }
        /// Letter by letter, with the questions a keyboard asks.
        func type(_ text: String) async {
            for c in text {
                if textView(textView, shouldChangeTextIn: textView.selectedRange, replacementText: String(c)) { textView.insertText(String(c)) }
                await pause()
            }
        }
        func select(_ text: String) { textView.selectedRange = storage.mutableString.range(of: text) }
        func style(_ text: String) -> TextStyle { TextFormatting.style(storage, at: storage.mutableString.range(of: text).location) ?? TextStyle(size: 1) }
        func end() { textView.selectedRange = NSRange(location: storage.length, length: 0) }

        await format(.font(AppFont(rawValue: "Georgia")))
        await type("Shopping 🍎 for the party")
        check("font of a new box", box.style.font.rawValue == "Georgia" && box.runs.isEmpty)
        select("party")
        await format(.bold)
        await format(.color(0xD2281EFF))
        check("bold word", style("party").bold && style("party").color == 0xD2281EFF && !style("the").bold)
        check("still selected", textView.selectedRange.length == 5)
        let saved = try? JSONDecoder().decode(TextBoxInfo.self, from: JSONEncoder().encode(box))
        check("saved and read", saved.map { $0.isWritten(like: box) } == true)
        _ = undoTyping()
        check("undo color", style("party").bold && style("party").color != 0xD2281EFF)
        _ = redoTyping()
        check("redo color", style("party").color == 0xD2281EFF)
        textView.selectedRange = NSRange(location: 2, length: 0)
        await format(.italic)
        check("word around the cursor", style("Shopping").italic && !style("for").italic)
        select("for the")
        await format(.underline)
        end()
        if look.style.bold { await format(.bold) }
        await format(.color(0x1C1C1EFF))
        await type("\n- bread")
        check("list by typing", box.text.hasSuffix("\nbread") && box.lists == [nil, .bullet])
        await type("\nmilk and a lot of other things that take more than one line, up to the edge of the page")
        check("next item", box.lists == [nil, .bullet, .bullet])
        await type("\n")
        check("empty item", box.lists == [nil, .bullet, .bullet, .bullet])
        textView.deleteBackward()
        check("backspace leaves the list", box.lists == [nil, .bullet, .bullet] && box.text.hasSuffix("\n"))
        await type("then")
        check("after the list", box.lists == [nil, .bullet, .bullet] && box.text.hasSuffix("\nthen"))
        await type("\n1. wash")
        await type("\ncut\n\nend")
        check("numbers end with an empty item", box.lists == [nil, .bullet, .bullet, nil, .number, .number] && box.text.hasSuffix("cut\nend"))
        await format(.list(.number))
        check("list from the menu", box.lists.last == .number && box.lists.count == 7)
        select("cut")
        await format(.strike)
        await format(.size(24))
        await format(.spacing(1.5))
        check("spacing of all", box.style.spacing == 1.5 && box.runs.allSatisfy { $0.style.spacing == 1.5 })
        await format(.spacing(1))
        end()
        check("marks and text agree", storage.length == (textView.text as NSString).length)
        check("on the page", box.origin.x >= 0 && box.origin.x + box.size.width <= paper.width)
        // Undone and done again, all of it is as it was.
        let before = box
        for _ in 0..<40 where undoTyping() { await pause() }
        out.append("undone to \(box.text.debugDescription)")
        for _ in 0..<60 where redoTyping() { await pause() }
        check("all done again", box.isWritten(like: before))
        return out.joined(separator: "\n")
    }

    @objc private func widened(_ g: UIPanGestureRecognizer) {
        if g.state == .began {
            // From now on it has the width it is given.
            let now = box
            base = now
            fitsText = false
            dragStart = (now, now)
        }
        guard let start = dragStart else { return }
        base.size.width = max(Self.minWidth, start.base.size.width + g.translation(in: self).x)
        place()
        finishDrag(g)
    }

    private func finishDrag(_ g: UIPanGestureRecognizer) {
        guard g.state == .ended || g.state == .cancelled || g.state == .failed else { return }
        dragStart = nil
        if fitsText {
            base = box
            makeRoom()
            place()
        }
        onChange()
    }

    /// Moved back so that its middle is on the page.
    static func keep(_ box: TextBoxInfo, on paper: CGSize) -> TextBoxInfo {
        let c = CGPoint(x: box.size.width / 2, y: box.size.height / 2).applying(box.toPage)
        let to = CGPoint(x: min(max(c.x, 0), paper.width), y: min(max(c.y, 0), paper.height))
        return box.moved(by: CGPoint(x: to.x - c.x, y: to.y - c.y))
    }
}

extension TextBoxInfo {
    func moved(by d: CGPoint) -> TextBoxInfo {
        var b = self
        b.origin = CGPoint(x: origin.x + d.x, y: origin.y + d.y)
        return b
    }
}

private final class MarkerView: UIView {
    var onDraw: () -> Void = {}
    override func draw(_ rect: CGRect) { onDraw() }
}

/// Escape ends the editing.
private final class BoxTextView: UITextView {
    var onEscape: () -> Void = {}
    /// Returns true if there is nothing to delete.
    var onDeleteBackward: () -> Bool = { false }
    var adjustCaret: (CGRect, Int) -> CGRect = { r, _ in r }

    override func deleteBackward() { if !onDeleteBackward() { super.deleteBackward() } }

    override func caretRect(for position: UITextPosition) -> CGRect {
        adjustCaret(super.caretRect(for: position), offset(from: beginningOfDocument, to: position))
    }

    override var keyCommands: [UIKeyCommand]? {
        let escape = UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(escaped))
        escape.wantsPriorityOverSystemBehavior = true
        return (super.keyCommands ?? []) + [escape]
    }

    @objc private func escaped() { onEscape() }
}

/// A round button on the frame of the box, easier to hit than it is large.
private final class Handle: UIView {
    var onActivate: () -> Void = {}

    init(symbol: String, label: String) {
        super.init(frame: CGRect(x: 0, y: 0, width: 26, height: 26))
        backgroundColor = .systemBlue
        layer.cornerRadius = 13
        layer.borderColor = UIColor.white.cgColor
        layer.borderWidth = 1.5
        let image = UIImageView(image: UIImage(systemName: symbol, withConfiguration: UIImage.SymbolConfiguration(pointSize: 11, weight: .semibold)))
        image.tintColor = .white
        image.contentMode = .center
        image.frame = bounds
        addSubview(image)
        isAccessibilityElement = true
        accessibilityLabel = label
        accessibilityTraits = .button
        if isMac { addInteraction(UIPointerInteraction()) }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func point(inside p: CGPoint, with event: UIEvent?) -> Bool { bounds.insetBy(dx: -9, dy: -9).contains(p) }

    override func accessibilityActivate() -> Bool {
        onActivate()
        return true
    }
}
