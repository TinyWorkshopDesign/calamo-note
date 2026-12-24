import SwiftUI

/// The secure notebooks: a password is set, then asked for, then they are listed.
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
    @State private var removing: NotebookSummary?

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
        .alert("Remove the protection of \"\(unprotecting?.title ?? "")\"?", isPresented: Binding(get: { unprotecting != nil }, set: { if !$0 { unprotecting = nil } }),
               presenting: unprotecting) { nb in
            Button("Remove Protection") { Task { await store.protect([nb], false) } }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("It goes back among the other notebooks, not encrypted: whoever can open the folder of your notebooks can read it.")
        }
        .alert("Delete \"\(removing?.title ?? "")\" for good?", isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }), presenting: removing) { nb in
            Button("Delete", role: .destructive) { store.remove([nb]) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text(store.location?.isShared == true ? "Secure notebooks do not go to Recently Deleted. This can not be undone, and applies to all your devices."
                 : "Secure notebooks do not go to Recently Deleted. This can not be undone.")
        }
    }

    private func closeSheets() {
        (creating, importing, scanning, choosingPassword, unlockingOthers, showingSettings) = (false, false, false, false, false, false)
        (renameTarget, coverTarget, unprotecting, removing) = (nil, nil, nil, nil)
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
            Text("Notebooks you keep here are encrypted with a password of your choice. They open with it, or with \(BiometricKey.name ?? loc("Face ID or Touch ID")), and no search finds them.")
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
        Button(role: .destructive) { removing = nb } label: { Label("Delete…", systemImage: "trash") }
    }
}

/// Asks for the password, or for the face or the finger.
struct UnlockForm: View {
    @EnvironmentObject private var store: NotebookStore
    var asksAtOnce = true
    var done: () -> Void = {}

    @State private var password = ""
    @State private var problem: String?
    @State private var isTrying = false
    @FocusState private var isTyping: Bool

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "lock.fill").font(.system(size: 44)).foregroundStyle(.secondary)
            Text(store.locked.isEmpty ? "No secure notebooks yet" : store.locked.count == 1 ? "1 secure notebook" : "\(store.locked.count) secure notebooks").appFont(.headline)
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
            if store.hasBiometricKey, let name = BiometricKey.name {
                Button { Task { await ask() } } label: { Label("Use \(name)", systemImage: BiometricKey.symbol) }
            }
            if store.locked.isEmpty { Button("Choose Another Password") { store.forgetUnusedVault() }.appFont(.subheadline) }
        }
        .disabled(isTrying)
        .overlay { if isTrying { ProgressView() } }
        .padding(28)
        .frame(maxWidth: .infinity)
        .task {
            guard asksAtOnce else { return }
            if store.hasBiometricKey { await ask() } else { isTyping = true }
        }
    }

    private func unlock() {
        guard !password.isEmpty, !isTrying else { return }
        Task {
            isTrying = true
            let isRight = (try? await store.unlock(password: password)) == true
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
    var done: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView { UnlockForm(done: done).padding(.top, 20) }
                .navigationTitle("Unlock Secure Notes")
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
            Form {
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

/// Makes notebooks secure: chooses the password or unlocks first, if needed.
private struct Protecting: ViewModifier {
    @Binding var items: [NotebookSummary]
    @EnvironmentObject private var store: NotebookStore
    @State private var asking: SecureQuestion?
    @State private var confirming = false

    private enum SecureQuestion: Identifiable {
        case password, unlock
        var id: Self { self }
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: items.map(\.url)) { _, urls in
                guard !urls.isEmpty else { return }
                switch store.secureState {
                case .none: asking = .password
                case .locked: asking = .unlock
                case .unlocked: confirming = true
                }
            }
            .sheet(item: $asking, onDismiss: { if store.secureState == .unlocked { confirming = true } else { items = [] } }) { question in
                if question == .password { NewPasswordSheet() } else { UnlockSheet { asking = nil } }
            }
            .alert(items.count == 1 ? "Make \"\(items[0].title)\" secure?" : "Make \(items.count) notebooks secure?", isPresented: $confirming) {
                Button("Make Secure") {
                    let chosen = items
                    items = []
                    Task { await store.protect(chosen) }
                }
                Button("Cancel", role: .cancel) {
                    items = []
                    store.lockIfNotShown()
                }
            } message: {
                Text((items.count == 1 ? loc("Encrypted, only you can open it in Secure Notes, and searches no longer find it.")
                      : loc("Encrypted, only you can open them in Secure Notes, and searches no longer find them."))
                     + (store.location?.isShared == true ? " " + loc("The service that syncs your notebooks can keep the old version, not encrypted, among the files it lets you recover: usually for 30 days.") : ""))
            }
    }
}

extension View {
    /// Makes secure the notebooks put in `items`, after asking.
    func protecting(_ items: Binding<[NotebookSummary]>) -> some View { modifier(Protecting(items: items)) }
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
        Form {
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
            Section {
                Picker("Lock When Leaving the App", selection: $autoLock) { ForEach(AutoLock.allCases) { Text($0.name).tag($0) } }
            } footer: {
                Text(isMac ? "Secure notes always lock when you close one or leave their list. With one open, the time counts from when you use another app."
                     : "Secure notes always lock when you close one or leave their list.").appFont(.footnote)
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
