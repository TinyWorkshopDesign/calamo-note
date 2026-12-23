import QuickLookThumbnailing
import UIKit

/// Icon of a notebook in Finder and Files: its cover, or the first page.
final class ThumbnailProvider: QLThumbnailProvider {
    override func provideThumbnail(for request: QLFileThumbnailRequest, _ handler: @escaping (QLThumbnailReply?, Error?) -> Void) {
        let package = request.fileURL, most = request.maximumSize
        do {
            let nb = try CoreNotebook.open(at: package, device: Thumbnails.readerDevice)
            let info = nb.info
            let width = min(max(Int(most.width * request.scale), 64), 1024)
            let (image, isCover, _) = Thumbnails.shared.picture(nb, info: info, package: package, width: width)
            guard let image else { throw CoreError(message: loc("Nothing to show.")) }
            let fit = min(most.width / image.size.width, most.height / image.size.height)
            let size = CGSize(width: image.size.width * fit, height: image.size.height * fit)
            // Composed apart: the Mac hands over a context with the vertical axis upside down.
            let format = UIGraphicsImageRendererFormat()
            format.scale = request.scale
            let icon = UIGraphicsImageRenderer(size: size, format: format).image { _ in
                let rect = CGRect(origin: .zero, size: size)
                image.draw(in: rect)
                // Files are named with a code: something has to say what it is.
                if !isCover || Covers.label(of: info.cover) == .none, !info.title.isEmpty, size.width >= 60 { Self.draw(info.title, at: rect) }
            }
            handler(QLThumbnailReply(contextSize: size) {
                icon.draw(in: CGRect(origin: .zero, size: size))
                return true
            }, nil)
        } catch {
            handler(nil, error)
        }
    }

    /// The title on a band at the bottom.
    private static func draw(_ title: String, at rect: CGRect) {
        let letters = rect.width * 0.1
        let style = NSMutableParagraphStyle()
        style.alignment = .center
        style.lineBreakMode = .byTruncatingTail
        let text = NSAttributedString(string: title, attributes: [.font: UIFont.systemFont(ofSize: letters, weight: .semibold),
                                                                  .foregroundColor: UIColor.white, .paragraphStyle: style])
        let height = letters * 1.9
        let band = CGRect(x: 0, y: rect.maxY - height, width: rect.width, height: height)
        UIColor(white: 0.17, alpha: 0.92).setFill()
        UIRectFillUsingBlendMode(band, .normal)
        let line = ceil(text.size().height)
        text.draw(in: CGRect(x: letters * 0.5, y: band.midY - line / 2, width: band.width - letters, height: line))
    }
}
