// Draws the app icons and writes the asset catalog of the Apple app.
//
//   swiftc -O scripts/render-app-icons.swift -o ~/.cache/build/notation/render-app-icons
//   ~/.cache/build/notation/render-app-icons apple/Notation/Assets.xcassets [contact-sheet.png]
//
// Each icon is drawn in code, light and dark; the tinted version is the dark one in grays.
// Coordinates: 1024 x 1024, y down. A new icon also needs a case in `AppIconChoice` (UI/AppIconSheet.swift).
import AppKit

let side = 1024.0
let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!

// MARK: - Drawing helpers

func rgb(_ hex: Int, _ alpha: Double = 1) -> CGColor {
    CGColor(srgbRed: Double(hex >> 16 & 255) / 255, green: Double(hex >> 8 & 255) / 255,
            blue: Double(hex & 255) / 255, alpha: alpha)
}

func mix(_ a: Int, _ b: Int, _ t: Double) -> Int {
    [16, 8, 0].reduce(0) { sum, s in
        let x = Double(a >> s & 255), y = Double(b >> s & 255)
        return sum | Int((x + (y - x) * min(1, max(0, t))).rounded()) << s
    }
}

func P(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x, y: y) }

/// Points along a chain of cubic Béziers: the first point, then (control, control, end) triples.
func curve(_ p: [CGPoint], steps: Int = 220) -> [CGPoint] {
    var r = [p[0]]
    for i in stride(from: 0, to: p.count - 3, by: 3) {
        for k in 1...steps {
            let t = Double(k) / Double(steps), u = 1 - t
            let a = u*u*u, b = 3*u*u*t, c = 3*u*t*t, d = t*t*t
            r.append(P(a*p[i].x + b*p[i+1].x + c*p[i+2].x + d*p[i+3].x,
                       a*p[i].y + b*p[i+1].y + c*p[i+2].y + d*p[i+3].y))
        }
    }
    return r
}

func bezier(_ p: [CGPoint], closed: Bool = true) -> CGPath {
    let path = CGMutablePath()
    path.move(to: p[0])
    for i in stride(from: 1, to: p.count - 2, by: 3) { path.addCurve(to: p[i+2], control1: p[i], control2: p[i+1]) }
    if closed { path.closeSubpath() }
    return path
}

func polygon(_ p: [CGPoint]) -> CGPath {
    let path = CGMutablePath()
    path.addLines(between: p)
    path.closeSubpath()
    return path
}

func convexHull(_ points: [CGPoint]) -> CGPath {
    let s = points.sorted { $0.x == $1.x ? $0.y < $1.y : $0.x < $1.x }
    func half(_ q: [CGPoint]) -> [CGPoint] {
        var h: [CGPoint] = []
        for p in q {
            while h.count >= 2 {
                let o = h[h.count-2], a = h[h.count-1]
                if (a.x-o.x)*(p.y-o.y) - (a.y-o.y)*(p.x-o.x) > 0 { break }
                h.removeLast()
            }
            h.append(p)
        }
        return h.dropLast()
    }
    return polygon(half(s) + half(s.reversed()))
}

/// A line of ink drawn with an elliptical nib held at `angle` degrees.
/// `taper`: parts of the length over which it grows and shrinks, from and to `least` of its size.
/// `color` gets the position along the line, 0 to 1.
func ink(_ g: CGContext, _ points: [CGPoint], wide: Double, thin: Double, angle: Double = -40,
         taper: (Double, Double) = (0, 0), least: Double = 0.1, color: (Double) -> CGColor) {
    var length = [0.0]
    for i in 1..<points.count { length.append(length[i-1] + hypot(points[i].x-points[i-1].x, points[i].y-points[i-1].y)) }
    let a = angle * .pi / 180
    func nib(_ i: Int) -> [CGPoint] {
        let t = length[i] / length.last!
        var k = 1.0
        if taper.0 > 0 { k = min(k, least + (1 - least) * sin(min(1, t / taper.0) * .pi / 2)) }
        if taper.1 > 0 { k = min(k, least + (1 - least) * sin(min(1, (1 - t) / taper.1) * .pi / 2)) }
        return (0..<40).map {
            let v = Double($0) / 20 * .pi
            let x = cos(v) * wide / 2 * k, y = sin(v) * thin / 2 * k
            return P(points[i].x + x*cos(a) - y*sin(a), points[i].y + x*sin(a) + y*cos(a))
        }
    }
    var last = nib(0)
    for i in 1..<points.count {
        let next = nib(i)
        fill(g, convexHull(last + next), color(length[i] / length.last!))
        last = next
    }
}

func fill(_ g: CGContext, _ path: CGPath, _ color: CGColor) {
    g.setFillColor(color); g.addPath(path); g.fillPath()
}

func stroke(_ g: CGContext, _ path: CGPath, _ color: CGColor, _ width: Double, dash: [CGFloat] = []) {
    g.saveGState()
    g.setStrokeColor(color); g.setLineWidth(width); g.setLineCap(dash.isEmpty ? .round : .butt); g.setLineJoin(.round)
    g.setLineDash(phase: 0, lengths: dash)
    g.addPath(path); g.strokePath()
    g.restoreGState()
}

func line(_ a: CGPoint, _ b: CGPoint) -> CGPath {
    let p = CGMutablePath(); p.move(to: a); p.addLine(to: b); return p
}

func circle(_ c: CGPoint, _ rx: Double, _ ry: Double? = nil) -> CGPath {
    CGPath(ellipseIn: CGRect(x: c.x - rx, y: c.y - (ry ?? rx), width: 2*rx, height: 2*(ry ?? rx)), transform: nil)
}

/// Fills `path` (or everything) with a gradient. The pixels are computed here because
/// the system dithers its gradients, which makes the PNG files ten times larger.
func gradient(_ g: CGContext, _ colors: [Int], from: CGPoint, to: CGPoint, in path: CGPath? = nil) {
    let m = g.ctm, a = from.applying(m), b = to.applying(m), n = Int(side)
    let dx = b.x - a.x, dy = b.y - a.y, l2 = dx*dx + dy*dy
    var px = [UInt32](repeating: 0, count: n * n)
    for row in 0..<n { for col in 0..<n {
        let x = Double(col) + 0.5 - a.x, y = side - Double(row) - 0.5 - a.y
        let t = min(1, max(0, (x*dx + y*dy) / l2)) * Double(colors.count - 1)
        let i = min(colors.count - 2, Int(t))
        px[row * n + col] = UInt32(mix(colors[i], colors[i+1], t - Double(i)))
    } }
    let data = px.withUnsafeBytes { Data($0) }
    let image = CGImage(width: n, height: n, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: n * 4, space: sRGB,
                        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue),
                        provider: CGDataProvider(data: data as CFData)!, decode: nil, shouldInterpolate: false, intent: .defaultIntent)!
    g.saveGState()
    if let path { g.addPath(path); g.clip() }
    g.concatenate(m.inverted())
    g.draw(image, in: CGRect(x: 0, y: 0, width: side, height: side))
    g.restoreGState()
}

/// Draws `body` as one object, with a shadow under it.
func layer(_ g: CGContext, drop: Double, blur: Double, _ shadow: CGColor, _ body: () -> Void) {
    g.saveGState()
    g.setShadow(offset: CGSize(width: 0, height: -drop), blur: blur, color: shadow)
    g.beginTransparencyLayer(auxiliaryInfo: nil)
    body()
    g.endTransparencyLayer()
    g.restoreGState()
}

func placed(_ g: CGContext, at p: CGPoint, degrees: Double = 0, scale: Double = 1, _ body: () -> Void) {
    g.saveGState()
    g.translateBy(x: p.x, y: p.y); g.rotate(by: degrees * .pi / 180); g.scaleBy(x: scale, y: scale)
    body()
    g.restoreGState()
}

// MARK: - The nib, shared by several icons: tip at the origin, pointing down, 600 long

let nibPath = bezier([P(0, 0), P(34, -120), P(150, -210), P(150, -350), P(150, -450), P(104, -500), P(98, -600),
                      P(40, -572), P(-40, -572), P(-98, -600), P(-104, -500), P(-150, -450), P(-150, -350),
                      P(-150, -210), P(-34, -120), P(0, 0)])
let nibHole = P(0, -340)
let nibSlit = polygon([P(-2, -34), P(2, -34), P(8, -330), P(-8, -330)])

let nibPlace = (tip: P(392, 724), degrees: 42.0)
let nibLine = [P(92, 836), P(146, 730), P(216, 712), P(244, 798), P(272, 888), P(346, 872), P(392, 724)]

// MARK: - Icons

func drawNib(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x143834, 0x081513] : [0xFBF8F1, 0xE8DECB], from: P(300, 0), to: P(700, side))
    let inkColor = dark ? 0x62D9BE : 0x14665B
    ink(g, curve(nibLine), wide: 78, thin: 32, taper: (0.3, 0.22), least: 0.08) { _ in rgb(inkColor) }
    placed(g, at: nibPlace.tip, degrees: nibPlace.degrees) {
        layer(g, drop: 20, blur: 48, rgb(0x04201C, dark ? 0.5 : 0.32)) {
            gradient(g, dark ? [0xD2FBEF, 0x8FE6D0] : [0x2A9A89, 0x1A7568], from: P(-150, 0), to: P(0, 0), in: nibPath)
            g.saveGState()
            g.clip(to: CGRect(x: 0, y: -700, width: 300, height: 800))
            gradient(g, dark ? [0x5CC9B0, 0x37A08A] : [0x135B51, 0x0A3A34], from: P(0, 0), to: P(150, 0), in: nibPath)
            g.restoreGState()
            g.setBlendMode(.clear)
            fill(g, circle(nibHole, 40), rgb(0))
            fill(g, nibSlit, rgb(0))
            g.setBlendMode(.normal)
        }
    }
}

func drawBlueprint(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x0D1B2E, 0x070D18] : [0x2C6BC4, 0x174A94], from: P(200, 0), to: P(800, side))
    let main = dark ? 0x7CC7FF : 0xFFFFFF
    for i in 1..<32 {
        let v = Double(i) * 32, major = i % 4 == 0
        for p in [line(P(v, 0), P(v, side)), line(P(0, v), P(side, v))] {
            stroke(g, p, rgb(main, major ? 0.20 : 0.08), major ? 3 : 2)
        }
    }
    let thin = rgb(main, 0.62)
    placed(g, at: nibPlace.tip, degrees: nibPlace.degrees) {
        stroke(g, line(P(0, 70), P(0, -700)), thin, 5, dash: [44, 14, 10, 14])
        stroke(g, line(P(-210, -350), P(210, -350)), thin, 5, dash: [44, 14, 10, 14])
        stroke(g, circle(P(0, -350), 150), thin, 5)
        // Length, with extension lines and arrows.
        stroke(g, line(P(20, 0), P(262, 0)), thin, 5)
        stroke(g, line(P(118, -600), P(262, -600)), thin, 5)
        stroke(g, line(P(236, -20), P(236, -580)), rgb(main, 0.9), 7)
        for (y, d) in [(0.0, -1.0), (-600.0, 1.0)] {
            fill(g, polygon([P(236, y), P(219, y + d * 46), P(253, y + d * 46)]), rgb(main))
        }
        fill(g, nibPath, rgb(main, 0.14))
        stroke(g, nibPath, rgb(main), 20)
        stroke(g, line(P(0, -14), P(0, -300)), rgb(main), 12)
        stroke(g, circle(nibHole, 40), rgb(main), 14)
    }
    // The line as a construction: curve, handles and control points.
    stroke(g, bezier(nibLine, closed: false), rgb(main), 20)
    let accent = rgb(dark ? 0xFFB454 : 0xFFD166)
    for (a, b) in [(0, 1), (3, 2), (3, 4)] {
        stroke(g, line(nibLine[a], nibLine[b]), accent, 6)
        fill(g, circle(nibLine[b], 15), accent)
    }
    for i in [0, 3] {
        fill(g, CGPath(rect: CGRect(x: nibLine[i].x - 19, y: nibLine[i].y - 19, width: 38, height: 38), transform: nil), accent)
    }
}

func drawAnime(_ g: CGContext, _ dark: Bool) {
    let outline = rgb(dark ? 0x0B0A1C : 0x1E1838)
    gradient(g, dark ? [0x4A3E78, 0x7C5C98] : [0xFFE9DC, 0xFFCDBB], from: P(512, 200), to: P(512, side))

    // Blush.
    for i in 0..<4 {
        let x = 196 + Double(i) * 52
        stroke(g, line(P(x + 34, 872), P(x - 6, 944)), rgb(dark ? 0xE07BB0 : 0xFF8A8F, 0.85), 15)
    }

    let eye = bezier([P(186, 590), P(250, 350), P(660, 300), P(862, 560), P(850, 730), P(700, 868), P(530, 868),
                      P(350, 868), P(216, 760), P(186, 590)])
    fill(g, eye, rgb(dark ? 0xDCD6F5 : 0xFFFFFF))
    g.saveGState()
    g.addPath(eye); g.clip()
    let c = P(528, 600)
    fill(g, circle(c, 226, 282), outline)
    let iris = circle(c, 204, 260)
    gradient(g, dark ? [0x2B1466, 0x8A3FE0, 0xFF8FD8] : [0x0A2B45, 0x0E8F8A, 0x86F5CF], from: P(0, 380), to: P(0, 850), in: iris)
    // Second tone, in flat steps.
    g.saveGState()
    g.addPath(iris); g.clip()
    let glow = CGMutablePath()
    glow.addPath(circle(P(528, 700), 190, 190)); glow.addPath(circle(P(528, 640), 186, 180))
    g.addPath(glow); g.setFillColor(rgb(dark ? 0xFFD3F2 : 0xD8FFEF, 0.8)); g.fillPath(using: .evenOdd)
    g.restoreGState()
    // The pupil is a nib.
    placed(g, at: P(528, 806), scale: 0.60) {
        fill(g, nibPath, outline)
        fill(g, circle(nibHole, 34), rgb(dark ? 0xFFB3E6 : 0x9FF7DA))
        fill(g, polygon([P(-3, -40), P(3, -40), P(10, -330), P(-10, -330)]), rgb(dark ? 0xFFB3E6 : 0x9FF7DA))
    }
    // Shadow of the eyelid.
    fill(g, bezier([P(150, 620), P(260, 420), P(660, 380), P(880, 600), P(900, 300), P(860, 200), P(500, 200),
                    P(200, 200), P(100, 400), P(150, 620)]), rgb(dark ? 0x1A0F45 : 0x4A3A80, 0.38))
    // Highlights.
    placed(g, at: P(410, 486), degrees: 18) { fill(g, circle(P(0, 0), 66, 88), rgb(0xFFFFFF)) }
    fill(g, circle(P(650, 742), 34, 40), rgb(0xFFFFFF))
    fill(g, circle(P(596, 800), 15), rgb(0xFFFFFF))
    g.restoreGState()

    // Lashes and eyelids.
    fill(g, bezier([P(118, 662), P(160, 330), P(640, 180), P(868, 452), P(900, 452), P(940, 430), P(968, 392),
                    P(968, 450), P(950, 492), P(918, 518), P(944, 520), P(966, 512), P(984, 498),
                    P(976, 560), P(930, 596), P(868, 590), P(690, 330), P(300, 380), P(208, 600),
                    P(180, 610), P(150, 630), P(118, 662)]), outline)
    ink(g, curve([P(852, 650), P(820, 770), P(704, 868), P(560, 870), P(470, 871), P(400, 850), P(340, 806)]),
        wide: 22, thin: 22, taper: (0.3, 0.5), least: 0.1) { _ in outline }
    ink(g, curve([P(250, 330), P(420, 210), P(680, 214), P(822, 340)]), wide: 16, thin: 16, taper: (0.4, 0.4)) { _ in
        rgb(dark ? 0x2A2050 : 0xB8705F)
    }

    // Hair, two tones.
    func lock(_ x0: Double, _ x1: Double, _ tip: CGPoint) -> CGPath {
        bezier([P(x0, -20), P(x0 + 10, tip.y * 0.45), P(tip.x + (x0 - tip.x) * 0.4, tip.y * 0.8), tip,
                P(tip.x + (x1 - tip.x) * 0.7, tip.y * 0.75), P(x1, tip.y * 0.4), P(x1, -20), P(x1, -20), P(x0, -20), P(x0, -20)])
    }
    let hair = dark ? [0x2D7FB0, 0x174C78] : [0x2FB6B0, 0x147A86]
    for (x0, x1, tip, tone) in [(-40.0, 190.0, P(96, 560), 1), (560.0, 830.0, P(640, 306), 1), (760.0, 1064.0, P(900, 372), 0),
                                (120.0, 420.0, P(216, 372), 0), (330.0, 660.0, P(392, 330), 0)] {
        let p = lock(x0, x1, tip)
        fill(g, p, rgb(hair[tone]))
        // A band of shine, zigzag at the edges, follows the head across the locks.
        g.saveGState()
        g.addPath(p); g.clip()
        var upper: [CGPoint] = [], lower: [CGPoint] = []
        for i in 0..<25 {
            let x = -40 + Double(i) * 46, d = (x - 480) / 100
            let y = 96 + d * d * 2.4, tooth = i % 2 == 0 ? 0.0 : 26.0
            upper.append(P(x, y - 22 + tooth))
            lower.append(P(x, y + 14 + tooth * 1.6))
        }
        let shine = dark ? [0x9ADCFF, 0x3F8FC4] : [0xC4FFF2, 0x45B8BC]
        fill(g, polygon(upper + lower.reversed()), rgb(shine[tone]))
        g.restoreGState()
        stroke(g, p, outline, 14)
    }
}

/// A block letter and a cursor, on a dark background in both versions, as in a terminal.
func drawTerminal(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x1A1B26, 0x0E0F15] : [0x2B2F45, 0x1A1B26], from: P(512, 0), to: P(512, side))
    let rows = ["##...##", "###..##", "####.##", "#######", "##.####", "##..###", "##...##"]
    let cell = 74.0, x0 = 142.0, y0 = 253.0
    for (j, row) in rows.enumerated() { for (i, c) in row.enumerated() where c == "#" {
        // Slightly larger than the cell, so that no seams show.
        fill(g, CGPath(rect: CGRect(x: x0 + Double(i) * cell, y: y0 + Double(j) * cell, width: cell + 0.6, height: cell + 0.6), transform: nil),
             rgb(0x9ECE6A))
    } }
    fill(g, CGPath(rect: CGRect(x: x0 + 7.6 * cell, y: y0 + 6 * cell, width: 2.4 * cell, height: cell), transform: nil), rgb(0xC0CAF5))
}

func drawRibbon(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x23264A, 0x0D0E1E] : [0x4A5BE8, 0x2A2A9C], from: P(200, 0), to: P(800, side))
    let n = curve([P(136, 768), P(226, 800), P(290, 720), P(322, 570), P(350, 440), P(352, 268), P(420, 252),
                   P(496, 236), P(518, 460), P(560, 610), P(588, 712), P(626, 782), P(678, 766),
                   P(752, 742), P(726, 520), P(756, 390), P(778, 296), P(826, 226), P(896, 250)])
    layer(g, drop: 14, blur: 40, rgb(0x05051E, 0.45)) {
        ink(g, n, wide: 166, thin: 40, angle: -38, taper: (0.17, 0.17), least: 0.05) {
            rgb(dark ? mix(0x8FA0FF, 0xFFC9A8, $0) : mix(0xFFFFFF, 0xFFD9B8, $0 * 1.3 - 0.3))
        }
    }
}

func drawPage(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x3A2A22, 0x17110F] : [0xFFB070, 0xE8604C], from: P(300, 0), to: P(700, side))
    let l = 212.0, r = 812.0, t = 132.0, b = 892.0, f = 180.0, c = 56.0
    let page = CGMutablePath()
    page.move(to: P(l + c, t)); page.addLine(to: P(r - f, t)); page.addLine(to: P(r, t + f))
    page.addArc(tangent1End: P(r, b), tangent2End: P(l, b), radius: c)
    page.addArc(tangent1End: P(l, b), tangent2End: P(l, t), radius: c)
    page.addArc(tangent1End: P(l, t), tangent2End: P(r, t), radius: c)
    page.closeSubpath()
    layer(g, drop: 22, blur: 60, rgb(0x3A0A05, 0.45)) {
        gradient(g, dark ? [0x6B5C54, 0x4A3F3A] : [0xFFFFFF, 0xFFF3E8], from: P(0, t), to: P(0, b), in: page)
    }
    let fold = CGMutablePath()
    fold.move(to: P(r - f, t)); fold.addLine(to: P(r, t + f))
    fold.addArc(tangent1End: P(r - f, t + f), tangent2End: P(r - f, t), radius: c)
    fold.closeSubpath()
    layer(g, drop: 8, blur: 24, rgb(0x3A0A05, 0.3)) { fill(g, fold, rgb(dark ? 0x94817A : 0xFFD9BE)) }
    let words = curve([P(278, 690), P(372, 690), P(478, 546), P(478, 436), P(478, 352), P(392, 352), P(392, 462),
                       P(392, 616), P(470, 744), P(556, 706), P(624, 676), P(608, 562), P(658, 562),
                       P(712, 562), P(676, 706), P(764, 676)])
    ink(g, words, wide: 74, thin: 28, taper: (0.14, 0.16)) { _ in rgb(dark ? 0xFFC896 : 0x2B2350) }
}

func drawDots(_ g: CGContext, _ dark: Bool) {
    gradient(g, dark ? [0x26282E, 0x121317] : [0xFFFFFF, 0xEEF0F5], from: P(400, 0), to: P(600, side))
    for i in 0..<7 { for j in 0..<7 {
        fill(g, circle(P(74 + Double(i) * 146, 74 + Double(j) * 146), 15), rgb(dark ? 0x5B606D : 0xB9C0CF))
    } }
    let n = curve([P(293, 731), P(293, 600), P(286, 440), P(300, 340), P(312, 254), P(394, 250), P(434, 330),
                   P(490, 442), P(534, 582), P(590, 694), P(630, 774), P(712, 770), P(724, 684),
                   P(738, 584), P(731, 424), P(731, 293)])
    layer(g, drop: 12, blur: 34, dark ? rgb(0, 0.5) : rgb(0x1B2A7A, 0.28)) {
        ink(g, n, wide: 138, thin: 96) { rgb(dark ? mix(0x5B8CFF, 0xB07CFF, $0) : mix(0x1F5BFF, 0x7A2BE0, $0)) }
    }
}

// MARK: - Output

/// Asset name (the first is the default icon) and drawing.
let icons: [(name: String, draw: (CGContext, Bool) -> Void)] = [
    ("AppIcon", drawNib), ("IconBlueprint", drawBlueprint), ("IconAnime", drawAnime), ("IconTerminal", drawTerminal),
    ("IconRibbon", drawRibbon), ("IconPage", drawPage), ("IconDots", drawDots),
]

func image(_ size: Int, gray: Bool = false, _ draw: (CGContext) -> Void) -> CGImage {
    let g = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                      space: gray ? CGColorSpace(name: CGColorSpace.genericGrayGamma2_2)! : sRGB,
                      bitmapInfo: gray ? CGImageAlphaInfo.none.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue)!
    g.interpolationQuality = .high
    draw(g)
    return g.makeImage()!
}

func write(_ image: CGImage, _ url: URL) throws {
    try NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])!.write(to: url)
}

func writeSet(_ url: URL, _ images: [(file: String, appearance: String?, image: CGImage)], icon: Bool) throws {
    try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    let entries: [[String: Any]] = images.map {
        var e: [String: Any] = ["filename": $0.file, "idiom": "universal"]
        if icon { e["platform"] = "ios"; e["size"] = "1024x1024" }
        if let a = $0.appearance { e["appearances"] = [["appearance": "luminosity", "value": a]] }
        return e
    }
    for i in images { try write(i.image, url.appendingPathComponent(i.file)) }
    try writeJSON(["images": entries], url)
}

func writeJSON(_ content: [String: Any], _ folder: URL) throws {
    var all = content
    all["info"] = ["author": "xcode", "version": 1]
    try JSONSerialization.data(withJSONObject: all, options: [.prettyPrinted, .sortedKeys])
        .write(to: folder.appendingPathComponent("Contents.json"))
}

guard CommandLine.arguments.count > 1 else { fatalError("usage: render-app-icons <Assets.xcassets> [contact-sheet.png]") }
let catalog = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: catalog, withIntermediateDirectories: true)
try writeJSON([:], catalog)

var drawn: [[CGImage]] = []
for icon in icons {
    let versions = [false, true].map { dark in
        image(Int(side)) { g in
            g.translateBy(x: 0, y: side); g.scaleBy(x: 1, y: -1)
            icon.draw(g, dark)
        }
    }
    let full = CGRect(x: 0, y: 0, width: side, height: side)
    let tinted = image(Int(side), gray: true) { $0.draw(versions[1], in: full) }
    try writeSet(catalog.appendingPathComponent("\(icon.name).appiconset"),
                 [("light.png", nil, versions[0]), ("dark.png", "dark", versions[1]), ("tinted.png", "tinted", tinted)], icon: true)
    // App icons cannot be loaded by name at run time: the picker shows these.
    let small = versions.map { v in image(256) { $0.draw(v, in: CGRect(x: 0, y: 0, width: 256, height: 256)) } }
    try writeSet(catalog.appendingPathComponent("\(icon.name)Preview.imageset"),
                 [("light.png", nil, small[0]), ("dark.png", "dark", small[1])], icon: false)
    drawn.append(versions + [tinted])
}

if CommandLine.arguments.count > 2 {
    let w = 1960, h = 1160
    let g = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: sRGB,
                      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
    g.setFillColor(rgb(0x8A8F99)); g.fill(CGRect(x: 0, y: 0, width: w, height: h))
    g.interpolationQuality = .high
    for (col, versions) in drawn.enumerated() { for (row, v) in versions.enumerated() {
        for r in [CGRect(x: 12 + col * 278, y: h - 278 * (row + 1), width: 262, height: 262),
                  CGRect(x: 30 + col * 278 + row * 84, y: 160, width: 64, height: 64)] {
            g.saveGState()
            g.addPath(CGPath(roundedRect: r, cornerWidth: r.width * 0.225, cornerHeight: r.width * 0.225, transform: nil))
            g.clip(); g.draw(v, in: r)
            g.restoreGState()
        }
    } }
    try write(g.makeImage()!, URL(fileURLWithPath: CommandLine.arguments[2]))
}
