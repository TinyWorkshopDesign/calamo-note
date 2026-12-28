import SwiftUI
import UIKit

/// Colors of a theme, as 0xRRGGBB. Only the first three are chosen: the others are mixed from them.
struct Palette: Equatable {
    /// Of the lists, text on it, and what can be tapped.
    var background, ink, accent: UInt32
    /// Text that matters less.
    var secondary: UInt32
    /// The sidebar and the thumbnails of the pages; cards and bars; around the pages.
    var rail, card, desk: UInt32
    /// Behind what is selected; lines between things.
    var selection, line: UInt32
    /// White paper is shown so; nil: as it is.
    var paper: UInt32?
    /// Offered with the inks of the tools.
    var extraInk: UInt32?
    /// Titles have serifs, unless a font was chosen.
    var hasSerif = false

    init(_ background: UInt32, _ ink: UInt32, _ accent: UInt32, secondary: UInt32? = nil, selection: Double = 0.13,
         paper: UInt32? = nil, extraInk: UInt32? = nil, hasSerif: Bool = false) {
        func mix(_ over: UInt32, _ t: Double) -> UInt32 {
            [16, 8, 0].reduce(0) { sum, s in
                let a = Double(background >> s & 255), b = Double(over >> s & 255)
                return sum | UInt32((a + (b - a) * t).rounded()) << s
            }
        }
        (self.background, self.ink, self.accent) = (background, ink, accent)
        self.secondary = secondary ?? mix(ink, 0.82)
        (rail, card, desk) = (mix(ink, 0.06), mix(ink, 0.04), mix(ink, 0.11))
        (self.selection, line) = (mix(accent, selection), mix(ink, 0.19))
        (self.paper, self.extraInk, self.hasSerif) = (paper, extraInk, hasSerif)
    }

    /// Text on the accent: white, or the background when that is easier to read.
    var onAccent: UInt32 { Self.contrast(0xFFFFFF, accent) >= 4.5 ? 0xFFFFFF : 0x15181F }

    /// Relative luminance contrast, from 1 to 21.
    static func contrast(_ a: UInt32, _ b: UInt32) -> Double {
        func luminance(_ c: UInt32) -> Double {
            let l = [16, 8, 0].map { s -> Double in
                let v = Double(c >> s & 255) / 255
                return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
            }
            return 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
        }
        let (x, y) = (luminance(a), luminance(b))
        return (max(x, y) + 0.05) / (min(x, y) + 0.05)
    }
}

/// The look of the app, a choice of each device. Notebooks keep their colors: a theme never
/// writes in them.
enum AppTheme: String, CaseIterable, Identifiable {
    case system, light, dark, leonardo, gruvbox, catppuccin, nord, tokyoNight, everforest

    static let key = "notation.theme"
    static var current: AppTheme { UserDefaults.standard.string(forKey: key).flatMap(AppTheme.init) ?? .system }

    var id: String { rawValue }

    var name: String {
        switch self {
        case .system: return loc("System")
        case .light: return loc("Apple Light")
        case .dark: return loc("Apple Dark")
        case .leonardo: return "Leonardo"
        case .gruvbox: return "Gruvbox"
        case .catppuccin: return "Catppuccin"
        case .nord: return "Nord"
        case .tokyoNight: return "Tokyo Night"
        case .everforest: return "Everforest"
        }
    }

    /// What the system draws goes with it; unspecified: as the system is.
    var style: UIUserInterfaceStyle {
        switch self {
        case .system: return .unspecified
        case .light, .leonardo: return .light
        default: return .dark
        }
    }

    private static let lightPalette = Palette(0xFCFBF8, 0x1E2833, 0x00675E, secondary: 0x535B65)
    private static let darkPalette = Palette(0x191C25, 0xE0E6FC, 0x94C5FF, secondary: 0xB1BBD4)
    private static let palettes: [AppTheme: Palette] = [
        .light: lightPalette, .dark: darkPalette,
        // Warm paper and sepia.
        .leonardo: Palette(0xF9EFD8, 0x442810, 0x783714, paper: 0xF8EACA, extraInk: 0x502C17, hasSerif: true),
        .gruvbox: Palette(0x282828, 0xD4BE98, 0x7DAEA3, selection: 0.15),
        .catppuccin: Palette(0x1E1E2E, 0xCDD6F4, 0x89B4FA, selection: 0.15),
        .nord: Palette(0x2E3440, 0xD8DEE9, 0x81A1C1, selection: 0.15),
        .tokyoNight: Palette(0x1A1B26, 0xA9B1D6, 0x7AA2F7, selection: 0.15),
        .everforest: Palette(0x2D353B, 0xD3C6AA, 0x7FBBB3, selection: 0.15),
    ]

    func palette(isDark: Bool) -> Palette { Self.palettes[self] ?? (isDark ? Self.darkPalette : Self.lightPalette) }

    /// Menus, alerts and what else the system draws, in every window.
    @MainActor func applyToWindows() {
        for window in UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).flatMap(\.windows) {
            if window.overrideUserInterfaceStyle != style { window.overrideUserInterfaceStyle = style }
            let isDark = style == .dark || style == .unspecified && window.traitCollection.userInterfaceStyle == .dark
            window.tintColor = UIColor(rgb: palette(isDark: isDark).accent)
        }
    }
}

extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(red: CGFloat(rgb >> 16 & 255) / 255, green: CGFloat(rgb >> 8 & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }
}

extension Color {
    init(rgb: UInt32) { self.init(rgba: rgb << 8 | 0xFF) }
}

private struct AppThemeKey: EnvironmentKey {
    static let defaultValue = AppTheme.system
}

extension EnvironmentValues {
    var appTheme: AppTheme {
        get { self[AppThemeKey.self] }
        set { self[AppThemeKey.self] = newValue }
    }

    var palette: Palette { appTheme.palette(isDark: colorScheme == .dark) }
}

/// A color of the theme in use: `.background(.theme(\.card))`.
struct ThemeColor: ShapeStyle {
    var role: KeyPath<Palette, UInt32>
    func resolve(in environment: EnvironmentValues) -> Color { Color(rgb: environment.palette[keyPath: role]) }
}

extension ShapeStyle where Self == ThemeColor {
    static func theme(_ role: KeyPath<Palette, UInt32>) -> ThemeColor { ThemeColor(role: role) }
}

/// Gives the chosen theme to everything inside, sheets included.
struct ThemeRoot: ViewModifier {
    @AppStorage(AppTheme.key) private var theme = AppTheme.system
    @Environment(\.colorScheme) private var scheme

    func body(content: Content) -> some View {
        let accent = Color(rgb: theme.palette(isDark: scheme == .dark).accent)
        content
            .environment(\.appTheme, theme)
            // `Color.accentColor` and `.tint` are two things.
            .accentColor(accent)
            .tint(accent)
            .onChange(of: [theme.rawValue, scheme == .dark ? "dark" : ""], initial: true) { theme.applyToWindows() }
            .onReceive(NotificationCenter.default.publisher(for: UIWindow.didBecomeVisibleNotification)) { _ in theme.applyToWindows() }
    }
}

/// A form in the colors of the theme.
struct ThemedForm<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        Form { Group { content }.listRowBackground(ThemedRow()) }
            .scrollContentBackground(.hidden)
            .background(.theme(\.background))
            .foregroundStyle(.theme(\.ink))
    }
}

extension View {
    /// A page of the library, or of its side bar.
    func themedScreen(_ role: KeyPath<Palette, UInt32> = \.background) -> some View {
        foregroundStyle(.theme(\.ink)).background { Rectangle().fill(.theme(role)).ignoresSafeArea() }
    }
}

/// Behind the rows of a list.
struct ThemedRow: View {
    var body: some View { Rectangle().fill(.theme(\.rail)) }
}

extension View {
    /// A title in the page of the library: with serifs where the theme has them.
    func themeTitle(_ style: UIFont.TextStyle) -> some View { modifier(ThemeTitle(style: style)) }
}

private struct ThemeTitle: ViewModifier {
    @Environment(\.palette) private var palette
    @Environment(\.appFonts) private var fonts
    @Environment(\.dynamicTypeSize) private var typeSize
    var style: UIFont.TextStyle

    func body(content: Content) -> some View {
        let _ = typeSize
        content.typeface(palette.titleFont(fonts.interface), style, weight: .bold).foregroundStyle(.theme(\.ink))
    }
}

extension Palette {
    /// The font chosen by the user comes first.
    func titleFont(_ chosen: AppFont) -> AppFont { hasSerif && chosen == .system ? AppFont(rawValue: "Georgia") : chosen }
}

// MARK: - Choice

/// Every theme, each with its own colors.
struct ThemeChooser: View {
    @AppStorage(AppTheme.key) private var theme = AppTheme.system

    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 148, maximum: 240), spacing: 18)], spacing: 22) {
                ForEach(AppTheme.allCases) { cell($0) }
            }
            .padding(24)
            Text("Themes change the app, not your notebooks. With Leonardo white paper looks warm on this device; exports stay white.")
                .appFont(.footnote)
                .foregroundStyle(.theme(\.secondary))
                .padding(.horizontal, 24)
                .padding(.bottom, 24)
        }
        .background(.theme(\.background))
        .navigationTitle("Theme")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
    }

    private func cell(_ item: AppTheme) -> some View {
        let selected = item == theme
        return Button { theme = item } label: {
            VStack(spacing: 9) {
                Group {
                    if item == .system {
                        HStack(spacing: 0) {
                            ThemeSample(palette: item.palette(isDark: false))
                            ThemeSample(palette: item.palette(isDark: true))
                        }
                    } else {
                        ThemeSample(palette: item.palette(isDark: false), art: item == .leonardo ? "LeonardoCoverMini" : nil)
                    }
                }
                .frame(height: 96)
                .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(.theme(\.line)))
                .padding(4)
                .overlay { if selected { RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(.theme(\.accent), lineWidth: 3) } }
                HStack(spacing: 5) {
                    if selected { Image(systemName: "checkmark").font(.footnote.weight(.bold)).foregroundStyle(.theme(\.accent)) }
                    Text(item.name).appFont(.subheadline, weight: selected ? .semibold : .regular).foregroundStyle(.theme(\.ink))
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(item.name)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// The app in small: sidebar, title, a line of text and a button.
private struct ThemeSample: View {
    var palette: Palette
    var art: String?

    var body: some View {
        HStack(spacing: 0) {
            Color(rgb: palette.rail).frame(width: 26)
            VStack(alignment: .leading, spacing: 8) {
                Capsule().fill(Color(rgb: palette.ink)).frame(width: 40, height: 6)
                Capsule().fill(Color(rgb: palette.secondary)).frame(height: 4)
                Capsule().fill(Color(rgb: palette.secondary)).frame(width: 34, height: 4)
                Capsule().fill(Color(rgb: palette.accent)).frame(width: 30, height: 12)
            }
            .padding(10)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .background(Color(rgb: palette.background))
            .overlay(alignment: .trailing) {
                if let art { Image(art).resizable().aspectRatio(Covers.aspectRatio, contentMode: .fit).clipShape(CoverShape(size: 50)).frame(height: 70).padding(.trailing, 12) }
            }
        }
        .accessibilityHidden(true)
    }
}
