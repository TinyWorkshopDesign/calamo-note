import SwiftUI
import UniformTypeIdentifiers

/// Where the notebooks are: in the app's own folder, or in one that is the same on
/// several devices.
struct LibraryLocationView: View {
    @EnvironmentObject private var store: NotebookStore
    @State private var picking = false
    @State private var choice: NotebookStore.Choice?
    @State private var leaving = false

    private var isOwn: Bool { store.missingFolder == nil && !isFolder }
    private var isFolder: Bool { if case .folder = store.location { true } else { false } }
    private static var device: String { StorageLocation.local.title }

    var body: some View {
        ThemedForm {
            Section {
                Button { if !isOwn { if store.movable > 0 { leaving = true } else { Task { await store.useOwnFolder(takes: false) } } } } label: {
                    row(isOwn ? store.location?.title ?? Self.device : Self.device, StorageLocation.local.symbol, isOwn)
                }
                if isFolder, let location = store.location {
                    row(location.title, location.symbol, true)
                } else if let missing = store.missingFolder {
                    row(loc("\(missing) (not available)"), "folder.badge.questionmark", true)
                }
                Button(isFolder || store.missingFolder != nil ? "Choose Another Folder…" : "Choose Folder…") { picking = true }
            } footer: {
                Text("Choose the same folder on your other devices, in iCloud Drive or in another place that is kept in sync, to have the same notebooks on all of them.")
                    .appFont(.footnote)
            }
            #if targetEnvironment(macCatalyst)
            LibraryCopySection()
            #endif
            if let moving = store.moving, moving.count > 0 {
                Section {
                    ProgressView(value: Double(moving.done), total: Double(max(moving.count, 1))) {
                        Text("Notebook \(min(moving.done + 1, moving.count)) of \(moving.count)…")
                    }
                }
            } else if store.moving != nil {
                ProgressView()
            }
        }
        .buttonStyle(.borderless)
        .disabled(store.moving != nil)
        .interactiveDismissDisabled(store.moving != nil)
        .navigationTitle("Notebooks Folder")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
        .fileImporter(isPresented: $picking, allowedContentTypes: [.folder]) { result in
            guard case .success(let url) = result else { return }
            Task {
                guard let new = await store.choice(url) else { return }
                if store.movable > 0 { choice = new } else { await store.use(new, takes: false) }
            }
        }
        .alert("Use “\(choice?.name ?? "")”?", isPresented: Binding(get: { choice != nil }, set: { if !$0 { choice = nil } }), presenting: choice) { new in
            Button(isFolder ? "Copy \(notebooks) There" : "Move \(notebooks) There") { Task { await store.use(new, takes: true) } }
            Button("Leave Them Where They Are") { Task { await store.use(new, takes: false) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("A notebook that is there already is joined with yours. Those you leave stay where they are, and are shown again when you go back there.")
        }
        .alert(isMac ? "Keep the Notebooks on This Mac?" : isPhone ? "Keep the Notebooks on This iPhone?" : "Keep the Notebooks on This iPad?", isPresented: $leaving) {
            Button("Copy \(notebooks) Here") { Task { await store.useOwnFolder(takes: true) } }
            Button("Do Not Copy") { Task { await store.useOwnFolder(takes: false) } }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Those in the folder stay there, for your other devices. Changes made here no longer reach them.")
        }
        .alert("Notebooks", isPresented: Binding(get: { store.folderError != nil }, set: { if !$0 { store.folderError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.folderError ?? "")
        }
    }

    private var notebooks: String { store.movable == 1 ? loc("1 Notebook") : loc("\(store.movable) Notebooks") }

    private func row(_ title: String, _ symbol: String, _ isOn: Bool) -> some View {
        HStack {
            Label(title, systemImage: symbol).foregroundStyle(Color.primary)
            Spacer()
            if isOn { Image(systemName: "checkmark").foregroundStyle(.tint) }
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isOn ? .isSelected : [])
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

#if targetEnvironment(macCatalyst)
/// The second folder where the notebooks are kept too.
private struct LibraryCopySection: View {
    @ObservedObject private var copy = LibraryCopy.shared
    @ObservedObject private var service = SearchService.shared
    @State private var picking = false
    @State private var picked: URL?

    var body: some View {
        Section {
            if let name = copy.name {
                HStack {
                    Label(name, systemImage: "folder")
                    Spacer()
                    if copy.isUpToDate {
                        Image(systemName: "checkmark").foregroundStyle(.tint)
                    } else if copy.error == nil {
                        ProgressView()
                    }
                }
                Toggle("Also While Calamo Note Is Closed", isOn: Binding(get: { service.isOn }, set: { service.set($0) }))
                if service.needsApproval {
                    Text("The Mac asks you to allow it: turn on Calamo Note in Login Items.")
                    Button("Open System Settings") { service.openSystemSettings() }
                }
                if let error = service.error { Text(error).foregroundStyle(.red) }
                Button("Stop Keeping Them There", role: .destructive) { copy.forget() }
            } else {
                Button("Choose Folder…") { picking = true }
                    .fileImporter(isPresented: $picking, allowedContentTypes: [.folder]) { result in
                        if case .success(let url) = result { picked = url }
                    }
                    .alert("Keep the Notebooks Also in “\(picked?.lastPathComponent ?? "")”?", isPresented: Binding(get: { picked != nil }, set: { if !$0 { picked = nil } }), presenting: picked) { url in
                        Button("Keep Them There Too") { Task { await copy.use(url) } }
                        Button("Cancel", role: .cancel) {}
                    } message: { _ in
                        Text("All notebooks but the secure ones are copied there, and those that are there are added here. A notebook removed here goes to the Trash there, an hour later.")
                    }
            }
            if let error = copy.error { Text(error).foregroundStyle(.red) }
        } header: {
            Text("Also in Another Folder")
        } footer: {
            Text("Keeps the same notebooks in a second folder, for devices that use another sync service. What is written on either side reaches the other while this Mac is on and Calamo Note is open; also while it is closed with its service, the one that keeps search ready. Secure notes are kept there too, encrypted.")
                .appFont(.footnote)
        }
        // It can be allowed or turned off in the settings of the system meanwhile.
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("NSApplicationDidBecomeActiveNotification"))) { _ in service.look() }
        .onAppear { service.look() }
    }
}
#endif
