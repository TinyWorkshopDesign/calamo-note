import Metal
import QuartzCore
import SwiftUI
import UIKit

/// Must match `Segment` in Shaders.swift (48 bytes, color at offset 32).
struct GPUSegment {
    var p0: SIMD2<Float>
    var p1: SIMD2<Float>
    var r0: Float
    var r1: Float
    var color: SIMD4<Float>
}

private final class WeakDisplayLinkTarget: NSObject {
    weak var view: MetalInkView?
    init(_ view: MetalInkView) { self.view = view }
    @objc func tick(_ link: CADisplayLink) { view?.tick(link) }
}

/// Native mode: CAMetalLayer, coalesced + predicted touches, pencil only.
/// Committed ink accumulates in an offscreen texture; each frame blits it to the
/// drawable and draws the temporary tail (prediction) and probe markers on top.
final class MetalInkView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }

    private let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState

    private var canvas: MTLTexture?
    private var canvasNeedsClear = true
    private var pendingCommitted: [InkSegment] = []
    private var tail: [InkSegment] = []
    private var needsRender = true

    private let builder = StrokeBuilder()
    private weak var activeTouch: UITouch?
    private var lastRawPoint: (Double, Double)?
    private var lastPredictedPoint: (Double, Double)?

    var probeEnabled = false {
        didSet { if probeEnabled != oldValue { needsRender = true } }
    }
    private var parity = false

    private var displayLink: CADisplayLink?
    private let hud = UILabel()

    // Stats, reset every second.
    private var statWindowStart = CACurrentMediaTime()
    private var statEvents = 0
    private var statSamples = 0
    private var statRenders = 0
    private var statPresented = 0
    private var statTicks = 0
    private var lastPredictedCount = 0
    private var lastPressure = 0.0
    private var lastAltitude = Double.pi / 2

    override init(frame: CGRect) {
        guard let device = MTLCreateSystemDefaultDevice(),
              let queue = device.makeCommandQueue(),
              let library = try? device.makeLibrary(source: inkShaderSource, options: nil)
        else { fatalError("Metal is not available") }
        self.device = device
        self.queue = queue

        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = library.makeFunction(name: "segment_vertex")
        desc.fragmentFunction = library.makeFunction(name: "segment_fragment")
        let att = desc.colorAttachments[0]!
        att.pixelFormat = .bgra8Unorm
        att.isBlendingEnabled = true
        att.sourceRGBBlendFactor = .sourceAlpha
        att.destinationRGBBlendFactor = .oneMinusSourceAlpha
        att.sourceAlphaBlendFactor = .one
        att.destinationAlphaBlendFactor = .oneMinusSourceAlpha
        pipeline = try! device.makeRenderPipelineState(descriptor: desc)

        super.init(frame: frame)

        backgroundColor = .white
        isMultipleTouchEnabled = true
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.framebufferOnly = false // we blit the canvas into the drawable
        metalLayer.isOpaque = true
        metalLayer.presentsWithTransaction = false
        metalLayer.maximumDrawableCount = 3

        hud.numberOfLines = 0
        hud.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
        hud.textColor = .darkGray
        hud.backgroundColor = UIColor.white.withAlphaComponent(0.85)
        hud.isUserInteractionEnabled = false
        hud.translatesAutoresizingMaskIntoConstraints = false
        addSubview(hud)
        NSLayoutConstraint.activate([
            hud.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            hud.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
        ])
        hud.text = "native · Metal"
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        displayLink?.invalidate()
        displayLink = nil
        guard let window else { return }
        contentScaleFactor = window.screen.nativeScale
        metalLayer.contentsScale = window.screen.nativeScale
        let link = CADisplayLink(target: WeakDisplayLinkTarget(self), selector: #selector(WeakDisplayLinkTarget.tick(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 80, maximum: 120, preferred: 120)
        link.add(to: .main, forMode: .common)
        displayLink = link
        if UserDefaults.standard.bool(forKey: "selftest") {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in self?.drawSelfTest() }
        }
    }

    /// Launch with `-selftest YES`: draws a synthetic wave with rising pressure and
    /// falling altitude through the same stroke builder, to check rendering without a pencil.
    func drawSelfTest() {
        for row in 0..<3 {
            let y0 = 200.0 + Double(row) * 150
            for i in 0...240 {
                let t = Double(i) / 240
                let s = InkSample(x: 60 + t * 600, y: y0 + sin(t * 12) * 40,
                                  pressure: t, altitude: row == 2 ? Double.pi / 2 * (1 - 0.8 * t) : Double.pi / 2)
                pendingCommitted += i == 0 ? builder.begin(s) : builder.add(s)
            }
            pendingCommitted += builder.end()
        }
        needsRender = true
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = metalLayer.contentsScale
        let size = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        if metalLayer.drawableSize != size {
            metalLayer.drawableSize = size
            canvas = nil // recreated (and cleared) at the next render
            needsRender = true
        }
    }

    func clear() {
        canvasNeedsClear = true
        pendingCommitted.removeAll()
        tail.removeAll()
        lastRawPoint = nil
        lastPredictedPoint = nil
        needsRender = true
    }

    // MARK: - Input

    private func accepts(_ touch: UITouch) -> Bool {
        #if targetEnvironment(simulator)
        return touch.type == .pencil || touch.type == .direct
        #else
        return touch.type == .pencil // fingers do nothing
        #endif
    }

    private func sample(_ t: UITouch) -> InkSample {
        let p = t.preciseLocation(in: self)
        let pressure = t.maximumPossibleForce > 0 ? Double(t.force / t.maximumPossibleForce) : 0.25
        let altitude = t.type == .pencil ? Double(t.altitudeAngle) : Double.pi / 2
        return InkSample(x: Double(p.x), y: Double(p.y), pressure: pressure, altitude: altitude)
    }

    private func ingest(_ touch: UITouch, _ event: UIEvent?, beginning: Bool) {
        let coalesced = event?.coalescedTouches(for: touch) ?? [touch]
        var samples = coalesced.map(sample)
        if samples.isEmpty { samples = [sample(touch)] }
        statEvents += 1
        statSamples += samples.count
        var rest = samples[...]
        if beginning {
            pendingCommitted += builder.begin(samples[0])
            rest = samples.dropFirst()
        }
        for s in rest { pendingCommitted += builder.add(s) }
        if let last = samples.last {
            lastRawPoint = (last.x, last.y)
            lastPressure = last.pressure
            lastAltitude = last.altitude
        }

        let predicted = (event?.predictedTouches(for: touch) ?? []).map(sample)
        lastPredictedCount = predicted.count
        lastPredictedPoint = predicted.last.map { ($0.x, $0.y) }
        tail = builder.tail(predicted: predicted)
        render()
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard activeTouch == nil, let t = touches.first(where: accepts) else { return }
        activeTouch = t
        ingest(t, event, beginning: true)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = activeTouch, touches.contains(t) else { return }
        ingest(t, event, beginning: false)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = activeTouch, touches.contains(t) else { return }
        finish(t, event)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = activeTouch, touches.contains(t) else { return }
        finish(t, event)
    }

    private func finish(_ t: UITouch, _ event: UIEvent?) {
        let samples = (event?.coalescedTouches(for: t) ?? [t]).map(sample)
        for s in samples { pendingCommitted += builder.add(s) }
        if let last = samples.last { lastRawPoint = (last.x, last.y) }
        pendingCommitted += builder.end()
        tail.removeAll()
        lastPredictedPoint = nil
        activeTouch = nil
        render()
    }

    // MARK: - Rendering

    fileprivate func tick(_ link: CADisplayLink) {
        statTicks += 1
        if needsRender || probeEnabled { render() }
        let now = CACurrentMediaTime()
        let dt = now - statWindowStart
        if dt >= 1 {
            let f = { (n: Int) in Int((Double(n) / dt).rounded()) }
            let text = String(
                format: "native · Metal\npresented %d fps · renders %d/s · vsync %d/s\nevents %d/s · samples %d/s · predicted %d\npressure %.2f · altitude %.2f",
                f(statPresented), f(statRenders), f(statTicks), f(statEvents), f(statSamples),
                lastPredictedCount, lastPressure, lastAltitude)
            hud.text = text
            print("[stats] " + text.replacingOccurrences(of: "\n", with: " | "))
            statWindowStart = now
            statEvents = 0; statSamples = 0; statRenders = 0; statPresented = 0; statTicks = 0
        }
    }

    private func gpu(_ s: InkSegment, _ color: SIMD4<Float>, _ scale: Double) -> GPUSegment {
        GPUSegment(p0: SIMD2(Float(s.x0 * scale), Float(s.y0 * scale)),
                   p1: SIMD2(Float(s.x1 * scale), Float(s.y1 * scale)),
                   r0: Float(s.r0 * scale), r1: Float(s.r1 * scale), color: color)
    }

    private func encode(_ segs: [GPUSegment], into texture: MTLTexture, load: MTLLoadAction, cb: MTLCommandBuffer) {
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = texture
        rp.colorAttachments[0].loadAction = load
        rp.colorAttachments[0].clearColor = MTLClearColor(red: 1, green: 1, blue: 1, alpha: 1)
        rp.colorAttachments[0].storeAction = .store
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        if !segs.isEmpty {
            var viewport = SIMD2<Float>(Float(texture.width), Float(texture.height))
            let buffer = device.makeBuffer(bytes: segs, length: MemoryLayout<GPUSegment>.stride * segs.count, options: .storageModeShared)
            enc.setRenderPipelineState(pipeline)
            enc.setVertexBuffer(buffer, offset: 0, index: 0)
            enc.setVertexBytes(&viewport, length: MemoryLayout<SIMD2<Float>>.size, index: 1)
            enc.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4, instanceCount: segs.count)
        }
        enc.endEncoding()
    }

    private func render() {
        guard bounds.width > 0, let drawable = metalLayer.nextDrawable() else {
            needsRender = true
            return
        }
        let target = drawable.texture
        if canvas == nil || canvas!.width != target.width || canvas!.height != target.height {
            let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: target.width, height: target.height, mipmapped: false)
            d.usage = [.renderTarget, .shaderRead]
            d.storageMode = .private
            canvas = device.makeTexture(descriptor: d)
            canvasNeedsClear = true
        }
        guard let canvas, let cb = queue.makeCommandBuffer() else { return }
        let scale = Double(metalLayer.contentsScale)
        let black = SIMD4<Float>(0, 0, 0, 1)

        if canvasNeedsClear || !pendingCommitted.isEmpty {
            encode(pendingCommitted.map { gpu($0, black, scale) }, into: canvas,
                   load: canvasNeedsClear ? .clear : .load, cb: cb)
            pendingCommitted.removeAll()
            canvasNeedsClear = false
        }

        if let blit = cb.makeBlitCommandEncoder() {
            blit.copy(from: canvas, to: target)
            blit.endEncoding()
        }

        var overlay: [GPUSegment] = []
        let tailColor = probeEnabled ? SIMD4<Float>(0.1, 0.35, 1, 1) : black
        overlay += tail.map { gpu($0, tailColor, scale) }
        if probeEnabled {
            parity.toggle()
            // Frame parity square (top-left) flips every rendered frame: count frames in slow motion.
            let sq = parity ? SIMD4<Float>(0, 0, 0, 1) : SIMD4<Float>(0.85, 0.85, 0.85, 1)
            overlay.append(gpu(InkSegment(x0: 20, y0: 20, r0: 14, x1: 20, y1: 20, r1: 14), sq, scale))
            if let (x, y) = lastRawPoint {
                overlay.append(gpu(InkSegment(x0: x, y0: y, r0: 5, x1: x, y1: y, r1: 5), SIMD4(1, 0, 0, 0.9), scale))
            }
            if let (x, y) = lastPredictedPoint {
                overlay.append(gpu(InkSegment(x0: x, y0: y, r0: 3, x1: x, y1: y, r1: 3), SIMD4(0, 0.7, 0, 0.9), scale))
            }
        }
        if !overlay.isEmpty {
            encode(overlay, into: target, load: .load, cb: cb)
        }

        #if targetEnvironment(simulator)
        statPresented += 1 // the simulator SDK has no presented handler
        #else
        drawable.addPresentedHandler { [weak self] d in
            guard d.presentedTime > 0 else { return }
            DispatchQueue.main.async { self?.statPresented += 1 }
        }
        #endif
        cb.present(drawable)
        cb.commit()
        statRenders += 1
        needsRender = false
    }

    deinit { displayLink?.invalidate() }
}

struct NativeInkView: UIViewRepresentable {
    var probe: Bool
    var clearToken: Int

    final class Coordinator { var clearToken = 0 }
    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> MetalInkView {
        context.coordinator.clearToken = clearToken
        let v = MetalInkView(frame: .zero)
        v.probeEnabled = probe
        return v
    }

    func updateUIView(_ view: MetalInkView, context: Context) {
        view.probeEnabled = probe
        if context.coordinator.clearToken != clearToken {
            context.coordinator.clearToken = clearToken
            view.clear()
        }
    }
}
