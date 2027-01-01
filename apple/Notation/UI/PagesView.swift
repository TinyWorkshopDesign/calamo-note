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

/// The cover and all pages as thumbnails: tap to go there, drag to reorder, long press for
/// insert, duplicate and delete.
struct PageManagerView: View {
    @ObservedObject var session: NotebookSession
    @ObservedObject var thumbnails: PageThumbnails
    var current: Int
    var openCover: () -> Void
    var open: (Int) -> Void
    @Environment(\.dismiss) private var dismiss

    private let columns = [GridItem(.adaptive(minimum: 140, maximum: 180), spacing: 20)]

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: columns, spacing: 24) {
                    Button(action: openCover) {
                        VStack(spacing: 6) {
                            CoverThumbnail(session: session, thumbnails: thumbnails, width: 200 * Covers.aspectRatio).frame(height: 200)
                            Text("Cover").appFont(.caption1).foregroundStyle(.secondary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    ForEach(Array(session.info.pages.enumerated()), id: \.element.id) { index, page in
                        cell(page, index: index)
                    }
                }
                .padding(20)
            }
            .background(.theme(\.background))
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
            PageThumbnail(session: session, thumbnails: thumbnails, page: page)
                .clipShape(RoundedRectangle(cornerRadius: 4))
                .overlay(RoundedRectangle(cornerRadius: 4)
                    .stroke(index == current ? Color.accentColor : Color.gray.opacity(0.3), lineWidth: index == current ? 3 : 1))
                .shadow(color: .black.opacity(0.1), radius: 3, y: 1)
                .frame(height: 200)
            Text("\(index + 1)").appFont(.caption1, digits: true).foregroundStyle(.secondary)
        }
        .contentShape(Rectangle())
        .onTapGesture { open(index) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Page \(index + 1)")
        .accessibilityAddTraits(index == current ? [.isButton, .isSelected] : .isButton)
        .draggable(page.id)
        .dropDestination(for: String.self) { ids, _ in
            guard let id = ids.first, id != page.id else { return false }
            session.movePage(id, to: index)
            return true
        }
        .contextMenu { PageMenuItems(session: session, page: page, index: index) }
    }
}

/// Paper sizes offered in the paper sheet (portrait points).
enum PaperSize: String, CaseIterable, Identifiable {
    case a4 = "A4", a5 = "A5", letter = "Letter", legal = "Legal", square = "Square"
    var id: String { rawValue }
    var name: String {
        switch self {
        case .a4, .a5: return rawValue
        case .letter: return loc("Letter")
        case .legal: return loc("Legal")
        case .square: return loc("Square")
        }
    }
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
    (loc("White"), 0xFFFFFFFF), (loc("Cream"), 0xFBF6E9FF), (loc("Gray"), 0xF1F1F3FF), (loc("Blue"), 0xEEF4FBFF), (loc("Green"), 0xF0F7EEFF),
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
            ThemedForm {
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
                        ForEach(PaperSize.allCases) { Text($0.name).tag(PaperSize?.some($0)) }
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

extension Exporter {
    /// Pages of an open notebook, in a temporary file.
    @MainActor
    static func export(session: NotebookSession, kind: Kind, page: Int) -> URL? {
        let pages = session.info.pages
        guard !pages.isEmpty else { return nil }
        let title = session.info.title.isEmpty ? loc("Notebook") : session.info.title
        let safe = title.replacingOccurrences(of: "/", with: "-")
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("export-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let data: Data?, name: String
        switch kind {
        case .png:
            name = "\(safe) - \(loc("page \(page + 1)")).png"
            data = png(session.core, page: pages[min(max(page, 0), pages.count - 1)], package: session.url)
        case .pdf:
            name = "\(safe).pdf"
            data = pdf(session.core, title: title, pages: pages, package: session.url)
        }
        let url = dir.appendingPathComponent(name)
        guard let data, (try? data.write(to: url, options: [.atomic, .completeFileProtection])) != nil else {
            try? FileManager.default.removeItem(at: dir)
            return nil
        }
        return url
    }

    /// Removes temporary export folders left behind by earlier sessions.
    static func discardStaleExports() {
        let fm = FileManager.default
        let temp = fm.temporaryDirectory
        guard let items = try? fm.contentsOfDirectory(at: temp, includingPropertiesForKeys: nil) else { return }
        for item in items where item.lastPathComponent.hasPrefix("export-") {
            try? fm.removeItem(at: item)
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
    var onComplete: () -> Void = {}

    func makeUIViewController(context: Context) -> UIActivityViewController {
        let vc = UIActivityViewController(activityItems: items, applicationActivities: nil)
        vc.completionWithItemsHandler = { _, _, _, _ in onComplete() }
        return vc
    }

    func updateUIViewController(_ vc: UIActivityViewController, context: Context) {}
}
