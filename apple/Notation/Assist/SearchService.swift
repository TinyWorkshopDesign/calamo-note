#if targetEnvironment(macCatalyst) || os(macOS)
import Combine
import Foundation
import notify
import Security

/// Shared only by the signed app and its helper. A missing entitlement is an error
/// in production. Test libraries have a separate namespace.
enum ServiceSecret {
    private static func item(_ name: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecUseDataProtectionKeychain: true,
         kSecAttrService: "design.tinyworkshop.notation.service",
         kSecAttrAccount: name + (testLibraryName.map { ".test-" + $0 } ?? "")]
    }

    static func read(_ name: String) -> String? {
        var query = item(name)
        query[kSecReturnData] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func write(_ value: String, for name: String) -> Bool {
        let query = item(name)
        let data = [kSecValueData: Data(value.utf8)]
        let status = SecItemUpdate(query as CFDictionary, data as CFDictionary)
        if status != errSecItemNotFound { return status == errSecSuccess }
        var add = query
        add[kSecValueData] = Data(value.utf8)
        add[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        return SecItemAdd(add as CFDictionary, nil) == errSecSuccess
    }

    /// Whether the keychain can be used at all: it leaves nothing there.
    static func works() -> Bool {
        let name = "check-" + UUID().uuidString
        defer { SecItemDelete(item(name) as CFDictionary) }
        return write(name, for: name) && read(name) == name
    }
}
import ServiceManagement

/// Search that is always ready on the Mac: a program inside the app, started by the system
/// and without windows. It reads what was written or scanned as it comes from other
/// devices, and answers the AI apps in place of the app. In the logs of the notebooks it is
/// a device of its own: the app and it never write to the same file.
///
/// It is made of the same files as the app, but it is a program of the Mac, without UIKit:
/// one with UIKit is an app for the system, that suspends it as soon as it has read
/// something, as it does with apps in the background. It is signed with the identifier of
/// the app, and so has its folder, its preferences and its keychain. It has its own copy of the texts.
@MainActor
final class SearchService: ObservableObject {
    static let shared = SearchService()

    /// Between the app and the service; the settings themselves are in the preferences of both.
    enum Signal: String {
        /// The service has to look at the settings again.
        case settings
        /// The service has to start again: the folder changed.
        case restart
        /// The service has something new to say of itself.
        case report

        private var name: String { "design.tinyworkshop.notation.service.\(rawValue)" }
        // Public notifications only wake the receiver. A new revision in the
        // shared keychain authorizes each command once, including restart.
        func send() {
            let revision = UUID().uuidString
            if let testLibraryName {
                UserDefaults.standard.set(revision, forKey: name + "." + testLibraryName)
            } else if !ServiceSecret.write(revision, for: name) { return }
            notify_post(name)
        }

        private var revision: String? {
            if let testLibraryName { return UserDefaults.standard.string(forKey: name + "." + testLibraryName) }
            return ServiceSecret.read(name)
        }

        func receive(_ action: @escaping @MainActor () -> Void) {
            var token: Int32 = 0
            var previous = revision
            notify_register_dispatch(name, &token, .main) { _ in
                MainActor.assumeIsolated {
                    guard let next = self.revision, next != previous else { return }
                    previous = next
                    action()
                }
            }
        }
    }

    /// What the service last said.
    struct Report {
        /// Which build of the program it is.
        var program: Double
        /// "on", empty when off, or why the AI apps can not reach it.
        var server: String
        /// Pages it is reading are in this many notebooks.
        var reading: Int

        private static let key = "notation.service.report"

        static var last: Report? {
            guard let d = UserDefaults.standard.dictionary(forKey: key) else { return nil }
            return Report(program: d["program"] as? Double ?? 0, server: d["server"] as? String ?? "", reading: d["reading"] as? Int ?? 0)
        }

        func save() {
            UserDefaults.standard.set(["program": program, "server": server, "reading": reading] as [String: Any], forKey: Self.key)
            Signal.report.send()
        }

        static func forget() { UserDefaults.standard.removeObject(forKey: key) }
    }

    /// When the service was built: after an update it has to be the new one.
    static let program = ((isService ? Bundle.main.executableURL : Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/NotationSearch.bundle/Contents/MacOS/NotationSearch"))
        .flatMap { try? $0.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate } ?? .distantPast)
        .timeIntervalSinceReferenceDate

    private let agent = SMAppService.agent(plistName: "design.tinyworkshop.notation.search.plist")
    /// It was turned on, though the person may still have to allow it.
    @Published private(set) var isOn = false
    @Published private(set) var needsApproval = false
    @Published private(set) var report: Report?
    @Published private(set) var error: String?

    private init() {
        look()
        guard !isService else { return }
        Signal.report.receive { [weak self] in self?.look() }
    }

    /// It can have been turned off, or allowed, in the settings of the system.
    func look() {
        let status = agent.status
        (isOn, needsApproval) = (status == .enabled || status == .requiresApproval, status == .requiresApproval)
        report = isOn && !needsApproval ? Report.last : nil
    }

    func set(_ on: Bool) {
        error = nil
        do {
            if on {
                // Before it starts: both use the same port.
                AssistantServer.shared.stop()
                Report.forget()
                try agent.register()
            } else {
                try agent.unregister()
            }
        } catch {
            // Waiting to be allowed is no failure.
            if agent.status != .requiresApproval { self.error = error.localizedDescription }
        }
        look()
        AssistantServer.shared.update()
    }

    func openSystemSettings() { SMAppService.openSystemSettingsLoginItems() }

    /// The app was started: a service of another build is replaced, also when it does not
    /// answer any more or was started in another way.
    func appStarted() {
        // Not by a build that is being tested.
        guard isOn, !needsApproval, report?.program != Self.program, testLibraryName == nil else { return }
        Task {
            try? await agent.unregister()
            // The system takes a moment to let it go.
            for _ in 0..<20 {
                try? await Task.sleep(for: .milliseconds(500))
                do {
                    try agent.register()
                    error = nil
                    break
                } catch { self.error = error.localizedDescription }
            }
            look()
            AssistantServer.shared.update()
        }
    }
}

#if os(macOS)
/// What the program does when it is the service.
@MainActor
final class ServiceProgram {
    private static var running: ServiceProgram?

    nonisolated static func run() -> Never {
        DispatchQueue.main.async {
            MainActor.assumeIsolated {
                running = ServiceProgram()
                running?.start()
            }
        }
        // Something to wait for, whatever else comes and goes.
        RunLoop.main.add(NSMachPort(), forMode: .default)
        while true { RunLoop.main.run(mode: .default, before: .distantFuture) }
    }

    private let store = NotebookStore.shared
    private var watching: Set<AnyCancellable> = []
    private var reading: Task<Void, Never>?
    private var forgetting: Task<Void, Never>?
    /// Date of the last change of the notebooks that were read, by id.
    private var read: [String: Int64] = [:]
    /// Long enough for who is writing on another device to stop.
    private static let pause = Duration.seconds(20)

    private func start() {
        let server = AssistantServer.shared
        SearchService.Signal.settings.receive { server.reload() }
        SearchService.Signal.restart.receive { exit(0) }
        server.answered = { [weak self] in self?.forgetSoon() }
        server.$state.removeDuplicates().sink { [weak self] state in
            self?.report(server: state)
            // The app that had the port may be about to leave it.
            if case .failed = state { DispatchQueue.main.asyncAfter(deadline: .now() + 10) { server.update() } }
        }.store(in: &watching)
        store.$notebooks.dropFirst().sink { [weak self] in self?.readSoon($0) }.store(in: &watching)
        store.start()
        server.update()
    }

    private func report(server state: AssistantServer.State? = nil, reading: Int? = nil) {
        var said = SearchService.Report.last ?? .init(program: 0, server: "", reading: 0)
        said.program = SearchService.program
        if let state {
            switch state {
            case .on: said.server = "on"
            case .failed(let why): said.server = why
            case .off, .starting: said.server = ""
            }
        }
        said.reading = reading ?? (self.reading == nil ? 0 : said.reading)
        said.save()
    }

    /// Reads the pages that were not read yet, so that a search finds them at once.
    private func readSoon(_ notebooks: [NotebookSummary]) {
        let new = notebooks.filter { read[$0.info.id] != $0.info.modified }
        guard !new.isEmpty else { return }
        reading?.cancel()
        reading = Task(priority: .background) {
            try? await Task.sleep(for: Self.pause)
            var missing = false
            for (n, nb) in new.enumerated() {
                guard !Task.isCancelled else { return }
                let (found, isComplete) = await DocumentIndex.shared.prepare(nb) { self.report(reading: new.count - n) }
                guard !Task.isCancelled else { return }
                let isShared = await SharedReading.share(nb, access: store.access)
                guard !Task.isCancelled else { return }
                if isComplete, isShared { read[nb.info.id] = nb.info.modified } else { missing = true }
                if found { SpotlightIndex.shared.textChanged(nb.info.id, in: store.notebooks) }
            }
            NSLog("Search is ready: %d notebooks looked at%@", new.count, missing ? ", some are not complete yet" : "")
            reading = nil
            report(reading: 0)
            forgetSoon()
            // Documents that were not downloaded yet, or notebooks that could not be written to.
            guard missing else { return }
            try? await Task.sleep(for: .seconds(600))
            if reading == nil { readSoon(store.notebooks) }
        }
    }

    /// Release text after the indexing pass.
    private func forgetSoon() {
        forgetting?.cancel()
        forgetting = Task {
            try? await Task.sleep(for: .seconds(60))
            guard !Task.isCancelled else { return }
            await HandwritingReader.shared.forgetMemory()
            await DocumentIndex.shared.forgetMemory()
        }
    }
}

/// Leaves in the notebooks what was read in them, for devices that can not recognize
/// text (`recognized.rs`). Only the service does it.
enum SharedReading {
    /// A line of the log: of handwriting or of a scanned page.
    private struct Item: Encodable {
        var type: String
        var key: UInt64?
        var languages: [String]?
        var readings: [ScannedText]?
        var asset: String?
        var page: Int?
        var turns: Int?
        var reading: ScannedText?
    }

    /// False if it could not. `access`: what lets the program in the folder, until the end.
    static func share(_ notebook: NotebookSummary, access: LibraryFolder.Access?) async -> Bool {
        var items: [Item] = []
        for page in notebook.info.pages {
            if page.ink != 0, let writing = await HandwritingReader.shared.known(page, of: notebook.info.id) {
                items += writing.lines.map { Item(type: "line", key: $0.key, languages: writing.languages, readings: $0.readings) }
            }
            if let bg = page.background, let scanned = ScanReader.cached(bg) {
                items.append(Item(type: "scan", asset: bg.asset, page: bg.page, turns: bg.turns, reading: scanned))
            }
        }
        guard !items.isEmpty else { return true }
        guard let data = try? JSONEncoder().encode(items) else { return false }
        let (json, package) = (String(decoding: data, as: UTF8.self), notebook.url)
        return await Task.detached(priority: .background) {
            withExtendedLifetime(access) { write(json, to: package) }
        }.value
    }

    private static func write(_ json: String, to package: URL) -> Bool {
        let device = DeviceIdentity.id
        // Most times there is nothing new, and nobody has to wait for it.
        var added = Core.addRecognized(json, to: package, device: device, onlyLook: true)
        if added > 0 {
            var error: NSError?
            let log = package.appendingPathComponent("recognized/\(device).jsonl")
            added = -1
            NSFileCoordinator().coordinate(writingItemAt: log, options: .forMerging, error: &error) { _ in
                added = Core.addRecognized(json, to: package, device: device, onlyLook: false)
            }
            if let error {
                NSLog("Text could not be shared: %@", error.localizedDescription)
                return false
            }
        }
        if added < 0 { NSLog("Text could not be shared: %@", CoreError.last().localizedDescription) }
        return added >= 0
    }
}
#endif
#endif
