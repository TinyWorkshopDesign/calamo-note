import QuickLook
import UIKit

/// Preview of a notebook in Finder (space bar) and Files: the cover and the pages.
final class PreviewProvider: QLPreviewProvider, QLPreviewingController {
    /// Longer notebooks are cut: a preview has little time and memory.
    private static let mostPages = 40
    /// Ink is drawn for the screen, not for paper.
    private static let dpi: CGFloat = 144

    func providePreview(for request: QLFilePreviewRequest) async throws -> QLPreviewReply {
        let package = request.fileURL
        let nb = try CoreNotebook.open(at: package, device: Thumbnails.readerDevice)
        let info = nb.info
        guard let first = info.pages.first else { throw CoreError(message: loc("This notebook has no pages.")) }
        let title = info.title.isEmpty ? loc("Untitled") : info.title
        let reply = QLPreviewReply(dataOfContentType: .pdf, contentSize: first.paper.size) { _ in
            let picture = Thumbnails.shared.picture(nb, info: info, package: package, width: 1080)
            let data = Exporter.pdf(nb, title: title, pages: Array(info.pages.prefix(Self.mostPages)), package: package,
                                    dpi: Self.dpi, cover: picture.isCover ? picture.image : nil)
            guard let data else { throw CoreError(message: loc("The pages could not be drawn.")) }
            return data
        }
        reply.title = info.pages.count > Self.mostPages ? loc("\(title) (first \(Self.mostPages) of \(info.pages.count) pages)") : title
        return reply
    }
}
