// Run with scripts/test-unreadable-lock.sh, with a home folder of its own.
import CoreGraphics
import Foundation
import ImageIO

func check(_ ok: Bool, _ what: String, line: Int = #line) {
    print(ok ? "ok      \(what)" : "FAILED  \(what) (line \(line))")
    if !ok { failures += 1 }
}

var failures = 0
let files = FileManager.default
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)

func makePDF() -> URL {
    let url = folder.appendingPathComponent("source.pdf")
    var box = CGRect(x: 0, y: 0, width: 200, height: 300)
    let ctx = CGContext(url as CFURL, mediaBox: &box, nil)!
    ctx.beginPDFPage(nil)
    ctx.fill(CGRect(x: 20, y: 20, width: 50, height: 50))
    ctx.endPDFPage()
    ctx.closePDF()
    return url
}

func make(_ name: String, vault: String?) throws -> (url: URL, core: CoreNotebook) {
    let url = folder.appendingPathComponent("\(name).notation", isDirectory: true)
    return (url, try CoreNotebook.create(at: url, device: "test", id: UUID().uuidString, title: name, template: .blank, vault: vault))
}

func assets(_ package: URL) -> [URL] {
    (try? files.contentsOfDirectory(at: package.appendingPathComponent("assets"), includingPropertiesForKeys: nil)) ?? []
}

func imports(_ pdf: URL, _ package: URL) -> PdfAssets.Imported? { try? PdfAssets.importPDF(from: pdf, into: package) }

let pdf = makePDF()
let original = try Data(contentsOf: pdf)
let vault = try Core.createVault(password: "only for this test")

// An ordinary notebook keeps its documents as they are.
let plain = try make("plain", vault: nil)
let inPlain = imports(pdf, plain.url)
check(inPlain != nil && assets(plain.url).count == 1, "a document goes into an ordinary notebook")
check(try assets(plain.url).allSatisfy { try Data(contentsOf: $0) == original }, "it is kept as it is")

// A secure one encrypts them.
let secure = try make("secure", vault: vault)
let inSecure = imports(pdf, secure.url)
check(inSecure != nil && assets(secure.url).count == 1, "a document goes into a secure notebook")
check(try assets(secure.url).allSatisfy { try Data(contentsOf: $0).starts(with: Data("NTSEAL1\n".utf8)) }, "it is encrypted")

let page = secure.core.info.pages[0]
let writing = files.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("handwriting-1/\(secure.core.info.id)")
guard writing.path.hasPrefix(folder.path) else { fatalError("the caches are not those of the test") }
let read = await HandwritingReader.shared.read(page, in: secure.url)
check(read != nil && !files.fileExists(atPath: writing.path), "its handwriting is read, and stays in memory")

// While it is open its lock can be missing or cut short, as when a sync service replaces it.
let lock = secure.url.appendingPathComponent("lock.json")
let whole = try Data(contentsOf: lock)
for (how, bytes) in [("missing", nil), ("damaged", whole.prefix(whole.count / 2))] as [(String, Data?)] {
    try files.removeItem(at: lock)
    try bytes?.write(to: lock)
    let before = assets(secure.url).count
    check(imports(pdf, secure.url) == nil, "lock \(how): a document is refused")
    check(assets(secure.url).count == before, "lock \(how): nothing is written in clear")
    var given = false
    _ = PdfAssets.open(inSecure!.path, in: secure.url, file: { _ in given = true; return true }, data: { _ in given = true; return true })
    check(!given, "lock \(how): the encrypted file is not taken for a document")
    let read = await HandwritingReader.shared.read(page, in: secure.url)
    check(read == nil, "lock \(how): handwriting is not read")
    check(!files.fileExists(atPath: writing.path), "lock \(how): no text is left in the caches")
    try whole.write(to: lock)
}

// Once it is back everything works as before.
let count = assets(secure.url).count
check(PdfAssets.open(inSecure!.path, in: secure.url, file: { _ in nil }, data: { $0 }) == original, "lock back: the document opens")
check(imports(pdf, secure.url) != nil && assets(secure.url).count == count + 1, "lock back: another one can be added")

// Photo covers must never read outside a package or bypass PdfAssets validation.
let outsideImg = folder.appendingPathComponent("outside.png")
let ctx = CGContext(data: nil, width: 16, height: 16, bitsPerComponent: 8, bytesPerRow: 0,
                    space: CGColorSpace(name: CGColorSpace.sRGB)!,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.setFillColor(red: 0.2, green: 0.4, blue: 0.8, alpha: 1)
ctx.fill(CGRect(x: 0, y: 0, width: 16, height: 16))
let img = ctx.makeImage()!
let dst = CGImageDestinationCreateWithURL(outsideImg as CFURL, "public.png" as CFString, 1, nil)!
CGImageDestinationAddImage(dst, img, nil)
CGImageDestinationFinalize(dst)
let photoCover = CoverInfo(design: CoverInfo.photoDesign, asset: "../outside.png")
check(Covers.image(photoCover, title: "T", notebook: plain.core.info.id, photo: .asset("../outside.png", in: plain.url), width: 120) == nil,
      "photo cover traversal outside package is refused")
check(Covers.image(photoCover, title: "T", notebook: plain.core.info.id, photo: .asset("assets/sub/../../outside.png", in: plain.url), width: 120) == nil,
      "photo cover nested traversal is refused")
check(Covers.image(photoCover, title: "T", notebook: plain.core.info.id, photo: .temporary(outsideImg), width: 120) == nil,
      "photo cover temporary path outside temp dir is refused")
try PdfAssets.store(outsideImg, as: "assets/cover.png", in: plain.url)
check(Covers.image(CoverInfo(design: CoverInfo.photoDesign, asset: "assets/cover.png"), title: "T",
                   notebook: plain.core.info.id, photo: .asset("assets/cover.png", in: plain.url), width: 120) != nil,
      "photo cover inside package assets is allowed")

print(failures == 0 ? "All passed." : "\(failures) failed.")
exit(failures == 0 ? 0 : 1)
