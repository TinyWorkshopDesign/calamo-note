import Foundation
import UIKit

/// Makes a PDF from photographed pages, to be imported like any other PDF.
enum ScanDocument {
    /// Longest side of a stored page: about 200 dpi on A4, enough to read and to
    /// recognize small print, at a fraction of the camera's resolution.
    private static let maxPixels: CGFloat = 2400
    private static let quality: CGFloat = 0.7
    /// Longest side of a page in points (A4).
    private static let longSide: CGFloat = 842

    /// Writes a temporary PDF with one page per image; the caller deletes its folder.
    /// Images are asked for one at a time. Slow: call off the main thread.
    static func makePDF(pages: Int, image: (Int) -> UIImage?) throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("scan-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let date = DateFormatter()
        date.locale = Locale(identifier: "en_US_POSIX")
        date.dateFormat = "yyyy-MM-dd HH.mm"
        // The notebook takes its title from the file name.
        let url = folder.appendingPathComponent("\(loc("Scan")) \(date.string(from: Date())).pdf")
        var written = 0
        do {
            guard let pdf = CGContext(url as CFURL, mediaBox: nil, nil) else { throw CoreError(message: loc("Could not save the scan.")) }
            for i in 0..<pages {
                autoreleasepool {
                    guard let photo = image(i), photo.size.width > 0, photo.size.height > 0, let jpeg = compressed(photo) else { return }
                    var box = CGRect(origin: .zero, size: pageSize(photo.size))
                    pdf.beginPage(mediaBox: &box)
                    pdf.draw(jpeg, in: box)
                    pdf.endPage()
                    written += 1
                }
            }
            pdf.closePDF()
            guard written == pages, written > 0 else { throw CoreError(message: loc("Some pages of the scan could not be read.")) }
            return url
        } catch {
            try? FileManager.default.removeItem(at: folder)
            throw error
        }
    }

    /// The photo reduced and compressed. An image backed by JPEG data goes into a
    /// PDF as it is, without being stored again uncompressed.
    private static func compressed(_ photo: UIImage) -> CGImage? {
        let pixels = CGSize(width: photo.size.width * photo.scale, height: photo.size.height * photo.scale)
        let k = min(1, maxPixels / max(pixels.width, pixels.height))
        let size = CGSize(width: max(1, (pixels.width * k).rounded()), height: max(1, (pixels.height * k).rounded()))
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        format.preferredRange = .standard
        let data = UIGraphicsImageRenderer(size: size, format: format).jpegData(withCompressionQuality: quality) { _ in
            photo.draw(in: CGRect(origin: .zero, size: size))
        }
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        return CGImage(jpegDataProviderSource: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }

    /// Page size for a photo: A4 or Letter when its proportions are close (edges
    /// found by the camera are never exact), else its own proportions.
    static func pageSize(_ photo: CGSize) -> CGSize {
        let long = max(photo.width, photo.height), short = min(photo.width, photo.height)
        let ratio = long / short
        let paper = [CGSize(width: 595, height: 842), CGSize(width: 612, height: 792)]
            .first { abs($0.height / $0.width / ratio - 1) < 0.04 }
            ?? CGSize(width: (longSide / ratio).rounded(), height: longSide)
        return photo.width > photo.height ? CGSize(width: paper.height, height: paper.width) : paper
    }
}
