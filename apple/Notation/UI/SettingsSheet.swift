import SwiftUI

/// Options of the app, from the notebook list.
struct SettingsSheet: View {
    enum Screen: String, Hashable { case library, secure, assistants, theme, interfaceFont, folderFont, icon, updates }

    @EnvironmentObject private var store: NotebookStore
    @ObservedObject private var updates = UpdateChecker.shared
    @Environment(\.dismiss) private var dismiss
    @AppStorage(AppFonts.interfaceKey) private var interface = AppFont.system
    @AppStorage(AppFonts.foldersKey) private var folders = AppFont.sameAsInterface
    @AppStorage(AppTheme.key) private var theme = AppTheme.system
    @State private var path: [Screen]

    /// Opens on one of its screens, or on the list of options.
    init(screen: Screen? = nil) { _path = State(initialValue: screen.map { [$0] } ?? []) }

    var body: some View {
        NavigationStack(path: $path) {
            ThemedForm {
                Section {
                    NavigationLink(value: Screen.library) {
                        LabeledContent("Notebooks") {
                            // Not a label: in a form it takes the height of a list of them.
                            HStack(spacing: 6) {
                                if let location = store.location { Image(systemName: location.symbol).foregroundStyle(.tint) }
                                Text(store.location?.title ?? store.missingFolder ?? "")
                            }
                        }
                    }
                    NavigationLink(value: Screen.secure) {
                        LabeledContent("Secure Notes") {
                            Text(store.secureState == .none ? "No password" : store.secureState == .locked ? "Locked" : "Unlocked")
                        }
                    }
                }
                Section {
                    NavigationLink(value: Screen.assistants) { Text("Assistants") }
                } footer: {
                    Text(isMac ? "Siri, Spotlight, Shortcuts, AI apps, and search that is always ready." : "Siri, Spotlight, Shortcuts.").appFont(.footnote)
                }
                Section {
                    NavigationLink(value: Screen.theme) { LabeledContent("Theme") { Text(theme.name) } }
                }
                Section {
                    sample
                    fontRow(loc("Interface"), interface, .interface, .interfaceFont)
                    fontRow(loc("Folders"), folders, .folders, .folderFont)
                } header: {
                    Text("Fonts").appFont(.subheadline)
                } footer: {
                    Text("Menus and alerts keep the system font. Titles on covers have their own.").appFont(.footnote)
                }
                if UIApplication.shared.supportsAlternateIcons {
                    Section {
                        NavigationLink(value: Screen.icon) {
                            LabeledContent("App Icon") { Text(AppIconChoice.current.name) }
                        }
                    }
                }
                Section {
                    NavigationLink(value: Screen.updates) {
                        LabeledContent("Updates") {
                            if let available = updates.available {
                                Text("Version \(available.version)").foregroundStyle(.tint)
                            } else {
                                Text(UpdateChecker.currentVersion).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Settings")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } } }
            .navigationDestination(for: Screen.self) { screen in
                switch screen {
                case .library: LibraryLocationView()
                case .secure: SecureSettingsView()
                case .assistants: AssistantSettingsView()
                case .theme: ThemeChooser()
                case .interfaceFont: FontChooser(title: loc("Interface Font"), selection: $interface)
                case .folderFont: FontChooser(title: loc("Folder Font"), selection: $folders, inherits: interface)
                case .icon: AppIconView()
                case .updates: UpdateSettingsView()
                }
            }
        }
    }

    /// A folder as it looks in the list.
    private var sample: some View {
        HStack(spacing: 14) {
            FolderIcon(color: "#4a55c0", symbol: "school", size: FolderIcon.listed)
            VStack(alignment: .leading, spacing: 2) {
                Text("School").appFont(.headline, for: .folders)
                Text("2 folders · 12 notebooks").appFont(.caption1).foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 4)
        .accessibilityHidden(true)
    }

    private func fontRow(_ title: String, _ font: AppFont, _ role: AppFonts.Role, _ screen: Screen) -> some View {
        NavigationLink(value: screen) {
            LabeledContent(title) { Text(font.name).appFont(.body, for: role) }
        }
    }
}

/// Every typeface, each written in itself.
struct FontChooser: View {
    var title: String
    @Binding var selection: AppFont
    /// The interface's font, when it can be the choice.
    var inherits: AppFont?
    @State private var query = ""

    var body: some View {
        List {
            if let inherits, query.isEmpty { Section { row(.sameAsInterface, shownIn: inherits) }.listRowBackground(ThemedRow()) }
            section(nil, AppFont.designs)
            section(loc("Suggested"), AppFont.suggested)
            section(loc("All Fonts"), AppFont.others)
        }
        .scrollContentBackground(.hidden)
        .background(.theme(\.background))
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search Fonts")
        .navigationTitle(title)
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
    }

    @ViewBuilder
    private func section(_ title: String?, _ fonts: [AppFont]) -> some View {
        let shown = query.isEmpty ? fonts : fonts.filter { $0.name.localizedStandardContains(query) }
        if !shown.isEmpty {
            Section {
                ForEach(shown) { row($0, shownIn: $0) }
            } header: {
                if let title { Text(title).appFont(.subheadline) }
            }
            .listRowBackground(ThemedRow())
        }
    }

    private func row(_ font: AppFont, shownIn face: AppFont) -> some View {
        Button { selection = font } label: {
            HStack {
                Text(font.name).typeface(face, .body).foregroundStyle(.primary)
                Spacer()
                if selection == font { Image(systemName: "checkmark").foregroundStyle(.tint) }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selection == font ? .isSelected : [])
    }
}
