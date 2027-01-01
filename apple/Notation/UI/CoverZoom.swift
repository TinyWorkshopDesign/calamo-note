import SwiftUI

/// A cover shown large over everything else.
struct ZoomedCover: Identifiable {
    let id = UUID()
    var cover: CoverInfo
    var title: String
    var notebook: String?
    var photo: CoverPhoto?

    /// Design and color, e.g. "Yagasuri · Indigo".
    var name: String {
        guard let design = Covers.design(cover.design) else { return cover.isPhoto ? loc("Photo") : "" }
        let variant = design.variants.first { $0.color == cover.color } ?? design.variants.first
        return design.variants.count > 1 ? [design.name, variant?.name].compactMap { $0 }.joined(separator: " · ") : design.name
    }
}

extension View {
    /// Long press, or right click with a mouse.
    func onEnlarge(_ action: @escaping () -> Void) -> some View {
        gesture(LongPress(action: action))
            .gesture(SecondaryClick(action: action))
            .accessibilityAction(named: "Enlarge", action)
    }

    /// Shows the cover large while there is one.
    func coverZoom(_ zoomed: Binding<ZoomedCover?>) -> some View {
        // Without the sliding of full screen covers: the view fades by itself.
        fullScreenCover(item: zoomed) { cover in
            CoverZoomView(zoomed: cover) {
                var still = Transaction()
                still.disablesAnimations = true
                withTransaction(still) { zoomed.wrappedValue = nil }
            }
            .presentationBackground(.clear)
        }
        .transaction(value: zoomed.wrappedValue?.id) { $0.disablesAnimations = true }
    }
}

private struct LongPress: UIGestureRecognizerRepresentable {
    var action: () -> Void

    func makeUIGestureRecognizer(context: Context) -> UILongPressGestureRecognizer {
        let g = UILongPressGestureRecognizer()
        g.minimumPressDuration = 0.4
        return g
    }

    func handleUIGestureRecognizerAction(_ g: UILongPressGestureRecognizer, context: Context) {
        if g.state == .began { action() }
    }
}

private struct SecondaryClick: UIGestureRecognizerRepresentable {
    var action: () -> Void

    func makeUIGestureRecognizer(context: Context) -> UITapGestureRecognizer {
        let g = UITapGestureRecognizer()
        g.buttonMaskRequired = .secondary
        return g
    }

    func handleUIGestureRecognizerAction(_ g: UITapGestureRecognizer, context: Context) {
        if g.state == .ended { action() }
    }
}

private struct CoverZoomView: View {
    var zoomed: ZoomedCover
    var close: () -> Void
    @State private var shown = false

    var body: some View {
        GeometryReader { geo in
            let width = min(geo.size.width * 0.8, geo.size.height * 0.8 * Covers.aspectRatio, 540)
            VStack(spacing: 20) {
                CoverView(cover: zoomed.cover, title: zoomed.title, notebook: zoomed.notebook, photo: zoomed.photo,
                          width: width, sketchFirst: true)
                Text(zoomed.name).appFont(.headline)
            }
            .scaleEffect(shown ? 1 : 0.85)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background { Rectangle().fill(.regularMaterial).ignoresSafeArea() }
        .opacity(shown ? 1 : 0)
        .contentShape(Rectangle())
        .onTapGesture(perform: hide)
        .gesture(SecondaryClick(action: hide))
        .background {
            Button("Close", action: hide).keyboardShortcut(.cancelAction).opacity(0).accessibilityHidden(true)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Enlarged cover, \(zoomed.name)")
        .accessibilityIdentifier("enlargedCover")
        .accessibilityAddTraits(.isButton)
        .accessibilityAction(.escape, hide)
        .onAppear { withAnimation(.snappy(duration: 0.25)) { shown = true } }
    }

    private func hide() {
        withAnimation(.easeOut(duration: 0.18)) { shown = false } completion: { close() }
    }
}
