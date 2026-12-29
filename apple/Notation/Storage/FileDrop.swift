import SwiftUI
import UniformTypeIdentifiers

extension UTType {
    static let notebook = UTType(exportedAs: "design.tinyworkshop.notation.notebook", conformingTo: .package)
}

/// A file another app gave to open; access to it ends with the last reference.
final class OpenedFile {
    let url: URL
    private let isScoped: Bool

    init(_ url: URL) {
        self.url = url
        isScoped = url.startAccessingSecurityScopedResource()
    }

    deinit {
        if isScoped { url.stopAccessingSecurityScopedResource() }
        // Some apps hand over a copy inside the app's own Documents/Inbox directory.
        let folder = url.deletingLastPathComponent().resolvingSymlinksInPath().standardizedFileURL
        let inbox = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first?
            .appendingPathComponent("Inbox", isDirectory: true).resolvingSymlinksInPath().standardizedFileURL
        if let inbox, folder == inbox {
            try? FileManager.default.removeItem(at: url)
        }
    }
}

/// PDFs and notebooks dragged from other apps.
enum FileDrop {
    /// On the Mac some apps say only that it is a file.
    static let pages: [UTType] = isMac ? [.pdf, .fileURL] : [.pdf]
    static let files: [UTType] = [.notebook] + pages

    struct Loaded {
        /// Copies, in a folder to be removed with `discard`.
        var files: [URL] = []
        var error: String?
        fileprivate var folder: URL?

        func discard() { if let folder { try? FileManager.default.removeItem(at: folder) } }
    }

    /// Copies what was dropped. To be called while the drop is handled: later the
    /// files can no longer be asked for. `then` runs on the main thread.
    static func load(_ providers: [NSItemProvider], then: @escaping @MainActor (Loaded) -> Void) {
        let fm = FileManager.default
        let folder = fm.temporaryDirectory.appendingPathComponent("drop-\(UUID().uuidString)", isDirectory: true)
        let group = DispatchGroup(), lock = NSLock()
        var results: [Int: Result<URL, Error>] = [:]

        for (i, provider) in providers.enumerated() {
            var name = provider.suggestedName
            /// The file is there only during the call.
            func take(_ url: URL?, _ error: Error?) {
                let result = Result {
                    guard let url else { throw error ?? CoreError(message: loc("The file could not be read.")) }
                    guard ["pdf", Core.packageExtension].contains(url.pathExtension.lowercased()) else {
                        throw CoreError(message: loc("“\(url.lastPathComponent)” is not a PDF or a notebook."))
                    }
                    return try copy(url, to: folder.appendingPathComponent("\(i)", isDirectory: true), name: name)
                }
                lock.withLock { results[i] = result }
                group.leave()
            }
            func load() {
                if provider.hasItemConformingToTypeIdentifier(UTType.notebook.identifier) {
                    // A package is a folder, and not every app hands over a folder in the same way.
                    provider.loadInPlaceFileRepresentation(forTypeIdentifier: UTType.notebook.identifier) { url, _, error in
                        if let url { return take(url, nil) }
                        provider.loadFileRepresentation(forTypeIdentifier: UTType.notebook.identifier) { url, _ in
                            if let url { return take(url, nil) }
                            guard provider.canLoadObject(ofClass: URL.self) else { return take(nil, error) }
                            _ = provider.loadObject(ofClass: URL.self) { url, _ in take(url, error) }
                        }
                    }
                } else if provider.hasItemConformingToTypeIdentifier(UTType.pdf.identifier) {
                    provider.loadFileRepresentation(forTypeIdentifier: UTType.pdf.identifier) { url, error in take(url, error) }
                } else {
                    _ = provider.loadObject(ofClass: URL.self) { url, error in take(url, error) }
                }
            }
            group.enter()
            if name == nil, provider.canLoadObject(ofClass: URL.self) {
                // The copy handed over is called after its type, not as the file.
                _ = provider.loadObject(ofClass: URL.self) { url, _ in
                    if let url, url.isFileURL { name = url.lastPathComponent }
                    load()
                }
            } else {
                load()
            }
        }
        group.notify(queue: .main) {
            var loaded = Loaded(folder: folder)
            for i in providers.indices {
                switch results[i] {
                case .success(let url): loaded.files.append(url)
                case .failure(let error): loaded.error = error.localizedDescription
                case nil: break
                }
            }
            MainActor.assumeIsolated { then(loaded) }
        }
    }

    /// `name`: what the other app calls it; the file handed over can have any name.
    private static func copy(_ url: URL, to folder: URL, name: String?) throws -> URL {
        let isScoped = url.startAccessingSecurityScopedResource()
        defer { if isScoped { url.stopAccessingSecurityScopedResource() } }
        var file = (name ?? "").replacingOccurrences(of: "/", with: "-")
        if file.isEmpty || file.hasPrefix(".") { file = url.lastPathComponent }
        if (file as NSString).pathExtension.lowercased() != url.pathExtension.lowercased() { file += "." + url.pathExtension }
        let dest = folder.appendingPathComponent(file)
        var coordinationError: NSError?
        var result: Result<Void, Error> = .failure(CoreError(message: loc("The file could not be read.")))
        NSFileCoordinator().coordinate(readingItemAt: url, options: .withoutChanges, error: &coordinationError) { url in
            result = Result {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                try FileManager.default.copyItem(at: url, to: dest)
            }
        }
        if let coordinationError { throw coordinationError }
        try result.get()
        return dest
    }
}

extension View {
    /// Takes notebooks and folders dragged in the app (see `ListDrag`), and with
    /// `files` also PDFs and notebooks from other apps.
    func listDrop(isTargeted: Binding<Bool>, items: (([String]) -> Bool)? = nil, files: (([NSItemProvider]) -> Bool)? = nil) -> some View {
        onDrop(of: (items == nil ? [] : [UTType.utf8PlainText]) + (files == nil ? [] : FileDrop.files), isTargeted: isTargeted) { providers in
            let outside = providers.filter { p in FileDrop.files.contains { p.hasItemConformingToTypeIdentifier($0.identifier) } }
            if let files, !outside.isEmpty { return files(outside) }
            guard let items, !providers.isEmpty else { return false }
            let group = DispatchGroup(), lock = NSLock()
            var dropped: [String] = []
            for provider in providers where provider.canLoadObject(ofClass: String.self) {
                group.enter()
                _ = provider.loadObject(ofClass: String.self) { text, _ in
                    if let text { lock.withLock { dropped.append(text) } }
                    group.leave()
                }
            }
            group.notify(queue: .main) { _ = items(dropped) }
            return true
        }
    }
}

/// PDFs dropped on an open notebook go after the page they are over.
struct PageDrop: DropDelegate {
    var page: (CGPoint) -> Int?
    /// Page they would go after, while they are over the canvas.
    @Binding var target: Int?
    var insert: ([NSItemProvider], Int?) -> Void

    func validateDrop(info: DropInfo) -> Bool { info.hasItemsConforming(to: FileDrop.pages) }
    func dropEntered(info: DropInfo) { target = page(info.location) }
    func dropUpdated(info: DropInfo) -> DropProposal? {
        let new = page(info.location)
        if new != target { target = new }
        return DropProposal(operation: .copy)
    }
    func dropExited(info: DropInfo) { target = nil }
    func performDrop(info: DropInfo) -> Bool {
        let after = page(info.location)
        target = nil
        insert(info.itemProviders(for: FileDrop.pages), after)
        return true
    }
}

/// What is dragged in the list, or selected in it: notebooks by their ids and folders by
/// their paths, one per line.
enum ListDrag {
    private static let prefix = "folder:"
    static func notebooks(in item: String) -> [String] { lines(item).filter { !$0.hasPrefix(prefix) } }
    static func folder(_ path: String) -> String { prefix + path }
    static func folders(in item: String) -> [String] { lines(item).filter { $0.hasPrefix(prefix) }.map { String($0.dropFirst(prefix.count)) } }
    private static func lines(_ item: String) -> [String] { item.split(separator: "\n").map(String.init) }
}
