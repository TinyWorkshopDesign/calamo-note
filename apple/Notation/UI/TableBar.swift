import SwiftUI

/// What the app says about functions and errors.
enum TableHelp {
    /// Of a function, by its English name.
    static func about(_ function: String) -> String {
        switch function {
        case "SUM": return loc("Adds numbers")
        case "AVERAGE": return loc("Average of numbers")
        case "MIN": return loc("The smallest number")
        case "MAX": return loc("The largest number")
        case "COUNT": return loc("How many numbers there are")
        case "IF": return loc("One value or another, by a condition")
        case "ROUND": return loc("Rounds to some decimals")
        case "SUMIF": return loc("Adds the numbers that meet a condition")
        case "COUNTIF": return loc("How many cells meet a condition")
        case "SQRT": return loc("Square root")
        case "ABS": return loc("Without the sign")
        case "PI": return loc("3.14159…")
        case "SIN": return loc("Sine of an angle in degrees")
        case "COS": return loc("Cosine of an angle in degrees")
        case "TAN": return loc("Tangent of an angle in degrees")
        default: return ""
        }
    }

    static func explain(_ look: CellLook) -> String {
        let name = look.cause?.name ?? ""
        switch look.error {
        case .division where look.cause?.why == .empty: return loc("\(name) is empty, so it counts as zero. The rest of the table goes on calculating.")
        case .division where look.cause?.why == .zero: return loc("\(name) is zero. The rest of the table goes on calculating.")
        case .value where look.cause?.why == .text: return loc("\(name) has text where a number is needed.")
        case .some where look.cause?.why == .error: return loc("The error comes from \(name).")
        case .division: return loc("The formula divides by zero. The rest of the table goes on calculating.")
        case .value: return loc("There is text where a number is needed.")
        case .reference: return loc("A table or a cell it uses was deleted. Undo brings it back.")
        case .name: return loc("There is no function or table with this name.")
        case .cycle: return loc("The formula depends on its own result.")
        case .number: return loc("There is no such number, or it is too large.")
        case .syntax: return loc("Something is missing or out of place in the formula.")
        case nil: return ""
        }
    }
}

extension Core {
    static func errorTitle(_ e: TableError) -> String {
        switch e {
        case .syntax: return loc("Incomplete Formula")
        case .name: return loc("Unknown Name")
        case .reference: return loc("Missing Cell")
        case .value: return loc("Not a Number")
        case .division: return loc("Division by Zero")
        case .number: return loc("Impossible Number")
        case .cycle: return loc("Circular Formula")
        }
    }

    /// As a cell shows a missing one.
    static var missingCell: String { Bundle.main.preferredLocalizations.first?.hasPrefix("it") == true ? "#RIF!" : "#REF!" }
}

/// The field of the bar, which shares what is written with the cell on the page.
private struct FormulaField: UIViewRepresentable {
    let tables: TableEditor
    var ink: UInt32
    var accent: UInt32
    var size: CGFloat

    func makeUIView(context: Context) -> CellField {
        let field = CellField(tables, inBar: true)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.accessibilityLabel = loc("Formula or value")
        tables.barField = field
        return field
    }

    func updateUIView(_ field: CellField, context: Context) {
        field.ink = ink
        field.tintColor = UIColor(rgb: accent)
        field.textFont = .monospacedDigitSystemFont(ofSize: size, weight: .regular)
    }

    /// One line, as wide as there is.
    func sizeThatFits(_ proposal: ProposedViewSize, uiView: CellField, context: Context) -> CGSize? {
        CGSize(width: proposal.width.map { $0.isFinite ? $0 : 200 } ?? 120, height: max(38, uiView.textFont.lineHeight + 12))
    }

    static func dismantleUIView(_ field: CellField, coordinator: ()) {
        if field.isFirstResponder { field.resignFirstResponder() }
    }
}

/// What moves the table, when this fills the screen and there is no place beside it.
private struct BarHandle: UIViewRepresentable {
    let canvas: CanvasView
    let name: String
    var colors: (accent: UInt32, paper: UInt32, line: UInt32)

    func makeUIView(context: Context) -> TableHandle { TableHandle(canvas) }
    func updateUIView(_ handle: TableHandle, context: Context) {
        handle.colors = colors
        handle.accessibilityValue = name
    }
    func sizeThatFits(_ proposal: ProposedViewSize, uiView: TableHandle, context: Context) -> CGSize? { CGSize(width: TableHandle.side, height: TableHandle.side) }
}

/// The cell in use: its name, what is written in it and what it gives.
struct TableBar: View {
    @ObservedObject var tables: TableEditor
    @Environment(\.palette) private var palette
    @Environment(\.verticalSizeClass) private var heightClass
    @Environment(\.horizontalSizeClass) private var widthClass
    @ScaledMetric(relativeTo: .body) private var textSize = 17
    /// An iPhone, or a narrow window.
    private var isNarrow: Bool { isPhone || widthClass == .compact }

    /// Room it takes from the page, with the space around it.
    static let height: CGFloat = 62
    /// On the keyboard of the app.
    static let joinedHeight: CGFloat = 57
    /// Under the bar where it floats over the page.
    static let gap: CGFloat = 8

    private var isJoined: Bool { tables.isJoined }
    private var colors: PadColors { PadColors(palette) }
    private var hasHint: Bool { tables.canPick && !isJoined || tables.isAway }
    private var hasFunctions: Bool { tables.isTyping && (tables.isFormula || tables.draft.isEmpty) && !(isPhone && heightClass == .compact) && !tables.isAway && !isJoined }

    var body: some View {
        VStack(spacing: 8) {
            if hasFunctions, !isPhone { functions }
            VStack(spacing: 0) {
                line
                if hasHint { hint }
            }
            .modifier(TableBarSurface(isJoined: isJoined, colors: colors))
        }
        .buttonStyle(.plain)
        .foregroundStyle(.theme(\.ink))
        .frame(maxWidth: isJoined ? .infinity : 720)
        .onChange(of: palette, initial: true) { tables.padColors = colors }
        .animation(.snappy(duration: 0.2), value: hasHint)
        .animation(.snappy(duration: 0.2), value: hasFunctions)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Table")
    }

    private var line: some View {
        HStack(spacing: 10) {
            if tables.hasHandleInBar, !tables.isAway, let canvas = tables.canvas {
                BarHandle(canvas: canvas, name: tables.table?.name ?? "", colors: (palette.accent, palette.background, palette.line))
                    .padding(.vertical, -3)
                    .padding(.leading, -8)
            }
            Text(verbatim: tables.isWhole ? tables.table?.name ?? "" : isNarrow && !tables.isAway ? tables.address : "\(tables.table?.name ?? "") · \(tables.address)")
                .appFont(isJoined && !isNarrow ? .body : .footnote, weight: isJoined && !isNarrow ? .regular : .semibold, digits: true)
                .foregroundStyle(.theme(\.secondary))
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: isNarrow ? 110 : 200)
                .fixedSize(horizontal: true, vertical: false)
                .accessibilityLabel(loc("Cell \(tables.address) of \(tables.table?.name ?? "")"))
            if tables.isWhole { whole } else {
            FormulaField(tables: tables, ink: palette.ink, accent: palette.accent, size: min(isJoined ? textSize * 20 / 17 : textSize, 26))
                .padding(.horizontal, isJoined && !isPhone ? 14 : 10)
                .frame(minHeight: 38)
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(isJoined ? Color(rgb: colors.well) : Color(rgb: palette.background)))
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(tables.isTyping ? .theme(\.accent) : .theme(\.line), lineWidth: tables.isTyping ? 1.8 : 1))
            }
            if tables.isByHand {
                Label("Write by Hand", systemImage: "pencil.and.scribble")
                    .appFont(.footnote, weight: .semibold)
                    .foregroundStyle(.theme(\.accent))
                    .lineLimit(1)
                    .fixedSize()
            } else if !tables.isWhole {
                result
            }
            if !isMac, !tables.isWhole {
                let isUp = tables.isTyping && tables.areKeysUp
                Button { tables.toggleKeys() } label: {
                    Image(systemName: isUp ? "keyboard.chevron.compact.down" : "keyboard").font(.system(size: isJoined && !isPhone ? 21 : 17, weight: .medium)).foregroundStyle(.theme(\.accent))
                        .frame(width: isPhone ? 32 : 38, height: 38).contentShape(Rectangle())
                }
                .accessibilityLabel(isUp ? "Hide Keyboard" : "Show Keyboard")
                .accessibilityIdentifier("table.keyboard")
            }
            if !isPhone {
                Button { tables.cancel() } label: {
                    Image(systemName: "xmark").font(.system(size: 16, weight: .medium)).frame(width: 34, height: 38).contentShape(Rectangle())
                }
                .accessibilityLabel(tables.isChanged ? "Cancel" : "Close")
                .accessibilityIdentifier("table.cancel")
            }
            Button { tables.done() } label: {
                Image(systemName: "checkmark")
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundStyle(.theme(\.onAccent))
                    .frame(width: 38, height: 38)
                    .background(Circle().fill(.theme(\.accent)))
                    .contentShape(Circle())
            }
            .accessibilityLabel("Done")
            .accessibilityIdentifier("table.done")
        }
        .padding(.leading, isJoined && isPhone ? 10 : 14)
        .padding(.trailing, isJoined && !isPhone ? 14 : 8)
        .padding(.top, isJoined ? 11 : 7)
        .padding(.bottom, isJoined ? 2 : 7)
        .frame(height: isJoined ? Self.joinedHeight : nil)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("table.bar")
    }

    /// Instead of a cell, how large the table is.
    private var whole: some View {
        Text(verbatim: loc("\(tables.table?.rows.count ?? 0) rows") + ", " + loc("\(tables.table?.columns.count ?? 0) columns"))
            .appFont(.subheadline)
            .foregroundStyle(.theme(\.secondary))
            .lineLimit(1)
            .frame(maxWidth: .infinity, minHeight: 38, alignment: .leading)
            .accessibilityIdentifier("table.whole")
    }

    /// What the formula gives, while it is written.
    @ViewBuilder
    private var result: some View {
        if tables.isFormula, let look = tables.look {
            let isError = look.error != nil, isPartial = !tables.isFresh && look.error == .syntax
            Text(verbatim: isPartial ? "…" : look.result)
                .appFont(isJoined && !isNarrow ? .body : .subheadline, weight: .bold, digits: true)
                .foregroundStyle(isPartial ? AnyShapeStyle(.theme(\.secondary)) : isError ? AnyShapeStyle(Color.red) : AnyShapeStyle(.theme(\.accent)))
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .frame(maxWidth: isPhone ? 96 : 160)
                .fixedSize(horizontal: true, vertical: false)
                .accessibilityLabel("Result")
                .accessibilityValue(isPartial ? loc("Incomplete Formula") : look.error.map(Core.errorTitle) ?? look.result)
                .accessibilityIdentifier("table.result")
        }
    }

    private var hint: some View {
        HStack(spacing: 8) {
            if !isPhone { Image(systemName: isMac ? "cursorarrow" : "hand.tap").font(.system(size: 13)).accessibilityHidden(true) }
            Text(isPhone ? loc("Tap a cell on any page") : loc("Tap a cell, or drag over several, on any page."))
                .appFont(.footnote)
                .lineLimit(2)
            Spacer(minLength: 0)
            if tables.isAway {
                Button { tables.goHome() } label: {
                    Text("Back to Page \(tables.homePage + 1)").appFont(.footnote, weight: .bold).foregroundStyle(.theme(\.accent))
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                }
                .fixedSize()
                .accessibilityIdentifier("table.home")
            }
        }
        .foregroundStyle(.theme(\.secondary))
        .padding(.horizontal, 16)
        .padding(.bottom, 9)
    }

    private static let usual = ["SUM", "AVERAGE", "SUMIF", "IF", "ROUND"]

    private var functions: some View {
        let known = Core.functions
        return HStack(spacing: 0) {
            ForEach(Self.usual.compactMap { name in known.first { $0.english == name } }, id: \.english) { f in
                Button { tables.insertFunction(f.english) } label: {
                    Text(verbatim: f.name).appFont(.footnote, weight: .bold).padding(.horizontal, 12).frame(minHeight: 40).contentShape(Rectangle())
                }
                .help(TableHelp.about(f.english))
                .accessibilityHint(TableHelp.about(f.english))
            }
            Menu {
                ForEach(known, id: \.english) { f in
                    Button { tables.insertFunction(f.english) } label: {
                        Text(verbatim: f.name)
                        Text(TableHelp.about(f.english))
                    }
                }
            } label: {
                Text("More…").appFont(.footnote, weight: .bold).padding(.horizontal, 12).frame(minHeight: 40).contentShape(Rectangle())
            }
            .accessibilityLabel("Functions")
        }
        .fixedSize()
        .padding(.horizontal, 6)
        .barSurface(RoundedRectangle(cornerRadius: 14, style: .continuous))
    }
}

/// A card over the page, or the top of the keyboard of the app, in its color.
private struct TableBarSurface: ViewModifier {
    var isJoined: Bool
    var colors: PadColors

    func body(content: Content) -> some View {
        // One tree for both: another one would make the field again, and the keyboard would go.
        content
            .background {
                if isJoined {
                    // Also behind the round corners of the keyboard.
                    Rectangle().fill(Color(rgb: colors.panel)).padding(.bottom, -60)
                        .overlay(alignment: .top) { Rectangle().fill(Color(rgb: colors.line)).frame(height: 1) }
                        // As wide as the keys, also beside a strip of the system.
                        .ignoresSafeArea(.container, edges: .horizontal)
                        .onTapGesture {}
                        .accessibilityHidden(true)
                } else {
                    Color.clear.barSurface(RoundedRectangle(cornerRadius: 18, style: .continuous))
                }
            }
    }
}

/// Formats of the cells in use, and rows and columns; without a table, a new one.
struct TableOptions: View {
    @ObservedObject var tables: TableEditor
    @State private var sizing = false

    var body: some View {
        HStack(spacing: 0) {
            if tables.isOpen { cells } else { new }
        }
        .frame(width: TextOptions.width)
    }

    private var new: some View {
        HStack(spacing: 12) {
            Button { sizing = true } label: {
                Label("New Table", systemImage: "plus").appFont(.subheadline, weight: .semibold).padding(.horizontal, 10).frame(height: BarMetrics.row).contentShape(Rectangle())
            }
            .foregroundStyle(.theme(\.accent))
            .popover(isPresented: $sizing) {
                TableSizeGrid(preview: { tables.canvas?.previewTable(rows: $0, columns: $1) }) { rows, columns in
                    sizing = false
                    tables.canvas?.addTable(rows: rows, columns: columns)
                }
                .padding(16)
                .presentationCompactAdaptation(.popover)
                .onDisappear { tables.canvas?.previewTable(rows: 0, columns: 0) }
            }
            Text(isPhone ? loc("or tap a cell to write in it") : loc("or drag on the page. Tap a cell to write in it.")).appFont(.footnote).foregroundStyle(.theme(\.secondary)).lineLimit(1).minimumScaleFactor(0.8)
            Spacer(minLength: 0)
        }
    }

    private var style: CellStyle { tables.style }
    private var format: CellStyle.Format { style.format == .auto ? tables.look?.shown ?? .auto : style.format }

    @ViewBuilder
    private var cells: some View {
        button("123", loc("Number"), isOn: format == .number) { tables.toggle(.number) }
        button("€", loc("Euro"), isOn: format == .currency) { tables.toggle(.currency) }
        button("%", loc("Percentage"), isOn: format == .percent) { tables.toggle(.percent) }
        symbol("calendar", loc("Date"), isOn: format == .date) { tables.toggle(.date) }
        button("Abc", loc("Text"), isOn: format == .text) { tables.toggle(.text) }
        divider
        Menu {
            Picker("Decimals", selection: Binding(get: { style.decimals ?? -1 }, set: { n in tables.format { $0.decimals = n < 0 ? nil : n } })) {
                Text("Automatic").tag(-1)
                ForEach(0..<7, id: \.self) { n in Text(verbatim: sample(n)).tag(n) }
            }
        } label: {
            Text(verbatim: Core.decimalSeparator + "00").font(.system(size: 15, weight: .semibold)).frame(width: 38, height: BarMetrics.row).contentShape(Rectangle())
        }
        .accessibilityLabel("Decimals")
        symbol("bold", loc("Bold"), isOn: style.bold) { tables.format { [on = style.bold] in $0.bold = !on } }
        Menu {
            Picker("Alignment", selection: Binding(get: { style.align }, set: { a in tables.format { $0.align = a } })) {
                Label("Automatic", systemImage: "text.justify").tag(TextBoxAlign?.none)
                ForEach([TextBoxAlign.left, .center, .right], id: \.self) { a in Label(name(a), systemImage: a.symbol).tag(TextBoxAlign?.some(a)) }
            }
        } label: { icon((style.align ?? .right).symbol, isOn: style.align != nil) }
            .accessibilityLabel("Alignment")
        divider
        add(loc("Add Row Below"), columns: false)
        add(loc("Add Column After"), columns: true)
        Menu { more } label: { icon("ellipsis") }
            .accessibilityLabel("More")
            .accessibilityIdentifier("table.more")
    }

    private func sample(_ n: Int) -> String { n == 0 ? "0" : "0" + Core.decimalSeparator + String(repeating: "0", count: n) }

    private func name(_ a: TextBoxAlign) -> String {
        switch a {
        case .left: return loc("Left")
        case .center: return loc("Center")
        case .right: return loc("Right")
        }
    }

    @ViewBuilder
    private var more: some View {
        if let t = tables.table, let area = tables.area {
            Section {
                Button { tables.insertLine(columns: false, after: false) } label: { Label("Add Row Above", systemImage: "arrow.up.to.line") }
                Button { tables.insertLine(columns: true, after: false) } label: { Label("Add Column Before", systemImage: "arrow.left.to.line") }
                Button { tables.fill() } label: { Label("Fill with First Cell", systemImage: "arrow.down.to.line") }.disabled(area.count < 2)
            }
            Section {
                Toggle(isOn: Binding(get: { t.headerRows > 0 }, set: { _ in tables.toggleHeaders(columns: false) })) { Label("Header Row", systemImage: "rectangle.topthird.inset.filled") }
                Toggle(isOn: Binding(get: { t.headerColumns > 0 }, set: { _ in tables.toggleHeaders(columns: true) })) { Label("Header Column", systemImage: "rectangle.leftthird.inset.filled") }
                if area.rows.lowerBound >= t.headerRows {
                    Toggle(isOn: Binding(get: { t.rows[area.rows.lowerBound].role == .footer }, set: { _ in tables.toggleTotals() })) { Label("Totals from Here Down", systemImage: "sum") }
                }
            }
            Section {
                Button { tables.canvas?.askTableName(t) } label: { Label("Rename Table…", systemImage: "character.cursor.ibeam") }
            }
            Section {
                Button(role: .destructive) { tables.removeLines(columns: false) } label: { Label(area.rows.count > 1 ? loc("Delete \(area.rows.count) Rows") : loc("Delete Row"), systemImage: "trash") }
                Button(role: .destructive) { tables.removeLines(columns: true) } label: { Label(area.columns.count > 1 ? loc("Delete \(area.columns.count) Columns") : loc("Delete Column"), systemImage: "trash") }
                Button(role: .destructive) { tables.canvas?.askToDeleteTables([t.id]) } label: { Label("Delete Table", systemImage: "trash") }
            }
        }
    }

    private var divider: some View { Divider().padding(.horizontal, 5).frame(height: 24) }

    private func chip(_ isOn: Bool) -> some View {
        RoundedRectangle(cornerRadius: 9, style: .continuous).fill(isOn ? AnyShapeStyle(.theme(\.selection)) : AnyShapeStyle(.clear))
    }

    private func icon(_ symbol: String, isOn: Bool = false) -> some View {
        Image(systemName: symbol)
            .font(.system(size: 16, weight: isOn ? .bold : .medium))
            .foregroundStyle(isOn ? .theme(\.accent) : .theme(\.ink))
            .frame(width: 34, height: 32)
            .background(chip(isOn))
            .frame(width: 36, height: BarMetrics.row)
            .contentShape(Rectangle())
    }

    private func symbol(_ symbol: String, _ title: String, isOn: Bool = false, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { icon(symbol, isOn: isOn) }
            .help(title)
            .accessibilityLabel(title)
            .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func add(_ title: String, columns: Bool) -> some View {
        Button { tables.insertLine(columns: columns, after: true) } label: {
            AddLineIcon(columns: columns)
                .stroke(.theme(\.ink), style: StrokeStyle(lineWidth: 1.8, lineCap: .round, lineJoin: .round))
                .frame(width: 19, height: 19)
                .frame(width: 36, height: BarMetrics.row)
                .contentShape(Rectangle())
        }
        .help(title)
        .accessibilityLabel(title)
    }

    private func button(_ text: String, _ title: String, isOn: Bool, _ run: @escaping () -> Void) -> some View {
        Button(action: run) {
            Text(verbatim: text)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(isOn ? .theme(\.accent) : .theme(\.ink))
                .padding(.horizontal, 6)
                .frame(minWidth: 34, minHeight: 32)
                .background(chip(isOn))
                .frame(height: BarMetrics.row)
                .contentShape(Rectangle())
        }
        .fixedSize()
        .help(title)
        .accessibilityLabel(title)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// A line of a table, and a plus after it.
private struct AddLineIcon: Shape {
    var columns: Bool

    func path(in r: CGRect) -> Path {
        var p = Path(roundedRect: CGRect(x: 0, y: 0.04, width: 1, height: 0.4), cornerRadius: 0.1)
        p.move(to: CGPoint(x: 0.5, y: 0.64))
        p.addLine(to: CGPoint(x: 0.5, y: 1))
        p.move(to: CGPoint(x: 0.32, y: 0.82))
        p.addLine(to: CGPoint(x: 0.68, y: 0.82))
        let turned = columns ? p.applying(CGAffineTransform(a: 0, b: 1, c: 1, d: 0, tx: 0, ty: 0)) : p
        return turned.applying(CGAffineTransform(a: r.width, b: 0, c: 0, d: r.height, tx: r.minX, ty: r.minY))
    }
}

/// Rows and columns of a new table, chosen by dragging over them. The page shows where it would go.
struct TableSizeGrid: View {
    var preview: (_ rows: Int, _ columns: Int) -> Void = { _, _ in }
    var choose: (_ rows: Int, _ columns: Int) -> Void

    static let (rows, columns) = (6, 8)
    private static let cell = CGSize(width: 26, height: 22), gap: CGFloat = 4
    @State private var size = (rows: 4, columns: 4)

    private var width: CGFloat { CGFloat(Self.columns) * (Self.cell.width + Self.gap) - Self.gap }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(spacing: Self.gap) {
                ForEach(0..<Self.rows, id: \.self) { r in
                    HStack(spacing: Self.gap) {
                        ForEach(0..<Self.columns, id: \.self) { c in
                            let isIn = r < size.rows && c < size.columns
                            RoundedRectangle(cornerRadius: 5, style: .continuous)
                                .fill(isIn ? .theme(\.selection) : .theme(\.background))
                                .overlay(RoundedRectangle(cornerRadius: 5, style: .continuous).strokeBorder(isIn ? .theme(\.accent) : .theme(\.line), lineWidth: isIn ? 1.2 : 1))
                                .frame(width: Self.cell.width, height: Self.cell.height)
                        }
                    }
                }
            }
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0).onChanged { set($0.location) }.onEnded {
                set($0.location)
                choose(size.rows, size.columns)
            })
            .onContinuousHover { if case .active(let p) = $0 { set(p) } }
            HStack {
                Text(loc("\(size.columns) columns") + " × " + loc("\(size.rows) rows")).appFont(.footnote, weight: .bold, digits: true)
                Spacer(minLength: 8)
                Text("drag").appFont(.caption1).foregroundStyle(.theme(\.secondary))
            }
            .frame(width: width)
        }
        .foregroundStyle(.theme(\.ink))
        .onAppear { preview(size.rows, size.columns) }
        .accessibilityRepresentation {
            VStack {
                Stepper("\(size.columns) columns", value: $size.columns, in: 1...20)
                Stepper("\(size.rows) rows", value: $size.rows, in: 1...100)
                Button("Insert Table") { choose(size.rows, size.columns) }.accessibilityIdentifier("table.insert")
            }
        }
    }

    private func set(_ p: CGPoint) {
        let now = (rows: min(max(Int(p.y / (Self.cell.height + Self.gap)) + 1, 1), Self.rows), columns: min(max(Int(p.x / (Self.cell.width + Self.gap)) + 1, 1), Self.columns))
        guard now != size else { return }
        size = now
        preview(now.rows, now.columns)
    }
}

/// What the plus adds to the notebook.
struct InsertList: View {
    struct Item: Identifiable {
        var title: String
        var symbol: String
        var run: () -> Void
        var id: String { title }
    }

    var preview: (_ rows: Int, _ columns: Int) -> Void
    var items: [Item]
    var insert: (_ rows: Int, _ columns: Int) -> Void
    /// Closes the list, then does it.
    var choose: (@escaping () -> Void) -> Void

    var body: some View {
        ViewThatFits(in: .vertical) {
            list
            ScrollView { list }
        }
        .background(.theme(\.background))
        .presentationCompactAdaptation(.popover)
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(items) { item in
                Button { choose(item.run) } label: { row(item.title, item.symbol) }
                    .buttonStyle(.plain)
            }
            row(loc("Table"), "tablecells")
                .fontWeight(.semibold)
                .foregroundStyle(.theme(\.accent))
                .background(.theme(\.selection))
                .accessibilityAddTraits(.isHeader)
            TableSizeGrid(preview: preview) { rows, columns in choose { insert(rows, columns) } }
                .padding(.horizontal, 20)
                .padding(.vertical, 14)
        }
        .padding(.vertical, 8)
        .fixedSize(horizontal: true, vertical: false)
        .foregroundStyle(.theme(\.ink))
    }

    private func row(_ title: String, _ symbol: String) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).font(.system(size: 17)).frame(width: 26)
            Text(verbatim: title).appFont(.body)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 18)
        .frame(minHeight: 44)
        .contentShape(Rectangle())
    }
}

/// The same choice from a menu.
struct TableSizeSheet: View {
    var choose: (_ rows: Int, _ columns: Int) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                TableSizeGrid(choose: choose).padding(24).frame(maxWidth: .infinity)
            }
            .background(.theme(\.background))
            .navigationTitle("New Table")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
        .presentationDetents([.medium])
    }
}

/// Beside a cell that has no result: why, and what to do.
struct TableErrorCard: View {
    @ObservedObject var tables: TableEditor
    /// Height covered by the bars.
    var top: CGFloat
    @Environment(\.palette) private var palette

    var body: some View {
        GeometryReader { geo in
            if let f = tables.frame, let look = tables.look, let error = look.error, tables.isFresh, !tables.isTyping, !tables.hidesError {
                let width = min(320, geo.size.width - 24)
                card(look, error)
                    .frame(width: width)
                    .alignmentGuide(.leading) { _ in -min(max(f.minX - 30, 12), geo.size.width - width - 12) }
                    // Under the cell, or above it when there is no room.
                    .alignmentGuide(.top) { d in
                        let below = f.maxY + 8
                        return -(below + d.height < geo.size.height - 150 ? below : max(top + 8, f.minY - 8 - d.height))
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
        }
    }

    private func card(_ look: CellLook, _ error: TableError) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(verbatim: Core.errorTitle(error)).appFont(.headline)
                Spacer(minLength: 0)
                Button { tables.hidesError = true } label: { Image(systemName: "xmark").font(.system(size: 13, weight: .semibold)).frame(width: 30, height: 30).contentShape(Rectangle()) }
                    .accessibilityLabel("Close")
            }
            Text(verbatim: TableHelp.explain(look)).appFont(.subheadline).foregroundStyle(.theme(\.secondary)).fixedSize(horizontal: false, vertical: true)
            Text(formula)
                .font(.system(.body).monospacedDigit())
                .lineLimit(3)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 12)
                .padding(.vertical, 8)
                .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(.theme(\.background)))
            HStack(spacing: 10) {
                if let cause = look.cause, isElsewhere(cause) {
                    action(loc("Go to \(cause.name)"), isMain: true) { go(to: cause) }.accessibilityIdentifier("table.goToCause")
                    action(loc("Edit Formula"), isMain: false) { tables.startTyping() }
                } else {
                    action(loc("Edit Formula"), isMain: true) { tables.startTyping() }
                }
            }
        }
        .padding(16)
        .foregroundStyle(.theme(\.ink))
        .buttonStyle(.plain)
        .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(.theme(\.card)))
        .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(.theme(\.line), lineWidth: 0.5))
        .shadow(color: .black.opacity(0.25), radius: 14, y: 4)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("table.error")
    }

    private var formula: AttributedString {
        let s = NSMutableAttributedString(string: tables.draft)
        var out = AttributedString(tables.draft)
        for (r, color) in tables.references(on: palette.ink) where NSMaxRange(r) <= s.length {
            guard let range = Range(r, in: tables.draft), let from = AttributedString.Index(range.lowerBound, within: out), let to = AttributedString.Index(range.upperBound, within: out) else { continue }
            out[from..<to].foregroundColor = Color(rgb: color)
            out[from..<to].inlinePresentationIntent = .stronglyEmphasized
        }
        return out
    }

    private func isElsewhere(_ cause: CellLook.Cause) -> Bool {
        tables.canvas?.table(cause.table)?.place(TableCellID(row: cause.row, column: cause.column)) != nil
            && (cause.table != tables.table?.id || TableCellID(row: cause.row, column: cause.column) != tables.cell)
    }

    private func go(to cause: CellLook.Cause) {
        let cell = TableCellID(row: cause.row, column: cause.column)
        guard let canvas = tables.canvas, let table = canvas.table(cause.table), let place = table.place(cell) else { return }
        tables.open(table, at: place)
        canvas.revealCell(table.id, cell)
    }

    private func action(_ title: String, isMain: Bool, _ run: @escaping () -> Void) -> some View {
        Button(action: run) {
            Text(verbatim: title)
                .appFont(.subheadline, weight: .semibold)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
                .foregroundStyle(isMain ? .theme(\.onAccent) : .theme(\.accent))
                .frame(maxWidth: .infinity, minHeight: 40)
                .background(RoundedRectangle(cornerRadius: 11, style: .continuous).fill(isMain ? .theme(\.accent) : .theme(\.selection)))
                .contentShape(Rectangle())
        }
    }
}
