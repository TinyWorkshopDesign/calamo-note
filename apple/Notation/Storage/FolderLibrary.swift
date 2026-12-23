import Foundation
import NotationCoreFFI

/// A folder of the notebook list. Its identity is its path, `Parent/Child`.
struct NotebookFolder: Identifiable, Hashable {
    var path: String
    /// `#rrggbb`; empty: the app's color.
    var color = ""
    /// Name of a `FolderSymbol`; empty: none.
    var symbol = ""

    var id: String { path }
    var name: String { Self.name(path) }
    var parent: String { Self.parent(path) }

    /// Levels the app offers; deeper ones, from another version, are shown anyway.
    static let maxDepth = 2

    static func name(_ path: String) -> String { path.split(separator: "/").last.map(String.init) ?? "" }
    static func parent(_ path: String) -> String { path.split(separator: "/").dropLast().joined(separator: "/") }
    static func depth(_ path: String) -> Int { path.split(separator: "/").count }
    static func join(_ parent: String, _ name: String) -> String { parent.isEmpty ? name : "\(parent)/\(name)" }

    /// The folder itself and those it is in, from the outermost.
    static func chain(_ path: String) -> [String] {
        var out: [String] = []
        for name in path.split(separator: "/") { out.append(join(out.last ?? "", String(name))) }
        return out
    }

    /// A name as it can be used in a path.
    static func clean(_ name: String) -> String {
        name.replacingOccurrences(of: "/", with: "-").components(separatedBy: .newlines).joined(separator: " ").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func contains(_ other: String) -> Bool { other == path || other.hasPrefix(path + "/") }
}

/// The folders as recorded beside the notebooks (`library/` in docs/file-format.md).
enum FolderLibrary {
    struct Entry: Decodable, Equatable {
        var path: String
        var listed: Bool
        var color: String
        var symbol: String
    }

    enum Change: Encodable {
        case listed(String, Bool)
        case style(String, color: String, symbol: String)

        private enum Key: String, CodingKey { case type, folder, listed, color, symbol }

        func encode(to encoder: Encoder) throws {
            var c = encoder.container(keyedBy: Key.self)
            switch self {
            case .listed(let folder, let listed):
                try c.encode("setFolderListed", forKey: .type)
                try c.encode(folder, forKey: .folder)
                try c.encode(listed, forKey: .listed)
            case .style(let folder, let color, let symbol):
                try c.encode("setFolderStyle", forKey: .type)
                try c.encode(folder, forKey: .folder)
                try c.encode(color, forKey: .color)
                try c.encode(symbol, forKey: .symbol)
            }
        }
    }

    /// Entries by path; nil if they can not be read now.
    static func read(_ root: URL) -> [String: Entry]? {
        guard let json = Core.takeString(nt_library_folders_json(root.path)),
              let list = try? JSONDecoder().decode([Entry].self, from: Data(json.utf8)) else { return nil }
        return Dictionary(list.map { ($0.path, $0) }, uniquingKeysWith: { $1 })
    }

    static func write(_ changes: [Change], in root: URL) throws {
        guard !changes.isEmpty else { return }
        let json = String(decoding: try JSONEncoder().encode(changes), as: UTF8.self)
        let device = DeviceIdentity.id
        var coordinationError: NSError?
        var result: Result<Void, Error> = .success(())
        NSFileCoordinator().coordinate(writingItemAt: root.appendingPathComponent("library/\(device).jsonl"),
                                       options: .forMerging, error: &coordinationError) { _ in
            if !nt_library_change(root.path, device, json) { result = .failure(CoreError.last()) }
        }
        if let coordinationError { throw coordinationError }
        try result.get()
    }
}
