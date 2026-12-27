#if targetEnvironment(macCatalyst) || os(macOS)
import Combine
import Foundation
import NotationCoreFFI

/// Keeps the notebooks of the library also in a second folder, in both directions: so
/// devices reached by different sync services share them through this Mac. The rules are
/// in the core (`bridge.rs`). The service does it when it is on, also with the app closed
/// (`SearchService`); without it, or if it does not answer, the app while it is open.
@MainActor
final class LibraryCopy: ObservableObject {
    static let shared = LibraryCopy()

    /// Name of the folder; nil: there is none.
    @Published private(set) var name: String?
    /// Why something could not be done, the last time.
    @Published private(set) var error: String?
    /// Everything was the same in both at the last look.
    @Published private(set) var isUpToDate = false

    private var folder = LibraryFolder.saved(.copy)
    private var access: LibraryFolder.Access?
    private var timer: Timer?
    private var isWorking = false
    /// How it goes for the service, which has no windows to say it.
    private struct Report {
        var folder: String, isUpToDate: Bool, error: String?, date: Date

        private static let key = "notation.libraryCopy.report"
        private static var written: Report?

        /// Nil if the service said nothing for a while.
        static var last: Report? {
            guard let d = UserDefaults.standard.dictionary(forKey: key), let date = d["date"] as? Date, abs(date.timeIntervalSinceNow) < 60 else { return nil }
            return Report(folder: d["folder"] as? String ?? "", isUpToDate: d["isUpToDate"] as? Bool ?? false, error: d["error"] as? String, date: date)
        }

        @MainActor func save() {
            if let old = Self.written, old.folder == folder, old.isUpToDate == isUpToDate, old.error == error, date.timeIntervalSince(old.date) < 20 { return }
            Self.written = self
            var d: [String: Any] = ["folder": folder, "isUpToDate": isUpToDate, "date": date]
            d["error"] = error
            UserDefaults.standard.set(d, forKey: Self.key)
        }
    }

    private init() { name = folder?.name }

    func start() {
        guard timer == nil, folder != nil else { return }
        let timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.look() } }
        timer.tolerance = 2
        self.timer = timer
        look()
    }

    // MARK: - Choosing

    /// Uses a folder just picked. The notebooks in it and in the library are joined.
    func use(_ picked: URL) async {
        do {
            let (folder, access) = try await Task.detached { try LibraryFolder.pick(picked, for: .copy) }.value
            func path(_ url: URL) -> String { url.resolvingSymlinksInPath().standardizedFileURL.path + "/" }
            guard let root = NotebookStore.shared.rootURL else { return }
            guard !path(root).hasPrefix(path(access.root)), !path(access.root).hasPrefix(path(root)) else {
                error = loc("Choose a folder that is not the one of the notebooks, nor inside it or around it.")
                return
            }
            stop()
            (self.folder, self.access, name) = (folder, access, folder.name)
            folder.save()
            start()
            SearchService.Signal.restart.send()
        } catch {
            self.error = loc("This folder can not be used: \(error.localizedDescription)")
        }
    }

    /// What is in the folder stays there.
    func forget() {
        stop()
        LibraryFolder.forget(.copy)
        SearchService.Signal.restart.send()
    }

    private func stop() {
        timer?.invalidate()
        (timer, folder, access, name, error, isUpToDate) = (nil, nil, nil, nil, nil, false)
    }

    // MARK: - Working

    private func look() {
        let store = NotebookStore.shared
        guard !isWorking, let folder, let main = store.rootURL, store.moving == nil else { return }
        if !isService, SearchService.shared.isOn, !SearchService.shared.needsApproval, let report = Report.last, report.folder == folder.name {
            (isUpToDate, error) = (report.isUpToDate, report.error)
            return
        }
        isWorking = true
        // Kept until the end: it is what lets the app in the folders.
        let (scope, known) = (store.access, access)
        Task.detached(priority: .utility) {
            let copy = known.flatMap { LibraryFolder.isThere($0.root) ? $0 : nil } ?? folder.open()
            let outcome = copy.flatMap { copy in withExtendedLifetime(scope) { Self.pass(main: main, copy: copy.root) } }
            await MainActor.run {
                self.isWorking = false
                // Another folder was chosen meanwhile.
                guard self.folder?.isSame(as: folder) == true, store.rootURL == main else { return }
                self.access = copy
                defer { if isService { Report(folder: folder.name, isUpToDate: self.isUpToDate, error: self.error, date: .now).save() } }
                guard copy != nil else {
                    self.isUpToDate = false
                    self.error = loc("The folder is not available now.")
                    return
                }
                guard let outcome else { return }
                self.isUpToDate = outcome.error == nil
                self.error = outcome.error
            }
        }
    }

    private struct Plan: Decodable {
        struct Changed: Codable { var name: String, seen: String, copy: String }
        var join: [Changed]
        var gone: [String]
        /// Made secure, or not any more: all that is in them is in others, in both folders.
        var replaced: [String]
        var replacedMain: [String]
    }

    private struct Outcome {
        var error: String?
    }

    /// Nil if the other program is at it.
    nonisolated private static func pass(main: URL, copy: URL) -> Outcome? {
        let fm = FileManager.default
        guard let support = try? fm.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true) else { return nil }
        let test = UserDefaults.standard.string(forKey: "testLibrary").map { ".test-\($0)" } ?? ""
        let place = support.appendingPathComponent("Notation Copy\(test)", isDirectory: true)
        try? fm.createDirectory(at: place, withIntermediateDirectories: true)
        let lock = open(place.appendingPathComponent("lock").path, O_CREAT | O_RDWR | O_CLOEXEC, 0o600)
        guard lock >= 0 else { return nil }
        defer { close(lock) }
        guard flock(lock, LOCK_EX | LOCK_NB) == 0 else { return nil }

        var out = Outcome()
        let state = place.appendingPathComponent("state.json").path
        func currentPlan() -> Plan? {
            guard let json = Core.takeString(nt_bridge_plan_json(main.path, copy.path, state)) else {
                out.error = CoreError.last().localizedDescription
                return nil
            }
            do { return try JSONDecoder().decode(Plan.self, from: Data(json.utf8)) }
            catch { out.error = error.localizedDescription; return nil }
        }
        guard let plan = currentPlan() else { return out }
        // A temporary I/O failure can clear without any file changing.
        for item in plan.join {
            if let why = join(item.name, main: main, copy: copy) {
                out.error = out.error ?? why
            } else if let json = try? JSONEncoder().encode(item), !nt_bridge_joined(main.path, copy.path, state, String(decoding: json, as: UTF8.self)) {
                out.error = CoreError.last().localizedDescription
            }
        }
        // A join can take long enough for another device to send new edits.
        // Recheck each decision inside the coordinated write, including the
        // replacement in both folders, before disposing of the old package.
        func remove(_ names: KeyPath<Plan, [String]>, from root: URL, permanently: Bool = false) {
            for name in plan[keyPath: names] {
                var error: NSError?
                let item = root.appendingPathComponent(name, isDirectory: true)
                NSFileCoordinator().coordinate(writingItemAt: item, options: .forDeleting, error: &error) { url in
                    guard url.standardizedFileURL == item.standardizedFileURL,
                          currentPlan()?[keyPath: names].contains(name) == true else { return }
                    do {
                        if permanently { try fm.removeItem(at: url) }
                        else { try fm.trashItem(at: url, resultingItemURL: nil) }
                    } catch { out.error = error.localizedDescription }
                }
                if let error { out.error = error.localizedDescription }
            }
        }
        remove(\.gone, from: copy)
        // The old package can contain clear text of a now secure notebook.
        remove(\.replaced, from: copy, permanently: true)
        remove(\.replacedMain, from: main)
        if let why = joinFolders(main: main, copy: copy) { out.error = why }
        return out
    }

    /// Returns why it could not.
    nonisolated private static func join(_ name: String, main: URL, copy: URL) -> String? {
        let (here, there) = (main.appendingPathComponent(name, isDirectory: true), copy.appendingPathComponent(name, isDirectory: true))
        var error: NSError?
        var result: Int32 = -1
        var why: String?
        func bring() {
            result = nt_bridge_bring(main.path, copy.path, name)
            if result < 0 { why = CoreError.last().localizedDescription }
        }
        if FileManager.default.fileExists(atPath: here.path) {
            // The read brings what is still in the cloud.
            NSFileCoordinator().coordinate(readingItemAt: here, options: [], error: &error) { _ in bring() }
        } else {
            bring()
        }
        if let why = error?.localizedDescription ?? why { return why }
        guard result == 1 else { return nil }
        NSFileCoordinator().coordinate(writingItemAt: here, options: .forMerging, error: &error) { _ in why = Core.mergePackage(there, into: here) }
        return error?.localizedDescription ?? why
    }

    nonisolated private static func joinFolders(main: URL, copy: URL) -> String? {
        guard nt_bridge_library(main.path, copy.path, false) >= 0 else { return CoreError.last().localizedDescription }
        let missing = nt_bridge_library(copy.path, main.path, true)
        guard missing != 0 else { return nil }
        guard missing > 0 else { return CoreError.last().localizedDescription }
        var error: NSError?
        var why: String?
        NSFileCoordinator().coordinate(writingItemAt: main.appendingPathComponent("library", isDirectory: true), options: .forMerging, error: &error) { _ in
            if nt_bridge_library(copy.path, main.path, false) < 0 { why = CoreError.last().localizedDescription }
        }
        return error?.localizedDescription ?? why
    }
}
#endif
