import SwiftUI
import UIKit

/// The page each notebook was left at, on this device. Of secure notebooks nothing is kept.
@MainActor
enum LastPages {
    private static let key = "notation.lastPages"
    private static let limit = 60
    /// Page and time by notebook.
    private static var all: [String: [String]] { UserDefaults.standard.dictionary(forKey: key) as? [String: [String]] ?? [:] }

    static func keep(_ page: String, of session: NotebookSession) {
        guard !session.isSecure else { return }
        var now = all
        guard now[session.info.id]?.first != page else { return }
        now[session.info.id] = [page, String(Int(Date.now.timeIntervalSince1970))]
        for old in now.sorted(by: { $0.value.last ?? "" > $1.value.last ?? "" }).dropFirst(limit) { now[old.key] = nil }
        UserDefaults.standard.set(now, forKey: key)
    }

    static func forget(_ notebook: String) {
        var now = all
        if now.removeValue(forKey: notebook) != nil { UserDefaults.standard.set(now, forKey: key) }
    }

    /// Index of the page, if it is still there; else of the first.
    static func index(in info: NotebookInfo) -> Int {
        all[info.id]?.first.flatMap { id in info.pages.firstIndex { $0.id == id } } ?? 0
    }
}

/// Pictures of pages of notebooks that are not open, for the library. In memory only, and never
/// of secure notebooks, locked or not.
actor PagePictures {
    static let shared = PagePictures()
    static let pixelWidth = 720

    private let cache = NSCache<NSString, UIImage>()
    /// The last notebook read: results often are in the same one.
    private var last: (key: String, core: CoreNotebook)?

    private init() { cache.countLimit = 60 }

    func picture(_ page: PageInfo, of package: URL, modified: Int64) -> UIImage? {
        // Also if it has become secure since the list was made.
        guard let identity = Core.identify(package), identity.vault == nil else { return nil }
        let notebook = "\(package.path)|\(modified)", key = "\(notebook)|\(page.id)|\(page.paper.color)" as NSString
        if let known = cache.object(forKey: key) { return known }
        if last?.key != notebook {
            guard let core = try? CoreNotebook.open(at: package, device: Thumbnails.readerDevice) else { return nil }
            last = (notebook, core)
        }
        guard let core = last?.core,
              let image = Thumbnails.shared.render(page: page, ink: core.pageMesh(page.id), package: package, pixelWidth: Self.pixelWidth) else { return nil }
        let out = UIImage(cgImage: image, scale: 2, orientation: .up)
        cache.setObject(out, forKey: key)
        return out
    }

    func forget() {
        cache.removeAllObjects()
        last = nil
    }
}

/// A part of a page as wide as there is room, around a height of it (from 0 to 1).
struct PagePicture: View {
    var notebook: NotebookSummary
    var page: PageInfo
    var height: CGFloat?
    @Environment(\.palette) private var palette
    @State private var image: UIImage?

    private struct Key: Equatable { var url: URL, page: String, modified: Int64, tone: UInt32?, secure: Bool }

    var body: some View {
        GeometryReader { geo in
            let full = geo.size.width * page.paper.height / max(page.paper.width, 1)
            let top = min(max((height ?? 0) * full - geo.size.height / 2, 0), max(0, full - geo.size.height))
            ZStack(alignment: .top) {
                Color(rgba: page.toned(palette.paper).paper.color)
                if !notebook.isSecure, let image { Image(uiImage: image).resizable().frame(width: geo.size.width, height: full).offset(y: -top) }
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .top)
        }
        .clipped()
        .task(id: Key(url: notebook.url, page: page.id, modified: notebook.info.modified, tone: palette.paper, secure: notebook.isSecure)) {
            guard !notebook.isSecure else { return image = nil }
            let drawn = await PagePictures.shared.picture(page.toned(palette.paper), of: notebook.url, modified: notebook.info.modified)
            if !Task.isCancelled { image = drawn }
        }
        .accessibilityHidden(true)
    }
}
