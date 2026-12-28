import SwiftUI
import UIKit

/// Small pictures of the pages of the open notebook. Only the ink is taken on the main thread,
/// and never while something is being drawn: the Pencil comes first.
@MainActor
final class PageThumbnails: ObservableObject {
    static let pixelWidth = 320
    /// Pictures kept (about 0.6 MB each); more than fit on a screen.
    private static let limit = 80

    private var images: [String: (key: String, image: UIImage)] = [:]
    var isDrawing: () -> Bool = { false }

    static func key(_ page: PageInfo) -> String {
        "\(page.revision)-\(page.template.rawValue)-\(page.paper.width)x\(page.paper.height)-\(page.paper.color)-\(page.paper.spacing)"
    }

    /// The last picture of a page, also if it has changed since.
    func image(_ page: PageInfo) -> UIImage? { images[page.id]?.image }

    func load(_ page: PageInfo, of session: NotebookSession) async {
        let key = Self.key(page)
        if let old = images[page.id] {
            guard old.key != key else { return }
            // Strokes come one after the other.
            do { try await Task.sleep(for: .seconds(1.5)) } catch { return }
        }
        while isDrawing() { do { try await Task.sleep(for: .milliseconds(400)) } catch { return } }
        guard !Task.isCancelled else { return }
        let ink = session.core.pageMesh(page.id)
        guard let image = await PageDrawer.shared.draw(page, ink: ink, package: session.url, width: Self.pixelWidth), !Task.isCancelled else { return }
        objectWillChange.send()
        images[page.id] = (key, UIImage(cgImage: image, scale: 2, orientation: .up))
        drop(near: page.id, in: session.info.pages)
    }

    /// In long notebooks the ones farthest from the last are dropped.
    private func drop(near id: String, in pages: [PageInfo]) {
        guard images.count > Self.limit else { return }
        let order = Dictionary(pages.enumerated().map { ($1.id, $0) }, uniquingKeysWith: { a, _ in a }), here = order[id] ?? 0
        let distance = { (id: String) in order[id].map { abs($0 - here) } ?? Int.max }
        for old in images.keys.sorted(by: { distance($0) > distance($1) }).prefix(Self.limit / 4) { images[old] = nil }
    }
}

/// One page at a time.
private actor PageDrawer {
    static let shared = PageDrawer()
    func draw(_ page: PageInfo, ink: CoreMesh, package: URL, width: Int) -> CGImage? {
        Thumbnails.shared.render(page: page, ink: ink, package: package, pixelWidth: width)
    }
}

/// The picture of a page, drawn again some time after the page changes.
struct PageThumbnail: View {
    let session: NotebookSession
    @ObservedObject var thumbnails: PageThumbnails
    var page: PageInfo
    @Environment(\.palette) private var palette

    var body: some View {
        let page = page.toned(palette.paper)
        Group {
            if let image = thumbnails.image(page) { Image(uiImage: image).resizable() } else { Color(rgba: page.paper.color) }
        }
        .aspectRatio(page.paper.width / page.paper.height, contentMode: .fit)
        .task(id: PageThumbnails.key(page)) { await thumbnails.load(page, of: session) }
    }
}

/// What can be done with a page of the rail or of the grid.
struct PageMenuItems: View {
    let session: NotebookSession
    var page: PageInfo
    var index: Int

    var body: some View {
        Button { session.insertPage(after: page.id) } label: { Label("Insert Page After", systemImage: "plus.rectangle.portrait") }
        Button { session.duplicatePage(page.id) } label: { Label("Duplicate", systemImage: "plus.square.on.square") }
        if page.background != nil {
            Menu { RotateMenuItems(session: session, page: page) } label: { Label("Rotate", systemImage: "rotate.right") }
        }
        if index > 0 {
            Button { session.movePage(page.id, to: index - 1) } label: { Label("Move Earlier", systemImage: "arrow.left") }
        }
        if index < session.info.pages.count - 1 {
            Button { session.movePage(page.id, to: index + 1) } label: { Label("Move Later", systemImage: "arrow.right") }
        }
        if session.info.pages.count > 1 {
            Button(role: .destructive) { session.deletePage(page.id) } label: { Label("Delete", systemImage: "trash") }
        }
    }
}

/// The cover as a small book, or the first page if there is none.
struct CoverThumbnail: View {
    @ObservedObject var session: NotebookSession
    @ObservedObject var thumbnails: PageThumbnails
    var width: CGFloat
    @Environment(\.appTheme) private var theme

    var body: some View {
        let info = session.info
        if MiniCover.suits(info.cover, width: width), !LeonardoCover.suits(info.cover, theme: theme) {
            MiniCover(cover: info.cover, width: width)
        } else if info.cover.isFirstPage || Covers.design(info.cover.design) == nil && !info.cover.isPhoto, let first = info.pages.first {
            PageThumbnail(session: session, thumbnails: thumbnails, page: first)
                .clipShape(CoverShape(size: width))
                .overlay(CoverShape(size: width).stroke(.theme(\.line)))
                .frame(width: width, height: width / Covers.aspectRatio)
        } else {
            CoverView(cover: info.cover, title: info.title.isEmpty ? loc("Untitled") : info.title, notebook: info.id,
                      photo: info.cover.asset.map { session.url.appendingPathComponent($0) }, width: width)
        }
    }
}

/// The cover and then the pages, beside the canvas or in a line above it: tap to go there,
/// drag to reorder.
struct PagesRail: View {
    static let width: CGFloat = 166
    static let height: CGFloat = 132

    @ObservedObject var session: NotebookSession
    let thumbnails: PageThumbnails
    var axis: Axis
    /// The page in view; nil: the cover.
    var current: Int?
    var openCover: () -> Void
    var open: (Int) -> Void
    var addPage: () -> Void = {}
    var showAll: () -> Void = {}

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            if axis == .vertical { heading }
            ScrollViewReader { proxy in
                ScrollView(axis == .vertical ? .vertical : .horizontal, showsIndicators: false) {
                    if axis == .vertical {
                        LazyVStack(spacing: 10) { cells }.padding(.horizontal, 14).padding(.bottom, 20)
                    } else {
                        LazyHStack(spacing: 8) { cells }.padding(.horizontal, 12).padding(.vertical, 8)
                    }
                }
                .onChange(of: current, initial: true) { old, now in
                    let id = now.flatMap { session.info.pages.indices.contains($0) ? session.info.pages[$0].id : nil } ?? Self.cover
                    withAnimation(old == now || reduceMotion ? nil : .easeOut(duration: 0.2)) { proxy.scrollTo(id) }
                }
            }
        }
        .frame(width: axis == .vertical ? Self.width : nil, height: axis == .vertical ? nil : Self.height)
        .background { Rectangle().fill(.theme(\.rail)).ignoresSafeArea(edges: axis == .vertical ? [.bottom, .leading] : .horizontal) }
        .overlay(alignment: axis == .vertical ? .trailing : .bottom) {
            Rectangle().fill(.theme(\.line)).frame(width: axis == .vertical ? 0.5 : nil, height: axis == .vertical ? nil : 0.5)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Pages")
    }

    private static let cover = "cover"

    private var heading: some View {
        HStack(spacing: 0) {
            Text("Pages").themeTitle(.headline).lineLimit(1).minimumScaleFactor(0.8).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 0)
            Button(action: showAll) { Image("GlyphGrid").resizable().frame(width: 19, height: 19).frame(width: 34, height: 44).contentShape(Rectangle()) }
                .accessibilityLabel("All Pages")
            Button(action: addPage) { Image("GlyphAddPage").resizable().frame(width: 21, height: 21).frame(width: 34, height: 44).contentShape(Rectangle()) }
                .accessibilityLabel("Add Page After")
        }
        .buttonStyle(.plain)
        .foregroundStyle(.theme(\.ink))
        .padding(.leading, 16)
        .padding(.trailing, 8)
    }

    @ViewBuilder
    private var cells: some View {
        cell(loc("Cover"), isCurrent: current == nil, action: openCover) {
            CoverThumbnail(session: session, thumbnails: thumbnails, width: axis == .vertical ? 72 : 60)
        }
        .id(Self.cover)
        ForEach(Array(session.info.pages.enumerated()), id: \.element.id) { index, page in
            cell(loc("Page \(index + 1)"), isCurrent: current == index) { open(index) } content: {
                PageThumbnail(session: session, thumbnails: thumbnails, page: page)
                    .clipShape(RoundedRectangle(cornerRadius: 3))
                    .overlay(RoundedRectangle(cornerRadius: 3).stroke(.theme(\.line), lineWidth: 0.75))
                    .frame(maxWidth: axis == .vertical ? 112 : nil, maxHeight: axis == .vertical ? 158 : 84)
            }
            .draggable(page.id)
            .dropDestination(for: String.self) { ids, _ in
                guard let id = ids.first, id != page.id, session.info.pages.contains(where: { $0.id == id }) else { return false }
                session.movePage(id, to: index)
                return true
            }
            .contextMenu { PageMenuItems(session: session, page: page, index: index) }
        }
    }

    private func cell(_ name: String, isCurrent: Bool, action: @escaping () -> Void, @ViewBuilder content: () -> some View) -> some View {
        Button(action: action) {
            VStack(spacing: 6) {
                content()
                Text(name).appFont(.caption1, weight: isCurrent ? .semibold : .regular, digits: true).lineLimit(1)
                    .foregroundStyle(isCurrent ? .theme(\.accent) : .theme(\.secondary))
            }
            .padding(8)
            .frame(maxWidth: axis == .vertical ? .infinity : nil)
            .background { if isCurrent { RoundedRectangle(cornerRadius: 12, style: .continuous).fill(.theme(\.selection)) } }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
    }
}
