import SwiftUI

/// What can be done with text, for the menus: the bar's and the menu bar's
/// (SwiftUI), and that of the right click (UIKit).
struct TextFormatMenu: Identifiable {
    enum Kind {
        case format(TextFormat, isOn: Bool)
        case menu([TextFormatMenu])
        /// Set apart from the others.
        case section([TextFormatMenu])
    }

    var title: String
    var symbol: String?
    /// Filled circle, for colors.
    var color: UInt32?
    var kind: Kind
    /// With Command, in the menu bar.
    var key: KeyboardShortcut?

    var id: String { title }

    private static func item(_ title: String, _ symbol: String? = nil, color: UInt32? = nil, does format: TextFormat, isOn: Bool = false,
                             key: KeyboardShortcut? = nil) -> TextFormatMenu {
        TextFormatMenu(title: title, symbol: symbol, color: color, kind: .format(format, isOn: isOn), key: key)
    }

    static func items(_ look: TextLook) -> [TextFormatMenu] {
        [font(look), size(look),
         TextFormatMenu(title: loc("Style"), kind: .section(letters(look))),
         color(look), TextFormatMenu(title: loc("Alignment"), symbol: look.style.align.symbol, kind: .menu(alignment(look))),
         TextFormatMenu(title: loc("Line Spacing"), symbol: "arrow.up.and.down.text.horizontal", kind: .menu(spacing(look))),
         TextFormatMenu(title: loc("List"), symbol: "list.bullet", kind: .menu(lists(look)))]
    }

    static func font(_ look: TextLook) -> TextFormatMenu {
        func items(_ fonts: [AppFont]) -> [TextFormatMenu] { fonts.map { item($0.name, does: .font($0), isOn: look.style.font == $0) } }
        return TextFormatMenu(title: loc("Font"), symbol: "textformat", kind: .menu(
            [TextFormatMenu(title: loc("System"), kind: .section(items(AppFont.designs))),
             TextFormatMenu(title: loc("Suggested"), kind: .section(items(AppFont.suggested))),
             TextFormatMenu(title: loc("More Fonts"), kind: .menu(items(AppFont.others)))]))
    }

    static func size(_ look: TextLook) -> TextFormatMenu {
        TextFormatMenu(title: loc("Size"), symbol: "textformat.size", kind: .menu(
            [TextFormatMenu(title: loc("Step"), kind: .section([item(loc("Bigger"), "plus", does: .bigger, key: KeyboardShortcut(".", modifiers: [.command, .shift])),
                                                           item(loc("Smaller"), "minus", does: .smaller, key: KeyboardShortcut(",", modifiers: [.command, .shift]))])),
             TextFormatMenu(title: loc("Points"), kind: .section(sizes(look)))]))
    }

    static func sizes(_ look: TextLook) -> [TextFormatMenu] { TextFormat.sizes.map { item(label($0), does: .size($0), isOn: look.style.size == $0) } }

    static func label(_ size: CGFloat) -> String { Double(size).formatted(.number.precision(.fractionLength(0...1)).grouping(.never)) }

    static func letters(_ look: TextLook) -> [TextFormatMenu] {
        [item(loc("Bold"), "bold", does: .bold, isOn: look.style.bold, key: KeyboardShortcut("b")),
         item(loc("Italic"), "italic", does: .italic, isOn: look.style.italic, key: KeyboardShortcut("i")),
         item(loc("Underline"), "underline", does: .underline, isOn: look.style.underline, key: KeyboardShortcut("u")),
         item(loc("Strikethrough"), "strikethrough", does: .strike, isOn: look.style.strike, key: KeyboardShortcut("x", modifiers: [.command, .shift]))]
    }

    static func color(_ look: TextLook) -> TextFormatMenu {
        TextFormatMenu(title: loc("Color"), symbol: "paintpalette", kind: .menu(palette.map { item($0.name, color: $0.rgba, does: .color($0.rgba), isOn: look.style.color == $0.rgba) }))
    }

    static let palette: [(name: String, rgba: UInt32)] = [
        (loc("Black"), 0x1C1C1EFF), (loc("Gray"), 0x8E8E93FF), (loc("Blue"), 0x1E4FD8FF), (loc("Red"), 0xD2281EFF), (loc("Orange"), 0xE8710AFF),
        (loc("Green"), 0x1E8C3AFF), (loc("Teal"), 0x0F8B8DFF), (loc("Purple"), 0x8E44ADFF), (loc("Pink"), 0xD6336CFF), (loc("Brown"), 0x8B5A2BFF),
    ]

    static func alignment(_ look: TextLook) -> [TextFormatMenu] {
        TextBoxAlign.allCases.map { item($0.title, $0.symbol, does: .align($0), isOn: look.style.align == $0) }
    }

    static func spacing(_ look: TextLook) -> [TextFormatMenu] {
        TextFormat.spacings.map { v in
            item(v == 1 ? loc("Single") : v == 2 ? loc("Double") : Double(v).formatted(.number.precision(.fractionLength(0...2))), does: .spacing(v), isOn: abs(look.style.spacing - v) < 0.005)
        }
    }

    static func lists(_ look: TextLook) -> [TextFormatMenu] {
        [item(loc("None"), "text.justify.left", does: .list(nil), isOn: look.list == nil)]
            + TextList.allCases.map { item($0.title, $0.symbol, does: .list($0), isOn: look.list == $0) }
    }

    // MARK: - UIKit

    @MainActor func element(_ run: @escaping (TextFormat) -> Void) -> UIMenuElement {
        let image = color.map(Self.circle) ?? symbol.flatMap { UIImage(systemName: $0) }
        switch kind {
        case .format(let format, let isOn): return UIAction(title: title, image: image, state: isOn ? .on : .off) { _ in run(format) }
        case .menu(let items): return UIMenu(title: title, image: image, children: items.map { $0.element(run) })
        case .section(let items):
            let menu = UIMenu(options: .displayInline, children: items.map { $0.element(run) })
            // Bold, italic… side by side.
            if items.count <= 4, items.allSatisfy({ $0.symbol != nil }) { menu.preferredElementSize = .small }
            return menu
        }
    }

    static func circle(_ rgba: UInt32) -> UIImage {
        UIGraphicsImageRenderer(size: CGSize(width: 18, height: 18)).image { _ in
            UIColor(cgColor: PdfAssets.cgColor(rgba)).setFill()
            UIBezierPath(ovalIn: CGRect(x: 1, y: 1, width: 16, height: 16)).fill()
        }.withRenderingMode(.alwaysOriginal)
    }
}

/// The same as SwiftUI menu items.
struct TextFormatItems: View {
    var items: [TextFormatMenu]
    /// In the menu bar.
    var hasKeys = false
    var run: (TextFormat) -> Void

    var body: some View {
        ForEach(items) { item in
            switch item.kind {
            case .format(let format, let isOn):
                Toggle(isOn: Binding(get: { isOn }, set: { _ in run(format) })) { label(item) }
                    .keyboardShortcut(hasKeys ? item.key : nil)
            case .menu(let items):
                Menu { AnyView(TextFormatItems(items: items, hasKeys: hasKeys, run: run)) } label: { label(item) }
            case .section(let items):
                Section { AnyView(TextFormatItems(items: items, hasKeys: hasKeys, run: run)) }
            }
        }
    }

    @ViewBuilder
    private func label(_ item: TextFormatMenu) -> some View {
        if let rgba = item.color {
            Label { Text(item.title) } icon: { Image(uiImage: TextFormatMenu.circle(rgba)) }
        } else if let symbol = item.symbol {
            Label(item.title, systemImage: symbol)
        } else {
            Text(item.title)
        }
    }
}

/// Options of the text tool in the bar: they change the text being written or
/// selected, else what is written next.
struct TextOptions: View {
    @ObservedObject var tools: ToolState
    /// The keyboard goes back to the text.
    var onClose: () -> Void

    @State private var choosingFont = false
    @State private var choosingColor = false

    private var look: TextLook { tools.shownLook }

    static let width: CGFloat = 460

    var body: some View {
        HStack(spacing: 0) {
            fontButton
            divider
            step("minus", loc("Smaller"), .smaller)
            Menu {
                TextFormatItems(items: TextFormatMenu.sizes(look), run: tools.format)
            } label: {
                Text(TextFormatMenu.label(look.style.size))
                    .font(.system(size: 16).monospacedDigit())
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .frame(width: 34, height: BarMetrics.row)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Size")
            .accessibilityValue(TextFormatMenu.label(look.style.size))
            step("plus", loc("Bigger"), .bigger)
            divider
            ForEach(TextFormatMenu.letters(look)) { item in
                if case .format(let format, let isOn) = item.kind { toggle(item.title, item.symbol ?? "", isOn) { tools.format(format) } }
            }
            divider
            colorButton
            Menu {
                Section("Alignment") { TextFormatItems(items: TextFormatMenu.alignment(look), run: tools.format) }
                Section("Line Spacing") { TextFormatItems(items: TextFormatMenu.spacing(look), run: tools.format) }
            } label: { icon(look.style.align.symbol) }
                .accessibilityLabel("Alignment and Line Spacing")
            Menu {
                TextFormatItems(items: TextFormatMenu.lists(look), run: tools.format)
            } label: { icon(look.list?.symbol ?? "list.bullet", isOn: look.list != nil) }
                .accessibilityLabel("List")
                // Of the text, not of the tool.
                .disabled(tools.textLook == nil)
                .opacity(tools.textLook == nil ? 0.35 : 1)
        }
        .frame(width: Self.width)
    }

    private var divider: some View { Divider().padding(.horizontal, 5).frame(height: 24) }

    private func icon(_ symbol: String, isOn: Bool = false) -> some View {
        Image(systemName: symbol)
            .font(.system(size: 16, weight: isOn ? .semibold : .regular))
            .frame(width: 29, height: 30)
            .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(.primary.opacity(isOn ? 0.16 : 0)))
            .frame(width: 32, height: BarMetrics.row)
            .contentShape(Rectangle())
    }

    private func toggle(_ title: String, _ symbol: String, _ isOn: Bool, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { icon(symbol, isOn: isOn) }
            .accessibilityLabel(title)
            .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func step(_ symbol: String, _ title: String, _ format: TextFormat) -> some View {
        Button { tools.format(format) } label: { icon(symbol) }
            .buttonRepeatBehavior(.enabled)
            .accessibilityLabel(title)
    }

    private var fontButton: some View {
        Button { choosingFont = true } label: {
            HStack(spacing: 3) {
                Text(look.style.font.name)
                    .font(Font(look.style.font.font(size: 15, weight: .regular)))
                    .lineLimit(1)
                Image(systemName: "chevron.down").font(.system(size: 9, weight: .semibold)).opacity(0.6)
            }
            .frame(width: 104, height: BarMetrics.row)
            .contentShape(Rectangle())
        }
        .popover(isPresented: $choosingFont) {
            NavigationStack {
                FontChooser(title: loc("Font"), selection: Binding(get: { look.style.font }, set: { tools.format(.font($0)) }))
            }
            .frame(minWidth: isPhone ? nil : 320, idealWidth: 320, minHeight: isPhone ? nil : 460, idealHeight: 460)
            .onDisappear(perform: onClose)
        }
        .accessibilityLabel("Font")
        .accessibilityValue(look.style.font.name)
        // Debug: `-showFonts YES` opens the list.
        #if DEBUG
        .onAppear { if UserDefaults.standard.bool(forKey: "showFonts") { choosingFont = true } }
        #endif
    }

    private var colorButton: some View {
        Button { choosingColor = true } label: {
            VStack(spacing: 2) {
                Text("A").font(.system(size: 15, weight: .semibold))
                Capsule().fill(Color(rgba: look.style.color | 0xFF))
                    .overlay(Capsule().stroke(.primary.opacity(0.4), lineWidth: 0.5))
                    .frame(width: 18, height: 4)
            }
            .frame(width: 32, height: BarMetrics.row)
            .contentShape(Rectangle())
        }
        .popover(isPresented: $choosingColor) {
            TextColors(tools: tools)
                .presentationCompactAdaptation(.popover)
                .onDisappear(perform: onClose)
        }
        .accessibilityLabel("Text Color")
        // Debug: `-showColors YES` opens them.
        #if DEBUG
        .onAppear { if UserDefaults.standard.bool(forKey: "showColors") { choosingColor = true } }
        #endif
    }
}

/// The usual colors, and any other.
private struct TextColors: View {
    @ObservedObject var tools: ToolState
    @State private var other = false

    var body: some View {
        if other {
            SwatchColorPicker(initial: tools.shownLook.style.color) { tools.format(.color($0)) }
                .popoverSize(width: 340, height: 520)
        } else {
            VStack(spacing: 14) {
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(36), spacing: 8), count: 5), spacing: 8) {
                    ForEach(TextFormatMenu.palette, id: \.rgba) { name, rgba in
                        Button { tools.format(.color(rgba)) } label: {
                            Circle()
                                .fill(Color(rgba: rgba))
                                .frame(width: 26, height: 26)
                                .padding(3)
                                .overlay(Circle().strokeBorder(.primary, lineWidth: tools.shownLook.style.color == rgba ? 2 : 0))
                                .frame(width: 36, height: 36)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(name)
                        .accessibilityAddTraits(tools.shownLook.style.color == rgba ? .isSelected : [])
                    }
                }
                Button("Other Color…") { other = true }.tint(.accentColor)
            }
            .padding(16)
            .frame(width: 250)
        }
    }
}
