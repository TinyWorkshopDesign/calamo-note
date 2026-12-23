import SwiftUI
import UIKit

/// Menu items that turn an imported page, or all pages of its document.
struct RotateMenuItems: View {
    let session: NotebookSession
    var page: PageInfo

    var body: some View {
        if page.background != nil {
            Section { buttons(whole: false) }
            let count = session.documentPageCount(page)
            if count > 1 {
                Section("All \(count) Pages of This PDF") { buttons(whole: true) }
            }
        }
    }

    @ViewBuilder
    private func buttons(whole: Bool) -> some View {
        Button {
            session.rotatePage(page.id, by: 1, wholeDocument: whole)
        } label: {
            Label("Rotate Right", systemImage: "rotate.right")
        }
        Button {
            session.rotatePage(page.id, by: -1, wholeDocument: whole)
        } label: {
            Label("Rotate Left", systemImage: "rotate.left")
        }
    }
}

/// All pages as thumbnails: tap to go there, drag to reorder, long press for
/// insert, duplicate and delete.
struct PageManagerView: View {
    @ObservedObject var session: NotebookSession
    var current: Int
    var open: (Int) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var thumbnails: [String: (key: String, image: UIImage)] = [:]

    private let columns = [GridItem(.adaptive(minimum: 140, maximum: 180), spacing: 20)]

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 24) {
                    ForEach(Array(session.info.pages.enumerated()), id: \.element.id) { index, page in
                        cell(page, index: index)
                    }
                }
                .padding(20)
            }
            .navigationTitle("Pages")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
                ToolbarItem(placement: .topBarLeading) {
                    Button {
                        session.insertPage(after: session.info.pages.last?.id)
                    } label: {
                        Label("Add Page", systemImage: "plus")
                    }
                }
            }
        }
    }

    private func cell(_ page: PageInfo, index: Int) -> some View {
        VStack(spacing: 6) {
            thumbnail(page)
                .aspectRatio(page.paper.width / page.paper.height, contentMode: .fit)
                .clipShape(RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4)
                    .stroke(index == current ? Color.accentColor : Color.gray.opacity(0.3), lineWidth: index == current ? 3 : 1))
                .shadow(color: .black.opacity(0.1), radius: 3, y: 1)
                .frame(height: 200)
            Text("\(index + 1)").appFont(.caption1, digits: true).foregroundStyle(.secondary)
        }
        .contentShape(Rectangle())
        .onTapGesture { open(index) }
        .draggable(page.id)
        .dropDestination(for: String.self) { ids, _ in
            guard let id = ids.first, id != page.id else { return false }
            session.movePage(id, to: index)
            return true
        }
        .contextMenu {
            Button {
                session.insertPage(after: page.id)
            } label: {
                Label("Insert Page After", systemImage: "plus.rectangle.portrait")
            }
            Button {
                session.duplicatePage(page.id)
            } label: {
                Label("Duplicate", systemImage: "plus.square.on.square")
            }
            if page.background != nil {
                Menu {
                    RotateMenuItems(session: session, page: page)
                } label: {
                    Label("Rotate", systemImage: "rotate.right")
                }
            }
            if index > 0 {
                Button {
                    session.movePage(page.id, to: index - 1)
                } label: {
                    Label("Move Earlier", systemImage: "arrow.left")
                }
            }
            if index < session.info.pages.count - 1 {
                Button {
                    session.movePage(page.id, to: index + 1)
                } label: {
                    Label("Move Later", systemImage: "arrow.right")
                }
            }
            if session.info.pages.count > 1 {
                Button(role: .destructive) {
                    session.deletePage(page.id)
                } label: {
                    Label("Delete", systemImage: "trash")
                }
            }
        }
    }

    @ViewBuilder
    private func thumbnail(_ page: PageInfo) -> some View {
        let key = "\(page.revision)-\(page.template.rawValue)-\(page.paper.width)x\(page.paper.height)-\(page.paper.color)-\(page.paper.spacing)"
        if let t = thumbnails[page.id], t.key == key {
            Image(uiImage: t.image).resizable()
        } else {
            Color.white
                .task(id: key) {
                    let image: UIImage?
                    if let bg = page.background {
                        // The document page is drawn off the main thread; only its ink is added here.
                        let paper = await PdfThumbnailer.shared.image(package: session.url, background: bg, paper: page.paper,
                                                                      pixelWidth: Self.thumbnailWidth)
                        guard !Task.isCancelled else { return }
                        image = paper.flatMap { Thumbnails.shared.addInk(session.core, page: page, to: $0) }
                            .map { UIImage(cgImage: $0, scale: 2, orientation: .up) }
                    } else {
                        await Task.yield()
                        image = Thumbnails.shared.render(session.core, page: page, package: session.url,
                                                         pixelWidth: Self.thumbnailWidth, imageScale: 2)
                    }
                    if let image { store(image, key: key, for: page.id) }
                }
        }
    }

    private static let thumbnailWidth = 320
    /// Thumbnails kept (about 0.6 MB each); more than fit on a screen.
    private static let thumbnailLimit = 80

    /// Keeps a thumbnail; in long notebooks the ones farthest from it are dropped.
    private func store(_ image: UIImage, key: String, for id: String) {
        thumbnails[id] = (key, image)
        guard thumbnails.count > Self.thumbnailLimit else { return }
        let order = Dictionary(uniqueKeysWithValues: session.info.pages.enumerated().map { ($1.id, $0) })
        let here = order[id] ?? 0
        let distance = { (id: String) in order[id].map { abs($0 - here) } ?? Int.max }
        for old in thumbnails.keys.sorted(by: { distance($0) > distance($1) }).prefix(Self.thumbnailLimit / 4) {
            thumbnails[old] = nil
        }
    }
}

/// Paper sizes offered in the paper sheet (portrait points).
enum PaperSize: String, CaseIterable, Identifiable {
    case a4 = "A4", a5 = "A5", letter = "Letter", legal = "Legal", square = "Square"
    var id: String { rawValue }
    var portrait: CGSize {
        switch self {
        case .a4: return CGSize(width: 595, height: 842)
        case .a5: return CGSize(width: 420, height: 595)
        case .letter: return CGSize(width: 612, height: 792)
        case .legal: return CGSize(width: 612, height: 1008)
        case .square: return CGSize(width: 595, height: 595)
        }
    }

    static func matching(_ p: PaperInfo) -> PaperSize? {
        let short = min(p.width, p.height), long = max(p.width, p.height)
        return allCases.first { abs($0.portrait.width - short) < 1 && abs($0.portrait.height - long) < 1 }
    }
}

/// Paper colors offered (0xRRGGBBAA).
let paperColors: [(name: String, rgba: UInt32)] = [
    ("White", 0xFFFFFFFF), ("Cream", 0xFBF6E9FF), ("Gray", 0xF1F1F3FF), ("Blue", 0xEEF4FBFF), ("Green", 0xF0F7EEFF),
]

/// Template, size, orientation, color and ruling spacing of the current page
/// (or of every page).
struct PaperSettingsView: View {
    @ObservedObject var session: NotebookSession
    var pageID: String
    @Environment(\.dismiss) private var dismiss

    private var page: PageInfo? { session.info.pages.first { $0.id == pageID } }
    private var paper: PaperInfo { page?.paper ?? .a4 }

    var body: some View {
        NavigationStack {
            Form {
                Section("Template") {
                    TemplateChooser(template: Binding(get: { page?.template ?? .blank },
                                                      set: { session.setTemplate($0, page: pageID) }))
                    HStack {
                        Text("Spacing")
                        Slider(value: Binding(get: { paper.spacing == 0 ? defaultSpacing : paper.spacing },
                                              set: { v in update { p in p.spacing = abs(v - defaultSpacing) < 0.5 ? 0 : v.rounded() } }),
                               in: 8...60)
                        Text(paper.spacing == 0 ? "Default" : "\(Int(paper.spacing)) pt")
                            .appFont(.caption1, digits: true)
                            .foregroundStyle(.secondary)
                            .frame(width: 60, alignment: .trailing)
                    }
                    .disabled(page?.template == .blank)
                }
                Section("Size") {
                    Picker("Size", selection: Binding(get: { PaperSize.matching(paper) }, set: { size in
                        guard let size else { return }
                        update { p in
                            let s = size.portrait
                            (p.width, p.height) = p.isLandscape ? (s.height, s.width) : (s.width, s.height)
                        }
                    })) {
                        // Imported documents can have any size.
                        if PaperSize.matching(paper) == nil {
                            Text("\(Int(paper.width)) × \(Int(paper.height)) pt").tag(PaperSize?.none)
                        }
                        ForEach(PaperSize.allCases) { Text($0.rawValue).tag(PaperSize?.some($0)) }
                    }
                    Picker("Orientation", selection: Binding(get: { paper.isLandscape }, set: { landscape in
                        update { p in
                            if p.isLandscape != landscape { (p.width, p.height) = (p.height, p.width) }
                        }
                    })) {
                        Text("Portrait").tag(false)
                        Text("Landscape").tag(true)
                    }
                    .pickerStyle(.segmented)
                }
                Section("Color") {
                    HStack(spacing: 14) {
                        ForEach(paperColors, id: \.rgba) { c in
                            Button {
                                update { p in p.color = c.rgba }
                            } label: {
                                Circle()
                                    .fill(Color(rgba: c.rgba))
                                    .frame(width: 32, height: 32)
                                    .overlay(Circle().stroke(paper.color == c.rgba ? Color.accentColor : Color.gray.opacity(0.4),
                                                             lineWidth: paper.color == c.rgba ? 3 : 1))
                            }
                            .buttonStyle(.plain)
                            .accessibilityLabel(c.name)
                        }
                    }
                }
                Section {
                    Button("Apply to All Pages") {
                        session.setPaper(paper, page: nil)
                        if let t = page?.template {
                            for p in session.info.pages where p.template != t { session.setTemplate(t, page: p.id) }
                        }
                    }
                }
            }
            .navigationTitle("Paper")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
    }

    private var defaultSpacing: CGFloat {
        switch page?.template {
        case .lined: return 26
        // By default twenty squares a column, whatever the paper: about this on A4.
        case .genkoyoshi: return paper.isLandscape ? 25 : 38
        case .vertical: return 34
        default: return 20
        }
    }

    private func update(_ change: (inout PaperInfo) -> Void) {
        var p = paper
        change(&p)
        if p != paper { session.setPaper(p, page: pageID) }
    }
}

/// Exports pages as PDF or PNG into a temporary file.
enum Exporter {
    enum Kind { case pdf, png }

    /// Resolution of exported pages.
    static let dpi: CGFloat = 250

    @MainActor
    static func export(session: NotebookSession, kind: Kind, page: Int) -> URL? {
        let pages = session.info.pages
        guard !pages.isEmpty else { return nil }
        let title = session.info.title.isEmpty ? "Notebook" : session.info.title
        let safe = title.replacingOccurrences(of: "/", with: "-")
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("export-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        func pixels(_ p: PageInfo) -> Int { Int((p.paper.width / 72 * dpi).rounded()) }

        switch kind {
        case .png:
            let p = pages[min(max(page, 0), pages.count - 1)]
            guard let cg = Thumbnails.shared.renderCGImage(session.core, page: p, package: session.url, pixelWidth: pixels(p)),
                  let data = UIImage(cgImage: cg).pngData() else { return nil }
            let url = dir.appendingPathComponent("\(safe) - page \(page + 1).png")
            return (try? data.write(to: url)) != nil ? url : nil
        case .pdf:
            let url = dir.appendingPathComponent("\(safe).pdf")
            let format = UIGraphicsPDFRendererFormat()
            format.documentInfo = [kCGPDFContextTitle as String: title, kCGPDFContextCreator as String: "Notation"]
            let first = pages[0].paper.size
            let renderer = UIGraphicsPDFRenderer(bounds: CGRect(origin: .zero, size: first), format: format)
            do {
                try renderer.writePDF(to: url) { ctx in
                    for p in pages { autoreleasepool {
                        let rect = CGRect(origin: .zero, size: p.paper.size)
                        // The media box is given explicitly: a page the size of the
                        // system default (US Letter) would otherwise inherit the
                        // document's size.
                        var box = rect
                        let boxData = Data(bytes: &box, count: MemoryLayout<CGRect>.size)
                        ctx.beginPage(withBounds: rect, pageInfo: [kCGPDFContextMediaBox as String: boxData])
                        let cg = ctx.cgContext
                        // Typed text stays text; the ink goes over it.
                        let drawWriting = {
                            TextDrawing.draw(p.texts, in: cg)
                            // Pages without ink add no image to the file.
                            if p.strokeCount > 0,
                               let ink = Thumbnails.shared.renderInk(session.core, page: p, pixelWidth: pixels(p), transparent: true, texts: false) {
                                UIImage(cgImage: ink).draw(in: rect)
                            }
                        }
                        if let bg = p.background, let pdfPage = PdfAssets.page(package: session.url, background: bg) {
                            // Imported page stays vector (text remains selectable).
                            cg.setFillColor(PdfAssets.cgColor(p.paper.color))
                            cg.fill(rect)
                            cg.saveGState()
                            cg.translateBy(x: 0, y: rect.height)
                            cg.scaleBy(x: 1, y: -1)
                            PdfAssets.draw(pdfPage, size: rect.size, in: cg)
                            cg.restoreGState()
                            drawWriting()
                        } else if !p.texts.isEmpty, let paper = Thumbnails.shared.renderPaper(page: p, pixelWidth: pixels(p)) {
                            UIImage(cgImage: paper).draw(in: rect)
                            drawWriting()
                        } else if let cg = Thumbnails.shared.renderCGImage(session.core, page: p, package: session.url, pixelWidth: pixels(p)) {
                            UIImage(cgImage: cg).draw(in: rect)
                        }
                    } }
                }
                return url
            } catch {
                return nil
            }
        }
    }
}

struct ShareItem: Identifiable {
    let url: URL
    var id: URL { url }
}

/// System share sheet (save to Files, AirDrop, Mail, print...).
struct ShareSheet: UIViewControllerRepresentable {
    var items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ vc: UIActivityViewController, context: Context) {}
}
