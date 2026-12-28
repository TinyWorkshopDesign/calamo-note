import UIKit

/// Pages as PDF or PNG.
enum Exporter {
    enum Kind { case pdf, png }

    /// Resolution of exported pages.
    static let dpi: CGFloat = 250

    private static func pixels(_ p: PageInfo, _ dpi: CGFloat) -> Int { Int((p.paper.width / 72 * dpi).rounded()) }

    static func png(_ nb: CoreNotebook, page: PageInfo, package: URL) -> Data? {
        Thumbnails.shared.renderCGImage(nb, page: page, package: package, pixelWidth: pixels(page, dpi)).flatMap { UIImage(cgImage: $0).pngData() }
    }

    /// `cover`: a picture for a page of its own before the others, as wide as the first.
    static func pdf(_ nb: CoreNotebook, title: String, pages: [PageInfo], package: URL, dpi: CGFloat = dpi, cover: UIImage? = nil) -> Data? {
        guard let first = pages.first?.paper.size else { return nil }
        let format = UIGraphicsPDFRendererFormat()
        format.documentInfo = [kCGPDFContextTitle as String: title, kCGPDFContextCreator as String: "Calamo Note"]
        var complete = true
        let data = UIGraphicsPDFRenderer(bounds: CGRect(origin: .zero, size: first), format: format).pdfData { ctx in
            func begin(_ size: CGSize) -> CGRect {
                // The media box is given explicitly: a page the size of the system
                // default (US Letter) would otherwise inherit the document's size.
                var box = CGRect(origin: .zero, size: size)
                let boxData = Data(bytes: &box, count: MemoryLayout<CGRect>.size)
                ctx.beginPage(withBounds: box, pageInfo: [kCGPDFContextMediaBox as String: boxData])
                return box
            }
            if let cover {
                cover.draw(in: begin(CGSize(width: first.width, height: first.width * cover.size.height / cover.size.width)))
            }
            for p in pages {
                complete = autoreleasepool {
                    draw(p, of: nb, package: package, width: pixels(p, dpi), in: begin(p.paper.size), ctx.cgContext)
                }
                if !complete { break }
            }
        }
        return complete ? data : nil
    }

    private static func draw(_ p: PageInfo, of nb: CoreNotebook, package: URL, width: Int, in rect: CGRect, _ cg: CGContext) -> Bool {
        // Typed text and tables stay text and lines; the ink goes over them.
        let drawWriting = { () -> Bool in
            TableDrawing.draw(p.tables, paper: p.paper.color, in: cg)
            TextDrawing.draw(p.texts, in: cg)
            // Pages without ink add no image to the file.
            if p.strokeCount > 0 {
                guard let ink = Thumbnails.shared.renderInk(nb, page: p, pixelWidth: width, transparent: true, texts: false) else { return false }
                UIImage(cgImage: ink).draw(in: rect)
            }
            return true
        }
        if let bg = p.background {
            guard let pdfPage = PdfAssets.page(package: package, background: bg) else { return false }
            // Imported page stays vector (text remains selectable).
            cg.setFillColor(PdfAssets.cgColor(p.paper.color))
            cg.fill(rect)
            cg.saveGState()
            cg.translateBy(x: 0, y: rect.height)
            cg.scaleBy(x: 1, y: -1)
            PdfAssets.draw(pdfPage, size: rect.size, in: cg)
            cg.restoreGState()
            return drawWriting()
        } else if !p.texts.isEmpty || !p.tables.isEmpty, let paper = Thumbnails.shared.renderPaper(page: p, pixelWidth: width) {
            UIImage(cgImage: paper).draw(in: rect)
            return drawWriting()
        } else if let cg = Thumbnails.shared.renderCGImage(nb, page: p, package: package, pixelWidth: width) {
            UIImage(cgImage: cg).draw(in: rect)
            return true
        }
        return false
    }
}
