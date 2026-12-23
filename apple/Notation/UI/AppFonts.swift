import SwiftUI

extension AppFont {
    /// At the size of a text style, which follows the text size set in the system.
    func font(_ style: UIFont.TextStyle, weight: UIFont.Weight? = nil) -> UIFont {
        let weight = weight ?? (style == .headline ? .semibold : .regular)
        let standard = UITraitCollection(preferredContentSizeCategory: .large)
        let size = UIFont.preferredFont(forTextStyle: style, compatibleWith: standard).pointSize
        return UIFontMetrics(forTextStyle: style).scaledFont(for: font(size: size, weight: weight))
    }
}

/// The typefaces chosen in the settings.
struct AppFonts: Equatable {
    static let interfaceKey = "font.interface"
    static let foldersKey = "font.folders"

    enum Role { case interface, folders }

    var interface = AppFont.system
    var folders = AppFont.sameAsInterface

    subscript(role: Role) -> AppFont {
        role == .folders && folders != .sameAsInterface ? folders : interface
    }
}

private struct AppFontsKey: EnvironmentKey {
    static let defaultValue = AppFonts()
}

extension EnvironmentValues {
    var appFonts: AppFonts {
        get { self[AppFontsKey.self] }
        set { self[AppFontsKey.self] = newValue }
    }
}

/// Gives the chosen fonts to everything inside, sheets included.
struct AppFontsRoot: ViewModifier {
    @AppStorage(AppFonts.interfaceKey) private var interface = AppFont.system
    @AppStorage(AppFonts.foldersKey) private var folders = AppFont.sameAsInterface
    @Environment(\.dynamicTypeSize) private var typeSize

    func body(content: Content) -> some View {
        // Read, so that the fonts follow the text size set in the system.
        let _ = typeSize
        content
            .environment(\.appFonts, AppFonts(interface: interface, folders: folders))
            .environment(\.font, interface == .system ? nil : Font(interface.font(.body)))
            .fontDesign(interface.swiftUIDesign)
    }
}

private struct AppFontModifier: ViewModifier {
    @Environment(\.appFonts) private var fonts
    @Environment(\.dynamicTypeSize) private var typeSize
    var style: UIFont.TextStyle
    var weight: UIFont.Weight?
    var role: AppFonts.Role
    var digits: Bool

    func body(content: Content) -> some View {
        let _ = typeSize
        content.typeface(fonts[role], style, weight: weight, digits: digits)
    }
}

extension View {
    /// A given typeface, whatever the interface has: its design would win otherwise.
    func typeface(_ face: AppFont, _ style: UIFont.TextStyle, weight: UIFont.Weight? = nil, digits: Bool = false) -> some View {
        let font = Font(face.font(style, weight: weight))
        return self.font(digits ? font.monospacedDigit() : font).fontDesign(face.swiftUIDesign)
    }

    /// The chosen font at the size of a text style; `digits` all as wide.
    func appFont(_ style: UIFont.TextStyle, weight: UIFont.Weight? = nil, for role: AppFonts.Role = .interface, digits: Bool = false) -> some View {
        modifier(AppFontModifier(style: style, weight: weight, role: role, digits: digits))
    }

    /// The chosen font in the title of the navigation bar.
    func barTitleFont(_ role: AppFonts.Role = .interface) -> some View { modifier(BarTitleFont(role: role)) }
}

private struct BarTitleFont: ViewModifier {
    @Environment(\.appFonts) private var fonts
    @Environment(\.dynamicTypeSize) private var typeSize
    var role: AppFonts.Role

    func body(content: Content) -> some View {
        content.background { BarTitleProbe(font: fonts[role], typeSize: typeSize).frame(width: 0, height: 0).accessibilityHidden(true) }
    }
}

/// SwiftUI has no font for bar titles: reaches the navigation item of the screen
/// it is in.
private struct BarTitleProbe: UIViewControllerRepresentable {
    var font: AppFont
    var typeSize: DynamicTypeSize

    func makeUIViewController(context: Context) -> Controller { Controller() }

    func updateUIViewController(_ c: Controller, context: Context) {
        c.font = font
        c.apply()
    }

    final class Controller: UIViewController {
        var font = AppFont.system
        private var changed = false

        override func viewWillAppear(_ animated: Bool) {
            super.viewWillAppear(animated)
            apply()
        }

        override func didMove(toParent parent: UIViewController?) {
            super.didMove(toParent: parent)
            apply()
        }

        func apply() {
            var screen: UIViewController? = parent
            while let up = screen?.parent, !(up is UINavigationController) { screen = up }
            guard let screen, screen.parent is UINavigationController, changed || font != .system else { return }
            changed = true
            let item = screen.navigationItem
            guard font != .system else {
                item.standardAppearance = nil
                item.scrollEdgeAppearance = nil
                item.compactAppearance = nil
                return
            }
            let bar = UINavigationBarAppearance(), edge = UINavigationBarAppearance()
            bar.configureWithDefaultBackground()
            edge.configureWithTransparentBackground()
            for a in [bar, edge] {
                a.titleTextAttributes[.font] = font.font(.headline)
                a.largeTitleTextAttributes[.font] = font.font(.largeTitle, weight: .bold)
            }
            item.standardAppearance = bar
            item.compactAppearance = bar
            item.scrollEdgeAppearance = edge
        }
    }
}
