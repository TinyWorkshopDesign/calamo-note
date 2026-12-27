import SwiftUI

/// The secure notebooks of all folders: a password is set, then asked for, then they are listed.
struct SecureNotesView: View {
    @EnvironmentObject private var store: NotebookStore
    var open: (URL) -> Void

    @AppStorage("notation.sort") private var sort = NotebookSort.modified
    @ObservedObject private var actions = AppActions.shared
    @State private var isShown = false
    /// Face ID starts by itself when the place is chosen, not when it has just locked: a
    /// glance would open it again.
    @State private var asksAtOnce = true
    @State private var creating = false
    @State private var importing = false
    @State private var scanning = false
    @State private var busy = false
    @State private var choosingPassword = false
    /// Unlocking those of a second vault.
    @State private var unlockingOthers = false
    @State private var showingSettings = false
    @State private var renameTarget: NotebookSummary?
    @State private var renameText = ""
    @State private var coverTarget: NotebookSummary?
    @State private var unprotecting: NotebookSummary?

    private var isUnlocked: Bool { store.secureState == .unlocked }

    var body: some View {
        Group {
            switch store.secureState {
            case .unlocked: list
            case .locked: ScrollView { UnlockForm(asksAtOnce: asksAtOnce).padding(.top, 90) }
            case .none:
                if store.isLoaded { introduction } else { Color.clear }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background { Rectangle().fill(.theme(\.background)).ignoresSafeArea() }
        .navigationTitle(isMac ? actions.notebookTitle ?? loc("Secure Notes") : loc("Secure Notes"))
        .barTitleFont()
        .toolbar { if isUnlocked { tools } }
        .disabled(busy || store.securing)
        .overlay {
            if busy || store.securing {
                ProgressView(busy ? "Importing…" : "Working…").padding(24).background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
        }
        .onAppear { isShown = true }
        .onDisappear { isShown = false }
        .task {
            guard UserDefaults.standard.object(forKey: "testPassword") != nil else { return }
            try? await Task.sleep(for: .seconds(1))
            choosingPassword = true
            try? await Task.sleep(for: .seconds(2))
            await SmoothTest().password()
        }
        .onReceive(actions.library) { action in
            guard isShown else { return }
            switch action {
            case .newNotebook where isUnlocked: creating = true
            case .importPDF where isUnlocked: importing = true
            case .settings: showingSettings = true
            case .closeSheets: closeSheets()
            default: break
            }
        }
        .onReceive(store.locking) { closeSheets() }
        .onChange(of: isUnlocked, initial: true) { if isUnlocked { asksAtOnce = false } }
        .refreshable { store.refresh() }
        .sheet(isPresented: $choosingPassword) { NewPasswordSheet() }
        .sheet(isPresented: $unlockingOthers) { UnlockSheet { unlockingOthers = false } }
        .sheet(isPresented: $showingSettings) { SettingsSheet() }
        .sheet(isPresented: $creating) {
            NewNotebookSheet { title, template, cover in
                if let vault = store.vault, let url = store.create(title: title, template: template, cover: cover, vault: vault) { open(url) }
            }
        }
        .sheet(item: $coverTarget) { nb in CoverSheet(notebook: nb) { store.setCover($0, of: nb) } }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.pdf]) { result in
            switch result {
            case .success(let url):
                busy = true
                Task {
                    await add(url)
                    busy = false
                }
            case .failure(let error): store.lastError = error.localizedDescription
            }
        }
        .documentCamera(isPresented: $scanning, busy: $busy, onError: { store.lastError = $0 }) { await add($0) }
        .alert("Rename Notebook", isPresented: Binding(get: { renameTarget != nil }, set: { if !$0 { renameTarget = nil } })) {
            TextField("Title", text: $renameText)
            Button("Cancel", role: .cancel) {}
            Button("Rename") {
                if let t = renameTarget { store.rename(t, to: renameText.trimmingCharacters(in: .whitespaces)) }
            }
        }
        .unprotecting($unprotecting)
    }

    private func closeSheets() {
        (creating, importing, scanning, choosingPassword, unlockingOthers, showingSettings) = (false, false, false, false, false, false)
        (renameTarget, coverTarget, unprotecting) = (nil, nil, nil)
    }

    /// A PDF, encrypted as it comes in.
    private func add(_ pdf: URL) async {
        guard let vault = store.vault, let nb = await store.importPDF(pdf, vault: vault) else { return }
        open(nb)
    }

    private var introduction: some View {
        ContentUnavailableView {
            Label("No Secure Notes", systemImage: "lock")
        } description: {
            Text("Notebooks you make secure are encrypted with a password of your choice, and stay in their folders with a padlock. They open with it, or with \(BiometricKey.name ?? loc("Face ID or Touch ID")).")
        } actions: {
            Button("Choose a Password…") { choosingPassword = true }.buttonStyle(.borderedProminent)
        }
    }

    private var list: some View {
        ScrollView {
            if !store.locked.isEmpty {
                HStack {
                    Label(store.locked.count == 1 ? "A notebook has another password." : "\(store.locked.count) notebooks have another password.", systemImage: "lock")
                    Spacer()
                    Button("Unlock…") { unlockingOthers = true }
                }
                .appFont(.subheadline)
                .padding(14)
                .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12))
                .padding(.horizontal, 28)
                .padding(.top, 8)
            }
            if store.secure.isEmpty {
                ContentUnavailableView {
                    Label("No Secure Notes", systemImage: "lock.open")
                } description: {
                    Text("Create a notebook here, or choose Make Secure in the menu of one you have.")
                } actions: {
                    Button("New Secure Notebook") { creating = true }.buttonStyle(.borderedProminent)
                }
                .padding(.top, 120)
            }
            LazyVGrid(columns: NotebookCard.columns, alignment: .leading, spacing: 32) {
                ForEach(sort.sorted(store.secure)) { nb in
                    Button { open(nb.url) } label: { NotebookCard(notebook: nb, showsCreated: sort == .created) }
                        .buttonStyle(.plain)
                        .contextMenu { menu(nb) }
                }
            }
            .padding(28)
        }
    }

    @ToolbarContentBuilder
    private var tools: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            Button { store.lock() } label: { Label("Lock Now", systemImage: "lock.open") }
        }
        ToolbarItem(placement: .primaryAction) {
            Menu {
                Picker("Sort By", selection: $sort) { ForEach(NotebookSort.allCases) { Text($0.name).tag($0) } }
            } label: {
                Label("Sort", systemImage: "arrow.up.arrow.down")
            }
        }
        ToolbarItem(placement: .primaryAction) {
            Menu {
                Button { creating = true } label: { Label("New Secure Notebook", systemImage: "book.closed") }
                Button { importing = true } label: { Label("Import PDF…", systemImage: "doc.richtext") }
                if DocumentCamera.isSupported {
                    Button { scanning = true } label: { Label("Scan Document…", systemImage: "doc.viewfinder") }
                }
            } label: {
                Label("Add", systemImage: "plus")
            }
        }
    }

    @ViewBuilder
    private func menu(_ nb: NotebookSummary) -> some View {
        Button {
            renameText = nb.title
            renameTarget = nb
        } label: {
            Label("Rename", systemImage: "pencil")
        }
        Button { coverTarget = nb } label: { Label("Cover…", systemImage: "book.closed") }
        Button { unprotecting = nb } label: { Label("Remove Protection…", systemImage: "lock.open") }
        // Without asking: it can be recovered.
        Button(role: .destructive) { store.delete([nb]) } label: { Label("Delete", systemImage: "trash") }
    }
}

/// Asks for the password, or for the face or the finger.
struct UnlockForm: View {
    @EnvironmentObject private var store: NotebookStore
    /// The one to open; nil: all of them.
    var notebook: NotebookSummary?
    /// Why it asks.
    var reason: String?
    var asksAtOnce = true
    var done: () -> Void = {}

    @State private var password = ""
    @State private var problem: String?
    @State private var isTrying = false
    @FocusState private var isTyping: Bool

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "lock.fill").font(.system(size: 44)).foregroundStyle(.secondary)
            if let notebook {
                Text(notebook.title).appFont(.headline)
            } else {
                Text(store.locked.isEmpty ? "No secure notebooks yet" : store.locked.count == 1 ? "1 secure notebook" : "\(store.locked.count) secure notebooks").appFont(.headline)
            }
            if let reason {
                Text(reason).appFont(.subheadline).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 380)
            }
            HStack(spacing: 10) {
                SecureField("Password", text: $password)
                    .textContentType(.password)
                    .textFieldStyle(.roundedBorder)
                    .focused($isTyping)
                    .submitLabel(.go)
                    .onSubmit(unlock)
                Button("Unlock", action: unlock).buttonStyle(.borderedProminent).disabled(password.isEmpty)
            }
            .frame(maxWidth: 340)
            if let problem {
                Text(problem).appFont(.subheadline).foregroundStyle(.red).multilineTextAlignment(.center)
            }
            if hasKey, let name = BiometricKey.name {
                Button { Task { await ask() } } label: { Label("Use \(name)", systemImage: BiometricKey.symbol) }
            }
            if notebook == nil, store.locked.isEmpty { Button("Choose Another Password") { store.forgetUnusedVault() }.appFont(.subheadline) }
        }
        .disabled(isTrying)
        .overlay { if isTrying { ProgressView() } }
        .padding(28)
        .frame(maxWidth: .infinity)
        .task {
            if asksAtOnce, hasKey { await ask() } else if asksAtOnce || notebook != nil { isTyping = true }
        }
    }

    private var hasKey: Bool { notebook.map(store.hasBiometricKey) ?? store.hasBiometricKey }

    private func unlock() {
        guard !password.isEmpty, !isTrying else { return }
        Task {
            isTrying = true
            let isRight = (try? await store.unlock(notebook, password: password)) == true
            isTrying = false
            password = ""
            problem = isRight ? nil : loc("This is not the password.")
            if isRight { done() } else { isTyping = true }
        }
    }

    private func ask() async {
        do {
            if try await store.unlockWithBiometrics() { done() } else { isTyping = true }
        } catch {
            problem = error.localizedDescription
            isTyping = true
        }
    }
}

struct UnlockSheet: View {
    var notebook: NotebookSummary?
    var reason: String?
    var asksAtOnce = true
    var done: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView { UnlockForm(notebook: notebook, reason: reason, asksAtOnce: asksAtOnce, done: done).padding(.top, 20) }
                .navigationTitle(notebook == nil ? "Unlock Secure Notes" : "Unlock")
                .barTitleFont()
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } } }
        }
        .presentationDetents([.medium])
    }
}

/// Chooses the password of the secure notes, or another one.
struct NewPasswordSheet: View {
    /// Another in place of the present one, that is asked for.
    var isChange = false
    var done: () -> Void = {}

    @EnvironmentObject private var store: NotebookStore
    @Environment(\.dismiss) private var dismiss
    @State private var old = ""
    @State private var password = ""
    @State private var again = ""
    @State private var usesBiometrics = true
    @State private var problem: String?
    @State private var isWorking = false

    private static let shortest = 8
    private var isReady: Bool { password.count >= Self.shortest && password == again && (!isChange || !old.isEmpty) }

    var body: some View {
        NavigationStack {
            ThemedForm {
                if isChange { Section { SecureField("Current Password", text: $old).textContentType(.password) } }
                Section {
                    SecureField("Password", text: $password).textContentType(.newPassword)
                    SecureField("Repeat Password", text: $again).textContentType(.newPassword)
                } footer: {
                    VStack(alignment: .leading, spacing: 6) {
                        if !password.isEmpty, password.count < Self.shortest {
                            Text("At least \(Self.shortest) characters. A few words are easier to remember, and safer.")
                        } else if !again.isEmpty, password != again {
                            Text("The two are not the same.").foregroundStyle(.red)
                        }
                        Text("If you forget it, nobody can open your secure notes again: it is not kept anywhere, and there is no way around it.")
                        if !isChange { Text("It is asked for only to open them: notebooks are made secure with it at once.") }
                    }
                    .appFont(.footnote)
                }
                if !isChange, let name = BiometricKey.name {
                    Section {
                        Toggle("Unlock with \(name)", isOn: $usesBiometrics)
                    } footer: {
                        Text("On this device. Your other devices ask for the password the first time.").appFont(.footnote)
                    }
                }
                if let problem { Text(problem).foregroundStyle(.red) }
            }
            .disabled(isWorking)
            .navigationTitle(isChange ? "Change Password" : "Password for Secure Notes")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .interactiveDismissDisabled(isWorking)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.disabled(isWorking) }
                ToolbarItem(placement: .confirmationAction) { Button(isChange ? "Change" : "Set", action: set).disabled(!isReady || isWorking) }
            }
        }
    }

    private func set() {
        isWorking = true
        Task {
            defer { isWorking = false }
            do {
                if isChange {
                    try await store.changePassword(from: old, to: password)
                } else {
                    try await store.setUpVault(password: password, biometric: usesBiometrics && BiometricKey.name != nil)
                }
                dismiss()
                done()
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}

/// Makes notebooks secure with the password there is, without asking. The first time one is
/// chosen; on a device that was never given it, it is asked for once.
private struct Protecting: ViewModifier {
    @Binding var items: [NotebookSummary]
    @EnvironmentObject private var store: NotebookStore
    @State private var asking: SecureQuestion?

    private enum SecureQuestion: Identifiable {
        case password, unlock
        var id: Self { self }
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: items.map(\.url)) { _, urls in
                guard !urls.isEmpty else { return }
                if store.canProtect { protect() } else { asking = store.secureState == .none ? .password : .unlock }
            }
            .sheet(item: $asking, onDismiss: protect) { question in
                if question == .password {
                    NewPasswordSheet()
                } else {
                    UnlockSheet(reason: loc("Give the password of your secure notes this once. From then on, this device makes notebooks secure without asking for it.")) { asking = nil }
                }
            }
    }

    private func protect() {
        let chosen = items
        items = []
        // The question was cancelled.
        guard !chosen.isEmpty, store.canProtect else { return }
        Task { await store.protect(chosen) }
    }
}

/// Unlocks a notebook, if it is locked, and goes on: with the face or the finger, or else
/// with the password.
private struct Unlocking: ViewModifier {
    @Binding var target: NotebookSummary?
    var then: (NotebookSummary) -> Void
    @EnvironmentObject private var store: NotebookStore
    @State private var asking: NotebookSummary?

    func body(content: Content) -> some View {
        content
            .onChange(of: target?.url) {
                guard let nb = target else { return }
                if store.isOpen(nb) { return finish() }
                guard store.hasBiometricKey(for: nb) else { return asking = nb }
                Task { if (try? await store.unlockWithBiometrics()) == true { finish() } else { asking = target } }
            }
            .sheet(item: $asking, onDismiss: finish) { nb in UnlockSheet(notebook: nb, asksAtOnce: false) { asking = nil } }
    }

    private func finish() {
        guard let nb = target else { return }
        target = nil
        if store.isOpen(nb) { then(nb) }
    }
}

/// Takes the protection of a notebook away, after asking.
private struct Unprotecting: ViewModifier {
    @Binding var notebook: NotebookSummary?
    @EnvironmentObject private var store: NotebookStore
    @State private var unlocking: NotebookSummary?

    func body(content: Content) -> some View {
        content
            .alert("Remove the protection of \"\(notebook?.title ?? "")\"?", isPresented: Binding(get: { notebook != nil }, set: { if !$0 { notebook = nil } }),
                   presenting: notebook) { nb in
                Button("Remove Protection") { unlocking = nb }
                Button("Cancel", role: .cancel) {}
            } message: { _ in
                Text("It is no longer encrypted: whoever can open the folder of your notebooks can read it.")
            }
            .unlocking($unlocking) { nb in Task { await store.protect([nb], false) } }
    }
}

extension View {
    /// Makes secure the notebooks put in `items`.
    func protecting(_ items: Binding<[NotebookSummary]>) -> some View { modifier(Protecting(items: items)) }

    /// Unlocks the notebook put in `target`, then does something with it.
    func unlocking(_ target: Binding<NotebookSummary?>, then: @escaping (NotebookSummary) -> Void) -> some View { modifier(Unlocking(target: target, then: then)) }

    /// Takes away the protection of the notebook put there.
    func unprotecting(_ notebook: Binding<NotebookSummary?>) -> some View { modifier(Unprotecting(notebook: notebook)) }
}

/// Settings of the secure notes.
struct SecureSettingsView: View {
    @EnvironmentObject private var store: NotebookStore
    @AppStorage(AutoLock.key) private var autoLock = AutoLock.initial
    @State private var choosing = false
    @State private var changing = false
    @State private var hasKey = BiometricKey.vault != nil
    @State private var problem: String?

    var body: some View {
        ThemedForm {
            switch store.secureState {
            case .none:
                Section {
                    Button("Choose a Password…") { choosing = true }
                } footer: {
                    Text("Notebooks in Secure Notes are encrypted with it, on all your devices.").appFont(.footnote)
                }
            case .locked:
                Section { UnlockForm() }
            case .unlocked:
                Section {
                    Button("Change Password…") { changing = true }
                    if let name = BiometricKey.name {
                        Toggle("Unlock with \(name)", isOn: Binding(get: { hasKey }, set: setKey))
                    }
                } footer: {
                    if let problem { Text(problem).foregroundStyle(.red).appFont(.footnote) }
                }
                Section { Button("Lock Now") { store.lock() } }
            }
            if BiometricKey.isUnderLid {
                Section {} footer: { Text("Touch ID can be used while the lid of the Mac is open, or with a keyboard that has it.").appFont(.footnote) }
            }
            Section {} footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Title, folder and cover of a secure notebook can be read also while it is locked. What is inside is encrypted, and searches do not find it.")
                    if store.location?.isShared == true {
                        Text("The service that syncs your notebooks can keep the version from before a notebook was made secure, not encrypted, among the files it lets you recover: usually for 30 days.")
                    }
                }
                .appFont(.footnote)
            }
            Section {
                Picker("Lock When Leaving the App", selection: $autoLock) { ForEach(AutoLock.allCases) { Text($0.name).tag($0) } }
            } footer: {
                Text(isMac ? "Secure notes stay unlocked while you are in their list, and lock when you leave it. One opened from another place locks when you close it. With one open, the time counts from when you use another app."
                     : "Secure notes stay unlocked while you are in their list, and lock when you leave it. One opened from another place locks when you close it.").appFont(.footnote)
            }
        }
        .navigationTitle("Secure Notes")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
        .onDisappear { store.lockIfNotShown() }
        .sheet(isPresented: $choosing, onDismiss: { hasKey = BiometricKey.vault != nil }) { NewPasswordSheet() }
        .sheet(isPresented: $changing) { NewPasswordSheet(isChange: true) }
    }

    private func setKey(_ on: Bool) {
        problem = nil
        if on, let vault = store.vault {
            do { try BiometricKey.save(vault: vault) } catch { problem = error.localizedDescription }
        } else {
            BiometricKey.forget()
        }
        hasKey = BiometricKey.vault != nil
    }
}
