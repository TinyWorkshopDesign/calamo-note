import SwiftUI

/// A typeface for the app's own text: one of the system's designs or a family
/// installed with it. Stored as text.
struct AppFont: RawRepresentable, Hashable, Identifiable {
    var rawValue: String
    var id: String { rawValue }

    static let system = AppFont(rawValue: "")
    static let rounded = AppFont(rawValue: "rounded")
    static let serif = AppFont(rawValue: "serif")
    static let monospaced = AppFont(rawValue: "monospaced")
    /// Folders only: whatever the interface has.
    static let sameAsInterface = AppFont(rawValue: "interface")

    var name: String {
        switch self {
        case .system: return loc("System")
        case .rounded: return loc("System Rounded")
        case .serif: return loc("System Serif")
        case .monospaced: return loc("System Monospaced")
        case .sameAsInterface: return loc("Same as Interface")
        default: return rawValue
        }
    }

    /// nil for a family.
    private var design: UIFontDescriptor.SystemDesign? {
        switch self {
        case .system, .sameAsInterface: return .default
        case .rounded: return .rounded
        case .serif: return .serif
        case .monospaced: return .monospaced
        // A family this system does not have.
        default: return Self.families.contains(rawValue) ? nil : .default
        }
    }

    /// For text that takes its size from the system (section titles and the like).
    var swiftUIDesign: Font.Design? {
        switch self {
        case .rounded: return .rounded
        case .serif: return .serif
        case .monospaced: return .monospaced
        default: return nil
        }
    }

    // MARK: - Choices

    private static let families = Set(UIFont.familyNames)

    static let designs = [system, rounded, serif, monospaced]
    /// Families that read well in short labels, from plain to handwritten.
    static let suggested = ["Avenir Next", "Helvetica Neue", "Gill Sans", "Optima", "Futura", "Georgia", "Palatino", "Baskerville", "Charter",
                            "Didot", "Hiragino Mincho ProN", "American Typewriter", "Noteworthy", "Bradley Hand", "Chalkboard SE", "Marker Felt"]
        .filter { families.contains($0) }.map { AppFont(rawValue: $0) }
    /// The others, without those made of pictures.
    static let others = families.subtracting(suggested.map(\.rawValue))
        .filter { name in !name.hasPrefix(".") && !["Dingbats", "Ornaments", "Emoji", "Braille", "Symbol"].contains { name.contains($0) } }
        .sorted { $0.localizedStandardCompare($1) == .orderedAscending }.map { AppFont(rawValue: $0) }

    // MARK: - Fonts

    func font(size: CGFloat, weight: UIFont.Weight) -> UIFont {
        let system = UIFont.systemFont(ofSize: size, weight: weight)
        if let design {
            return system.fontDescriptor.withDesign(design).flatMap { UIFont.with($0, size: size) } ?? system
        }
        return Self.face(of: rawValue, weight: weight).flatMap { UIFont(name: $0, size: size) } ?? system
    }

    private struct FaceKey: Hashable {
        var family: String
        var weight: CGFloat
    }
    private static var faces: [FaceKey: String] = [:]
    /// Text on pages is drawn off the main thread too.
    private static let facesLock = NSLock()

    /// The upright face with the nearest weight: many families have only two.
    private static func face(of family: String, weight: UIFont.Weight) -> String? {
        facesLock.lock()
        defer { facesLock.unlock() }
        let key = FaceKey(family: family, weight: weight.rawValue)
        if let known = faces[key] { return known }
        func distance(_ name: String) -> CGFloat {
            guard let d = UIFont(name: name, size: 17)?.fontDescriptor else { return .infinity }
            let traits = d.object(forKey: .traits) as? [UIFontDescriptor.TraitKey: Any]
            let w = (traits?[.weight] as? NSNumber).map { CGFloat($0.doubleValue) } ?? 0
            let odd = !d.symbolicTraits.isDisjoint(with: [.traitItalic, .traitCondensed, .traitExpanded])
            return abs(w - weight.rawValue) + (odd ? 10 : 0)
        }
        let best = UIFont.fontNames(forFamilyName: family).map { ($0, distance($0)) }.min { $0.1 < $1.1 }?.0
        faces[key] = best
        return best
    }
}

extension UIFont {
    /// On the Mac there can be none.
    static func with(_ descriptor: UIFontDescriptor, size: CGFloat) -> UIFont? { UIFont(descriptor: descriptor, size: size) }
}
