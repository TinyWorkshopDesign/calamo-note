import Foundation

// Shared stroke model. It is mirrored line for line in Web/ink.html
// (section "Stroke model"): keep the constants and steps identical.

enum InkParams {
    /// Stroke width in points at normalized pressure 0.25, pencil upright.
    static let baseWidth = 2.4
    /// Exponential smoothing factor for position (1 = no smoothing).
    static let positionSmoothing = 0.55
    /// Exponential smoothing factor for width.
    static let widthSmoothing = 0.35
}

struct InkSample {
    var x: Double
    var y: Double
    /// Normalized force, 0...1.
    var pressure: Double
    /// Pencil altitude in radians, pi/2 = perpendicular to the screen.
    var altitude: Double
}

/// A round-capped segment; radii are half widths. A zero-length segment is a dot.
struct InkSegment {
    var x0, y0, r0: Double
    var x1, y1, r1: Double
}

/// Width curve: pressure gives the main range, tilting the pencil widens the stroke.
func inkWidth(pressure: Double, altitude: Double) -> Double {
    let p = min(max(pressure, 0), 1)
    let pressureFactor = 0.25 + 1.5 * p.squareRoot()
    let a = min(max(altitude, 0), Double.pi / 2)
    let tiltFactor = 1 + 1.2 * (1 - a / (Double.pi / 2))
    return InkParams.baseWidth * pressureFactor * tiltFactor
}

/// Turns raw samples into committed segments (smoothed) and a temporary tail
/// (last smoothed point -> last raw point -> predicted points, unsmoothed).
final class StrokeBuilder {
    private var sx = 0.0, sy = 0.0, sw = 0.0
    private var lastRaw: InkSample?
    private(set) var isActive = false

    func begin(_ s: InkSample) -> [InkSegment] {
        isActive = true
        sx = s.x; sy = s.y
        sw = inkWidth(pressure: s.pressure, altitude: s.altitude)
        lastRaw = s
        return [InkSegment(x0: sx, y0: sy, r0: sw / 2, x1: sx, y1: sy, r1: sw / 2)]
    }

    func add(_ s: InkSample) -> [InkSegment] {
        guard isActive else { return [] }
        let k = InkParams.positionSmoothing
        let kw = InkParams.widthSmoothing
        let nx = sx + k * (s.x - sx)
        let ny = sy + k * (s.y - sy)
        let nw = sw + kw * (inkWidth(pressure: s.pressure, altitude: s.altitude) - sw)
        let seg = InkSegment(x0: sx, y0: sy, r0: sw / 2, x1: nx, y1: ny, r1: nw / 2)
        sx = nx; sy = ny; sw = nw
        lastRaw = s
        return [seg]
    }

    /// Closes the stroke at the last raw point so it ends where the pen lifted.
    func end() -> [InkSegment] {
        guard isActive, let raw = lastRaw else { return [] }
        isActive = false
        lastRaw = nil
        return [InkSegment(x0: sx, y0: sy, r0: sw / 2, x1: raw.x, y1: raw.y, r1: sw / 2)]
    }

    /// Temporary tail drawn on top of the committed ink and replaced on the next event.
    func tail(predicted: [InkSample]) -> [InkSegment] {
        guard isActive, let raw = lastRaw else { return [] }
        var out: [InkSegment] = []
        var px = sx, py = sy
        for p in [raw] + predicted {
            out.append(InkSegment(x0: px, y0: py, r0: sw / 2, x1: p.x, y1: p.y, r1: sw / 2))
            px = p.x; py = p.y
        }
        return out
    }

    var lastRawPoint: (Double, Double)? { lastRaw.map { ($0.x, $0.y) } }
}
