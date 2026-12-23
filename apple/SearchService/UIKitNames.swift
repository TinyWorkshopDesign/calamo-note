import AppKit
import ImageIO
import UniformTypeIdentifiers

// The service is made of the same files as the app, but without UIKit: these are the few
// names of it that those files use.

typealias UIFont = NSFont
typealias UIColor = NSColor
typealias UIFontDescriptor = NSFontDescriptor

extension NSFont {
    static var familyNames: [String] { NSFontManager.shared.availableFontFamilies }

    var lineHeight: CGFloat { ascender - descender + leading }

    static func fontNames(forFamilyName family: String) -> [String] {
        (NSFontManager.shared.availableMembers(ofFontFamily: family) ?? []).compactMap { $0.first as? String }
    }
}

extension NSFontDescriptor.SymbolicTraits {
    static let traitItalic = italic
    static let traitCondensed = condensed
    static let traitExpanded = expanded
}

/// A picture of pixels.
final class UIImage: NSObject, @unchecked Sendable {
    enum Orientation { case up }

    let cgImage: CGImage?

    init(cgImage: CGImage, scale: CGFloat = 1, orientation: Orientation = .up) { self.cgImage = cgImage }

    func jpegData(compressionQuality: CGFloat) -> Data? {
        let data = NSMutableData()
        guard let cgImage, let to = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(to, cgImage, [kCGImageDestinationLossyCompressionQuality: compressionQuality] as CFDictionary)
        return CGImageDestinationFinalize(to) ? data as Data : nil
    }
}

func UIGraphicsPushContext(_ context: CGContext) {
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
}

func UIGraphicsPopContext() { NSGraphicsContext.restoreGraphicsState() }

/// The service is never in front nor in the background.
@MainActor
final class UIApplication {
    enum State { case active, background }

    static let shared = UIApplication()
    let applicationState = State.active
    nonisolated static let willTerminateNotification = NSApplication.willTerminateNotification
    nonisolated static let didEnterBackgroundNotification = Notification.Name("notation.never")
}

/// Secure notes are never open here.
@MainActor
final class LeavingWatch {
    var isNeeded: () -> Bool = { false }
    var isSeen: () -> Bool = { false }
    var lock: () -> Void = {}
    var returned: () -> Void = {}
    var isAsking = false
}
