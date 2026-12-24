import SwiftUI
import VisionKit

/// The system's document camera: finds the edges of the sheets, straightens them
/// and collects several pages.
struct DocumentCamera: UIViewControllerRepresentable {
    /// Called when the user saves or cancels (nil) or the camera fails. The
    /// receiver dismisses the camera.
    var onFinish: (Result<VNDocumentCameraScan?, Error>) -> Void

    /// False without a camera (simulator).
    static var isSupported: Bool { VNDocumentCameraViewController.isSupported }

    final class Coordinator: NSObject, VNDocumentCameraViewControllerDelegate {
        var onFinish: (Result<VNDocumentCameraScan?, Error>) -> Void
        init(_ onFinish: @escaping (Result<VNDocumentCameraScan?, Error>) -> Void) { self.onFinish = onFinish }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            onFinish(.success(scan.pageCount > 0 ? scan : nil))
        }

        func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) { onFinish(.success(nil)) }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) {
            onFinish(.failure(error))
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(onFinish) }

    func makeUIViewController(context: Context) -> VNDocumentCameraViewController {
        let camera = VNDocumentCameraViewController()
        camera.delegate = context.coordinator
        return camera
    }

    func updateUIViewController(_ camera: VNDocumentCameraViewController, context: Context) {}
}

extension View {
    /// Shows the document camera; `onScan` gets a temporary PDF of the pages (and
    /// deletes its folder) once the camera is gone.
    func documentCamera(isPresented: Binding<Bool>, busy: Binding<Bool>, onError: @escaping (String) -> Void,
                        onScan: @escaping @MainActor (URL) async -> Void) -> some View {
        modifier(DocumentCameraModifier(isPresented: isPresented, busy: busy, onError: onError, onScan: onScan))
    }
}

private struct DocumentCameraModifier: ViewModifier {
    @Binding var isPresented: Bool
    /// Pages are being saved and imported.
    @Binding var busy: Bool
    var onError: (String) -> Void
    var onScan: @MainActor (URL) async -> Void
    @State private var result: Result<VNDocumentCameraScan?, Error>?

    func body(content: Content) -> some View {
        content.fullScreenCover(isPresented: $isPresented, onDismiss: finish) {
            DocumentCamera {
                result = $0
                isPresented = false
            }
            .ignoresSafeArea()
        }
    }

    private func finish() {
        let result = result
        self.result = nil
        switch result {
        case .success(let scan?):
            busy = true
            Task { @MainActor in
                defer { busy = false }
                do {
                    let pdf = try await Task.detached(priority: .userInitiated) {
                        try ScanDocument.makePDF(pages: scan.pageCount) { scan.imageOfPage(at: $0) }
                    }.value
                    await onScan(pdf)
                    try? FileManager.default.removeItem(at: pdf.deletingLastPathComponent())
                } catch {
                    onError(error.localizedDescription)
                }
            }
        case .failure(let error):
            onError(loc("The camera is not available: \(error.localizedDescription) Camera access can be changed in Settings > Apps > Calamo Note."))
        case .success(nil), nil:
            break
        }
    }
}
