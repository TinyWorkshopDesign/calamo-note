import Metal
import NotationCoreFFI
import QuartzCore

// Shader source compiled at runtime (device.makeLibrary(source:)) so the build
// does not need Xcode's separately downloaded Metal toolchain.
private let shaderSource = """
#include <metal_stdlib>
using namespace metal;

// Must match NtVertex (core/notation-ffi/include/notation_core.h).
struct VertexIn {
    float2 position [[attribute(0)]];
    float depth [[attribute(1)]];
    float4 color [[attribute(2)]];
    uint material [[attribute(3)]];
    float edge [[attribute(4)]];
    float texture_scale [[attribute(5)]];
};

struct Uniforms {
    float4 transform;   // see to_pixels
    float2 viewport;    // drawable size in pixels
    float2 unused;
};

// xy: scale and rotation (scale * cos, scale * sin), zw: offset.
static float2 to_pixels(float2 p, float4 t) {
    return float2(p.x * t.x - p.y * t.y, p.x * t.y + p.y * t.x) + t.zw;
}

struct VertexOut {
    float4 position [[position]];
    float4 color;
    float2 page;            // position in page points, for paper-fixed textures
    float edge;             // 0 centre line, +-1 stroke edges
    float texture_scale [[flat]];
    uint material [[flat]];
};

vertex VertexOut mesh_vertex(VertexIn in [[stage_in]], constant Uniforms &u [[buffer(1)]]) {
    float2 px = to_pixels(in.position, u.transform);
    VertexOut o;
    o.position = float4(px.x / u.viewport.x * 2.0 - 1.0, 1.0 - px.y / u.viewport.y * 2.0, in.depth, 1.0);
    o.color = in.color;
    o.page = in.position;
    o.edge = in.edge;
    o.texture_scale = in.texture_scale;
    o.material = in.material;
    return o;
}

// Textured quad (imported document pages): `rect` = x, y, width, height in page points.
struct QuadOut {
    float4 position [[position]];
    float2 uv;
};

vertex QuadOut quad_vertex(uint vid [[vertex_id]], constant float4 &rect [[buffer(0)]], constant Uniforms &u [[buffer(1)]]) {
    float2 uv = float2(float(vid & 1), float(vid >> 1));
    float2 px = to_pixels(rect.xy + uv * rect.zw, u.transform);
    QuadOut o;
    o.position = float4(px.x / u.viewport.x * 2.0 - 1.0, 1.0 - px.y / u.viewport.y * 2.0, 0.9999, 1.0);
    o.uv = uv;
    return o;
}

fragment float4 quad_fragment(QuadOut in [[stage_in]], texture2d<float> image [[texture(0)]]) {
    constexpr sampler s(address::clamp_to_edge, filter::linear);
    return image.sample(s, in.uv);
}

// Page points covered by one tile of the paper texture.
constant float PAPER_TILE = 192.0;

fragment float4 mesh_fragment(VertexOut in [[stage_in]], texture2d<float> paper [[texture(0)]]) {
    float4 c = in.color;
    if (in.material == 1) {
        // Graphite on paper. `paper` is the height of the paper's tooth with a
        // uniform distribution; the lead only touches the tooth above
        // 1 - coverage, so light pressure catches the peaks and firm pressure
        // fills the valleys. Under the grain lies an even film, that keeps the
        // centre legible; both fade out to nothing at the edges.
        constexpr sampler s(address::repeat, filter::linear);
        float2 uv = in.page / (PAPER_TILE * in.texture_scale);
        float h = paper.sample(s, uv, level(0)).r;
        float fade = 1.0 - smoothstep(0.0, 1.0, abs(in.edge));
        float coverage = c.a * mix(0.5, 1.0, fade);
        float threshold = 1.0 - coverage;
        // Soft: the tooth shades the line, it does not break it into dots.
        float w = max(fwidth(h) * 0.75, 0.24);
        float grain = smoothstep(threshold - w, threshold + w, h);
        // Zoomed out the tooth is smaller than a pixel: show its average instead.
        float texelsPerPixel = length(fwidth(uv)) * float(paper.get_width());
        grain = mix(grain, coverage, saturate((texelsPerPixel - 1.6) / 2.0));
        return float4(c.rgb, mix(grain, c.a, 0.35) * fade * 0.95);
    }
    return c;
}
"""

struct Uniforms {
    var transform: SIMD4<Float>
    var viewport: SIMD2<Float>
    var unused: SIMD2<Float> = .zero
}

/// Maps page points to pixels: scaled, turned (clockwise), then moved.
struct PagePlacement {
    /// (scale · cos, scale · sin)
    var turn: SIMD2<Float>
    var offset: SIMD2<Float>

    init(scale: Float, offset: SIMD2<Float>) {
        turn = SIMD2(scale, 0)
        self.offset = offset
    }

    func pixel(_ p: SIMD2<Float>) -> SIMD2<Float> {
        SIMD2(p.x * turn.x - p.y * turn.y, p.x * turn.y + p.y * turn.x) + offset
    }

    /// The same place for content that is itself turned by `angle` and scaled:
    /// its point `from` lands on the point `to` of the page.
    func turned(by angle: CGFloat, scale: CGFloat = 1, from: CGPoint, to: CGPoint) -> PagePlacement {
        let c = Float(cos(angle) * scale), s = Float(sin(angle) * scale)
        var out = self
        out.turn = SIMD2(turn.x * c - turn.y * s, turn.y * c + turn.x * s)
        out.offset = .zero
        out.offset = pixel(SIMD2(Float(to.x), Float(to.y))) - out.pixel(SIMD2(Float(from.x), Float(from.y)))
        return out
    }
}

/// A mesh uploaded to the GPU.
final class GPUMesh {
    let vertices: MTLBuffer
    let indices: MTLBuffer
    let indexCount: Int

    init?(_ mesh: CoreMesh, device: MTLDevice) {
        guard !mesh.isEmpty, let vb = mesh.vertexBytes, let ib = mesh.indexBytes,
              let v = device.makeBuffer(bytes: vb, length: mesh.vertexCount * CoreMesh.vertexStride, options: .storageModeShared),
              let i = device.makeBuffer(bytes: ib, length: mesh.indexCount * 4, options: .storageModeShared)
        else { return nil }
        vertices = v
        indices = i
        indexCount = mesh.indexCount
    }

    /// Filled rectangles, each with its color (0xRRGGBBAA).
    init?(rects: [(rect: CGRect, color: UInt32)], device: MTLDevice) {
        var vs: [NtVertex] = [], ix: [UInt32] = []
        for (r, color) in rects {
            let n = UInt32(vs.count)
            for p in [(r.minX, r.minY), (r.maxX, r.minY), (r.minX, r.maxY), (r.maxX, r.maxY)] {
                vs.append(NtVertex(x: Float(p.0), y: Float(p.1), z: 0, color: color.byteSwapped, material: 0, edge: 0, texture_scale: 1))
            }
            ix += [n, n + 1, n + 2, n + 1, n + 3, n + 2]
        }
        guard !ix.isEmpty,
              let v = device.makeBuffer(bytes: vs, length: vs.count * MemoryLayout<NtVertex>.stride, options: .storageModeShared),
              let i = device.makeBuffer(bytes: ix, length: ix.count * 4, options: .storageModeShared)
        else { return nil }
        vertices = v
        indices = i
        indexCount = ix.count
    }
}

/// What every renderer has in common: made once, as compiling the shaders and growing the
/// paper take a while.
private struct Pipelines {
    static let shared = Pipelines()

    let device: MTLDevice
    let sampleCount: Int
    let flat: MTLRenderPipelineState
    let ink: MTLRenderPipelineState
    let quad: MTLRenderPipelineState
    /// For textures with transparency (premultiplied).
    let overlay: MTLRenderPipelineState
    let noDepth: MTLDepthStencilState
    let depthLess: MTLDepthStencilState
    /// Paper tooth heights for the pencil (see `PaperTexture`).
    let paper: MTLTexture

    init?() {
        guard let device = MTLCreateSystemDefaultDevice(),
              let library = try? device.makeLibrary(source: shaderSource, options: nil)
        else { return nil }
        self.device = device
        let samples = device.supportsTextureSampleCount(4) ? 4 : 1
        sampleCount = samples

        let vd = MTLVertexDescriptor()
        vd.attributes[0].format = .float2
        vd.attributes[0].offset = 0
        vd.attributes[1].format = .float
        vd.attributes[1].offset = 8
        vd.attributes[2].format = .uchar4Normalized
        vd.attributes[2].offset = 12
        vd.attributes[3].format = .uint
        vd.attributes[3].offset = 16
        vd.attributes[4].format = .float
        vd.attributes[4].offset = 20
        vd.attributes[5].format = .float
        vd.attributes[5].offset = 24
        for i in 0..<6 { vd.attributes[i].bufferIndex = 0 }
        vd.layouts[0].stride = CoreMesh.vertexStride

        func pipeline() -> MTLRenderPipelineState? {
            let d = MTLRenderPipelineDescriptor()
            d.vertexFunction = library.makeFunction(name: "mesh_vertex")
            d.fragmentFunction = library.makeFunction(name: "mesh_fragment")
            d.vertexDescriptor = vd
            d.rasterSampleCount = samples
            d.depthAttachmentPixelFormat = Renderer.depthFormat
            let a = d.colorAttachments[0]!
            a.pixelFormat = Renderer.colorFormat
            a.isBlendingEnabled = true
            a.sourceRGBBlendFactor = .sourceAlpha
            a.destinationRGBBlendFactor = .oneMinusSourceAlpha
            a.sourceAlphaBlendFactor = .one
            a.destinationAlphaBlendFactor = .oneMinusSourceAlpha
            return try? device.makeRenderPipelineState(descriptor: d)
        }
        guard let flat = pipeline(), let ink = pipeline() else { return nil }
        self.flat = flat
        self.ink = ink
        let qd = MTLRenderPipelineDescriptor()
        qd.vertexFunction = library.makeFunction(name: "quad_vertex")
        qd.fragmentFunction = library.makeFunction(name: "quad_fragment")
        qd.rasterSampleCount = samples
        qd.depthAttachmentPixelFormat = Renderer.depthFormat
        qd.colorAttachments[0].pixelFormat = Renderer.colorFormat
        guard let quad = try? device.makeRenderPipelineState(descriptor: qd) else { return nil }
        self.quad = quad
        let qa = qd.colorAttachments[0]!
        qa.isBlendingEnabled = true
        qa.sourceRGBBlendFactor = .one
        qa.destinationRGBBlendFactor = .oneMinusSourceAlpha
        qa.sourceAlphaBlendFactor = .one
        qa.destinationAlphaBlendFactor = .oneMinusSourceAlpha
        guard let overlay = try? device.makeRenderPipelineState(descriptor: qd) else { return nil }
        self.overlay = overlay

        let nd = MTLDepthStencilDescriptor()
        nd.depthCompareFunction = .always
        nd.isDepthWriteEnabled = false
        let ld = MTLDepthStencilDescriptor()
        ld.depthCompareFunction = .less
        ld.isDepthWriteEnabled = true
        guard let n = device.makeDepthStencilState(descriptor: nd),
              let l = device.makeDepthStencilState(descriptor: ld) else { return nil }
        guard let paperTexture = PaperTexture.make(device: device) else { return nil }
        paper = paperTexture
        noDepth = n
        depthLess = l
    }
}

/// Pipelines and render targets. Meshes are drawn with 4x MSAA; ink uses a
/// depth test so overlapping triangles of one stroke never blend twice.
final class Renderer {
    let device: MTLDevice
    let queue: MTLCommandQueue
    let sampleCount: Int
    private let flatPipeline: MTLRenderPipelineState
    private let inkPipeline: MTLRenderPipelineState
    private let quadPipeline: MTLRenderPipelineState
    /// For textures with transparency (premultiplied).
    private let overlayPipeline: MTLRenderPipelineState
    private let noDepth: MTLDepthStencilState
    private let depthLess: MTLDepthStencilState
    /// Paper tooth heights for the pencil (see `PaperTexture`).
    private let paper: MTLTexture
    private var msaaTexture: MTLTexture?
    private var depthTexture: MTLTexture?

    static let colorFormat = MTLPixelFormat.bgra8Unorm
    static let depthFormat = MTLPixelFormat.depth32Float

    init?() {
        // A queue of its own: the pictures of the list do not hold up the page.
        guard let p = Pipelines.shared, let queue = p.device.makeCommandQueue() else { return nil }
        (device, self.queue, sampleCount) = (p.device, queue, p.sampleCount)
        (flatPipeline, inkPipeline, quadPipeline, overlayPipeline) = (p.flat, p.ink, p.quad, p.overlay)
        (noDepth, depthLess, paper) = (p.noDepth, p.depthLess, p.paper)
    }

    /// Makes ready what the first renderer would wait for. Call off the main thread.
    static func prepare() { _ = Pipelines.shared }

    private func ensureTargets(width: Int, height: Int) {
        if let t = depthTexture, t.width == width, t.height == height { return }
        #if targetEnvironment(simulator)
        let transient = MTLStorageMode.private
        #else
        let transient = MTLStorageMode.memoryless
        #endif
        let depth = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: Renderer.depthFormat, width: width, height: height, mipmapped: false)
        depth.textureType = sampleCount > 1 ? .type2DMultisample : .type2D
        depth.sampleCount = sampleCount
        depth.usage = .renderTarget
        depth.storageMode = transient
        depthTexture = device.makeTexture(descriptor: depth)
        if sampleCount > 1 {
            let color = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: Renderer.colorFormat, width: width, height: height, mipmapped: false)
            color.textureType = .type2DMultisample
            color.sampleCount = sampleCount
            color.usage = .renderTarget
            color.storageMode = transient
            msaaTexture = device.makeTexture(descriptor: color)
        } else {
            msaaTexture = nil
        }
    }

    /// Starts a frame into `drawable`, cleared to `clear`.
    func beginFrame(drawable: CAMetalDrawable, clear: MTLClearColor) -> Frame? {
        beginFrame(target: drawable.texture, drawable: drawable, clear: clear)
    }

    /// Starts a frame into any render target (offscreen when `drawable` is nil).
    func beginFrame(target: MTLTexture, drawable: CAMetalDrawable?, clear: MTLClearColor) -> Frame? {
        ensureTargets(width: target.width, height: target.height)
        guard let cb = queue.makeCommandBuffer() else { return nil }
        let rp = MTLRenderPassDescriptor()
        let c = rp.colorAttachments[0]!
        if let msaa = msaaTexture {
            c.texture = msaa
            c.resolveTexture = target
            c.storeAction = .multisampleResolve
        } else {
            c.texture = target
            c.storeAction = .store
        }
        c.loadAction = .clear
        c.clearColor = clear
        rp.depthAttachment.texture = depthTexture
        rp.depthAttachment.loadAction = .clear
        rp.depthAttachment.clearDepth = 1
        rp.depthAttachment.storeAction = .dontCare
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return nil }
        let viewport = SIMD2<Float>(Float(target.width), Float(target.height))
        return Frame(renderer: self, commandBuffer: cb, encoder: enc, drawable: drawable, viewport: viewport)
    }

    final class Frame {
        let renderer: Renderer
        let commandBuffer: MTLCommandBuffer
        let encoder: MTLRenderCommandEncoder
        let drawable: CAMetalDrawable?
        let viewport: SIMD2<Float>

        init(renderer: Renderer, commandBuffer: MTLCommandBuffer, encoder: MTLRenderCommandEncoder, drawable: CAMetalDrawable?, viewport: SIMD2<Float>) {
            self.renderer = renderer
            self.commandBuffer = commandBuffer
            self.encoder = encoder
            self.drawable = drawable
            self.viewport = viewport
        }

        /// Pixel scissor rectangle, clamped to the drawable.
        func setScissor(x: Double, y: Double, width: Double, height: Double) {
            let x0 = max(0, min(Double(viewport.x), x.rounded(.down)))
            let y0 = max(0, min(Double(viewport.y), y.rounded(.down)))
            let x1 = max(x0, min(Double(viewport.x), (x + width).rounded(.up)))
            let y1 = max(y0, min(Double(viewport.y), (y + height).rounded(.up)))
            encoder.setScissorRect(MTLScissorRect(x: Int(x0), y: Int(y0), width: Int(x1 - x0), height: Int(y1 - y0)))
        }

        func resetScissor() {
            encoder.setScissorRect(MTLScissorRect(x: 0, y: 0, width: Int(viewport.x), height: Int(viewport.y)))
        }

        func draw(_ mesh: GPUMesh, scale: Float, offset: SIMD2<Float>, ink: Bool) {
            draw(mesh, at: PagePlacement(scale: scale, offset: offset), ink: ink)
        }

        /// Draws a mesh given in page points.
        func draw(_ mesh: GPUMesh, at place: PagePlacement, ink: Bool) {
            encoder.setRenderPipelineState(ink ? renderer.inkPipeline : renderer.flatPipeline)
            encoder.setDepthStencilState(ink ? renderer.depthLess : renderer.noDepth)
            var u = Uniforms(transform: SIMD4(lowHalf: place.turn, highHalf: place.offset), viewport: viewport)
            encoder.setVertexBuffer(mesh.vertices, offset: 0, index: 0)
            encoder.setVertexBytes(&u, length: MemoryLayout<Uniforms>.stride, index: 1)
            encoder.setFragmentTexture(renderer.paper, index: 0)
            encoder.drawIndexedPrimitives(type: .triangle, indexCount: mesh.indexCount, indexType: .uint32, indexBuffer: mesh.indices, indexBufferOffset: 0)
        }

        /// Draws a texture over `rect` (page points); `overlay` if parts of it are transparent.
        func drawTexture(_ texture: MTLTexture, rect: CGRect, at place: PagePlacement, overlay: Bool = false) {
            encoder.setRenderPipelineState(overlay ? renderer.overlayPipeline : renderer.quadPipeline)
            encoder.setDepthStencilState(renderer.noDepth)
            var r = SIMD4<Float>(Float(rect.minX), Float(rect.minY), Float(rect.width), Float(rect.height))
            var u = Uniforms(transform: SIMD4(lowHalf: place.turn, highHalf: place.offset), viewport: viewport)
            encoder.setVertexBytes(&r, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
            encoder.setVertexBytes(&u, length: MemoryLayout<Uniforms>.stride, index: 1)
            encoder.setFragmentTexture(texture, index: 0)
            encoder.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        }

        func commit() {
            encoder.endEncoding()
            if let drawable { commandBuffer.present(drawable) }
            commandBuffer.commit()
        }

        func commitAndWait() {
            commit()
            commandBuffer.waitUntilCompleted()
        }
    }
}
