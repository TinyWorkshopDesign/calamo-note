import Metal

/// Procedural paper tooth: a tileable height map whose values are equalized to
/// a uniform distribution, so the pencil shader's coverage maps linearly to the
/// fraction of paper that catches graphite.
enum PaperTexture {
    static let size = 512

    static func make(device: MTLDevice) -> MTLTexture? {
        let n = size
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r8Unorm, width: n, height: n, mipmapped: false)
        d.usage = .shaderRead
        guard let texture = device.makeTexture(descriptor: d) else { return nil }
        texture.replace(region: MTLRegionMake2D(0, 0, n, n), mipmapLevel: 0, withBytes: heights, bytesPerRow: n)
        return texture
    }

    /// Generated once per launch, shared by every renderer.
    private static let heights: [UInt8] = generate()

    private static func generate() -> [UInt8] {
        let n = size
        var rng = SplitMix64(seed: 0x6E6F746174696F6E)
        var height = [Float](repeating: 0, count: n * n)

        // Tileable value noise: lattice of `cells` x `cells` random values,
        // smoothly interpolated with wrap-around. `stretch` > 1 elongates the
        // grain horizontally, like paper fibres.
        func addNoise(cells: Int, stretch: Int, amplitude: Float) {
            let cx = max(1, cells / stretch), cy = cells
            var lattice = [Float](repeating: 0, count: cx * cy)
            for i in lattice.indices { lattice[i] = Float(rng.next() >> 40) / Float(1 << 24) }
            for y in 0..<n {
                let fy = Float(y) * Float(cy) / Float(n)
                let y0 = Int(fy) % cy, y1 = (y0 + 1) % cy
                var ty = fy - Float(Int(fy))
                ty = ty * ty * (3 - 2 * ty)
                for x in 0..<n {
                    let fx = Float(x) * Float(cx) / Float(n)
                    let x0 = Int(fx) % cx, x1 = (x0 + 1) % cx
                    var tx = fx - Float(Int(fx))
                    tx = tx * tx * (3 - 2 * tx)
                    let a = lattice[y0 * cx + x0] + (lattice[y0 * cx + x1] - lattice[y0 * cx + x0]) * tx
                    let b = lattice[y1 * cx + x0] + (lattice[y1 * cx + x1] - lattice[y1 * cx + x0]) * tx
                    height[y * n + x] += amplitude * (a + (b - a) * ty)
                }
            }
        }
        // Mostly fine tooth (1-2 texels, about 0.4-0.8 pt) so graphite breaks
        // up into speckle rather than blotches; a little fibre and mottling.
        addNoise(cells: 512, stretch: 1, amplitude: 1.0)
        addNoise(cells: 256, stretch: 1, amplitude: 0.8)
        addNoise(cells: 256, stretch: 4, amplitude: 0.3)  // fibres
        addNoise(cells: 64, stretch: 1, amplitude: 0.2)
        addNoise(cells: 16, stretch: 1, amplitude: 0.12)

        // Equalize: replace each value by its rank.
        let order = height.indices.sorted { height[$0] < height[$1] }
        var bytes = [UInt8](repeating: 0, count: n * n)
        for (rank, i) in order.enumerated() {
            bytes[i] = UInt8(min(255, rank * 256 / (n * n)))
        }
        return bytes
    }
}

/// Small deterministic random generator (the paper looks the same everywhere).
struct SplitMix64 {
    var state: UInt64
    init(seed: UInt64) { state = seed }
    mutating func next() -> UInt64 {
        state &+= 0x9E3779B97F4A7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58476D1CE4E5B9
        z = (z ^ (z >> 27)) &* 0x94D049BB133111EB
        return z ^ (z >> 31)
    }
}
