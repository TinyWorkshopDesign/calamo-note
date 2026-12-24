import QuartzCore
import SwiftUI
import UIKit

/// The upper half of an iPhone Duo used as a small laptop: the page as it is being written on
/// the canvas in the lower half, and which part of it is there. A tap or a drag moves that part.
/// The canvas draws it (`CanvasView.overview`), with the ink it has already.
final class OverviewView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    weak var canvas: CanvasView?
    let renderer = Renderer()

    override init(frame: CGRect) {
        super.init(frame: frame)
        metalLayer.device = renderer?.device
        metalLayer.pixelFormat = Renderer.colorFormat
        metalLayer.framebufferOnly = true
        metalLayer.isOpaque = true
        addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(touched(_:))))
        addGestureRecognizer(UIPanGestureRecognizer(target: self, action: #selector(touched(_:))))
        isAccessibilityElement = true
        accessibilityLabel = loc("Page")
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = window?.windowScene?.screen.nativeScale ?? traitCollection.displayScale
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: max(1, bounds.width * scale), height: max(1, bounds.height * scale))
        canvas?.setNeedsRender()
    }

    @objc private func touched(_ g: UIGestureRecognizer) {
        if let pan = g as? UIPanGestureRecognizer {
            canvas?.moveBy(overview: pan.translation(in: self))
            pan.setTranslation(.zero, in: self)
        } else {
            canvas?.moveTo(overview: g.location(in: self))
        }
    }
}

struct Overview: UIViewRepresentable {
    let controller: CanvasController

    func makeUIView(context: Context) -> OverviewView {
        let view = OverviewView(frame: .zero)
        view.canvas = controller.canvas
        controller.canvas?.overview = view
        return view
    }

    func updateUIView(_ view: OverviewView, context: Context) {}
}
