import SwiftUI

/// The icons the app can take. Drawn by `scripts/render-app-icons.swift`; the raw value is the asset name.
enum AppIconChoice: String, CaseIterable, Identifiable {
    case nib = "AppIcon"
    case blueprint = "IconBlueprint"
    case anime = "IconAnime"
    case terminal = "IconTerminal"
    case ribbon = "IconRibbon"
    case page = "IconPage"
    case dots = "IconDots"
    var id: String { rawValue }
    static let changed = Notification.Name("AppIconChoice.changed")

    var name: String {
        switch self {
        case .nib: return loc("Nib")
        case .blueprint: return loc("Blueprint")
        case .anime: return loc("Anime")
        case .terminal: return loc("Terminal")
        case .ribbon: return loc("Ribbon")
        case .page: return loc("Page")
        case .dots: return loc("Dots")
        }
    }

    /// Name for the system; the default icon has none.
    private var alternateName: String? { self == .nib ? nil : rawValue }

    @MainActor static var current: AppIconChoice {
        UIApplication.shared.alternateIconName.flatMap(AppIconChoice.init) ?? .nib
    }

    @MainActor func apply() async throws {
        guard self != .current else { return }
        try await UIApplication.shared.setAlternateIconName(alternateName)
        NotificationCenter.default.post(name: Self.changed, object: nil)
    }
}

/// Choice of the icon, in the settings.
struct AppIconView: View {
    @State private var current = AppIconChoice.current
    @State private var error: String?

    var body: some View {
        ScrollView {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 120), spacing: 20)], spacing: 28) {
                ForEach(AppIconChoice.allCases) { cell($0) }
            }
            .padding(28)
        }
        .background(.theme(\.background))
        .navigationTitle("App Icon")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
        .alert("Could not change the icon", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    private func cell(_ icon: AppIconChoice) -> some View {
        let selected = icon == current
        let shape = RoundedRectangle(cornerRadius: 23, style: .continuous)
        return Button {
            Task {
                do { try await icon.apply() } catch { self.error = error.localizedDescription }
                current = .current
            }
        } label: {
            VStack(spacing: 10) {
                Image(icon.rawValue + "Preview")
                    .resizable()
                    .frame(width: 100, height: 100)
                    .clipShape(shape)
                    .overlay { shape.strokeBorder(.primary.opacity(0.12)) }
                    .padding(5)
                    .overlay {
                        if selected { RoundedRectangle(cornerRadius: 28, style: .continuous).strokeBorder(.tint, lineWidth: 3) }
                    }
                Text(icon.name)
                    .appFont(.subheadline, weight: selected ? .semibold : .regular)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(icon.name)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
