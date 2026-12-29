#if targetEnvironment(macCatalyst) || os(macOS)
import Foundation
import Network
import Security

/// Lets the AI apps of this Mac use the notebooks, with the Model Context Protocol over
/// HTTP. Only programs on this computer can reach it, and only with its key; it runs
/// while the app does, if it was turned on, or in the service that is always there
/// (`SearchService`). The present revision of the protocol and those with a handshake
/// are both spoken; there are no sessions in either.
@MainActor
final class AssistantServer: ObservableObject {
    static let shared = AssistantServer()
    #if DEBUG
    /// Tests can have another one: `-testPort <n>`.
    static let port = UInt16(exactly: UserDefaults.standard.integer(forKey: "testPort")).flatMap { $0 == 0 ? nil : $0 } ?? 47_811
    #else
    static let port: UInt16 = 47_811
    #endif
    static var address: String { "http://127.0.0.1:\(port)/mcp" }

    enum State: Equatable {
        case off, starting, on
        case failed(String)
    }

    @Published private(set) var state = State.off
    @Published private(set) var key: String
    /// Called after each answer.
    var answered: () -> Void = {}
    private var listener: NWListener?
    private static let keyKey = "notation.assist.key"

    private static func loadKey() -> String {
        #if DEBUG
        if testLibraryName != nil { return UserDefaults.standard.string(forKey: keyKey) ?? "" }
        #endif
        if let saved = ServiceSecret.read(keyKey) {
            UserDefaults.standard.removeObject(forKey: keyKey)
            return saved
        }
        guard let old = UserDefaults.standard.string(forKey: keyKey), !old.isEmpty,
              ServiceSecret.write(old, for: keyKey) else { return "" }
        UserDefaults.standard.removeObject(forKey: keyKey)
        return old
    }

    private init() { key = Self.loadKey() }

    /// Another key: programs that have the old one are kept out.
    func renewKey() {
        var bytes = [UInt8](repeating: 0, count: 24)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { return }
        let next = bytes.map { String(format: "%02x", $0) }.joined()
        if testLibraryName != nil {
            UserDefaults.standard.set(next, forKey: Self.keyKey)
        } else {
            guard ServiceSecret.write(next, for: Self.keyKey) else {
                stop()
                state = .failed(loc("No key could be made."))
                return
            }
            UserDefaults.standard.removeObject(forKey: Self.keyKey)
        }
        key = next
        if !isService { SearchService.Signal.settings.send() }
    }

    func stop() {
        listener?.cancel()
        (listener, state) = (nil, .off)
    }

    /// In the service: the settings were changed in the app.
    func reload() {
        key = Self.loadKey()
        update()
    }

    /// Starts or stops, as chosen in the settings.
    func update() {
        let isWanted = UserDefaults.standard.bool(forKey: Assistant.serverKey)
        // Made by the app, that shows it.
        if isWanted, key.isEmpty, !isService { renewKey() }
        if !isService { SearchService.Signal.settings.send() }
        guard isWanted, isService || !SearchService.shared.isOn else { return stop() }
        guard !key.isEmpty else {
            stop()
            state = .failed(loc("No key could be made."))
            return
        }
        guard listener == nil else { return }
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: NWEndpoint.Port(rawValue: Self.port)!)
        parameters.allowLocalEndpointReuse = false
        do {
            let new = try NWListener(using: parameters)
            state = .starting
            new.stateUpdateHandler = { [weak self] now in
                MainActor.assumeIsolated {
                    guard let self, self.listener === new else { return }
                    switch now {
                    case .ready: self.state = .on
                    case .failed(let error), .waiting(let error):
                        new.cancel()
                        (self.listener, self.state) = (nil, .failed(error.localizedDescription))
                    default: break
                    }
                }
            }
            new.newConnectionHandler = { connection in
                MainActor.assumeIsolated {
                    guard HTTPConnection.activeCount < HTTPConnection.maxConnections else {
                        connection.cancel()
                        return
                    }
                    HTTPConnection(connection) {
                        defer { self.answered() }
                        return await self.answer($0)
                    }.start()
                }
            }
            listener = new
            new.start(queue: .main)
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    // MARK: - Protocol

    private static let modern = "2026-07-28"
    private static let handshake = ["2025-11-25", "2025-06-18", "2025-03-26"]
    private static let about: [String: Any] = ["name": "notation", "title": "Calamo Note", "version": Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "0"]
    private static let instructions = """
        The person's handwritten and typed notebooks. Search first, then read the pages found. Handwriting is recognized by the \
        computer and can have mistakes: look at the picture of a page when words do not make sense, or for drawings. \
        Text can be added, but nothing can be changed or deleted. Notes the person keeps secure are not here.
        """

    private struct Failure: Error {
        var code: Int
        var message: String
        var status = 200
        var data: [String: Any]?
    }

    fileprivate func authorized(_ headers: [String: String]) -> Bool {
        guard !key.isEmpty, let given = headers["authorization"] else { return false }
        return Self.isSame(given, "Bearer \(key)")
    }

    func answer(_ request: HTTPRequest) async -> HTTPResponse {
        // A web page must not reach it through the browser.
        let hosts = ["127.0.0.1:\(Self.port)", "localhost:\(Self.port)"]
        guard let host = request.headers["host"], hosts.contains(host.lowercased()),
              request.headers["origin"].map({ hosts.map { "http://" + $0 }.contains($0.lowercased()) }) ?? true else { return HTTPResponse(status: 403) }
        guard request.path == "/mcp" else { return HTTPResponse(status: 404) }
        guard authorized(request.headers) else {
            return HTTPResponse(status: 401, headers: ["WWW-Authenticate": "Bearer"])
        }
        guard request.method == "POST" else { return HTTPResponse(status: 405, headers: ["Allow": "POST"]) }
        guard let body = try? JSONSerialization.jsonObject(with: request.body) as? [String: Any], let method = body["method"] as? String else {
            return Self.reply(id: nil, failure: Failure(code: -32700, message: "Not a request in JSON.", status: 400))
        }
        guard let id = body["id"] else { return HTTPResponse(status: 202) }
        let params = body["params"] as? [String: Any] ?? [:]
        do {
            let isModern = try Self.isModern(request, method: method, params: params)
            var result = try await run(method, params, isModern: isModern)
            if isModern {
                result["resultType"] = "complete"
                result["_meta"] = ["io.modelcontextprotocol/serverInfo": Self.about]
            }
            return Self.json(["jsonrpc": "2.0", "id": id, "result": result])
        } catch let failure as Failure {
            return Self.reply(id: id, failure: failure)
        } catch {
            return Self.reply(id: id, failure: Failure(code: -32603, message: error.localizedDescription))
        }
    }

    /// Takes the same time wherever they differ.
    private static func isSame(_ a: String, _ b: String) -> Bool {
        let (a, b) = (Array(a.utf8), Array(b.utf8))
        return a.count == b.count && zip(a, b).reduce(0) { $0 | ($1.0 ^ $1.1) } == 0
    }

    /// Whether a request follows the present revision, where each says all about itself.
    private static func isModern(_ request: HTTPRequest, method: String, params: [String: Any]) throws -> Bool {
        let header = request.headers["mcp-protocol-version"]
        let version = (params["_meta"] as? [String: Any])?["io.modelcontextprotocol/protocolVersion"] as? String
        if version == nil, header == nil || handshake.contains(header!) || method == "initialize" { return false }
        guard let header, version == nil || version == header else { throw Failure(code: -32020, message: "The version in the headers is not that of the request.", status: 400) }
        guard header == modern else {
            throw Failure(code: -32022, message: "Unsupported protocol version", status: 400, data: ["supported": [modern] + handshake, "requested": header])
        }
        guard version != nil else { throw Failure(code: -32602, message: "The request does not say its version in _meta.", status: 400) }
        let name = params["name"] as? String
        guard request.headers["mcp-method"] == method, method != "tools/call" || request.headers["mcp-name"] == name else {
            throw Failure(code: -32020, message: "Mcp-Method or Mcp-Name is not that of the request.", status: 400)
        }
        return true
    }

    private func run(_ method: String, _ params: [String: Any], isModern: Bool) async throws -> [String: Any] {
        switch method {
        case "initialize" where !isModern:
            let wanted = params["protocolVersion"] as? String ?? ""
            return ["protocolVersion": Self.handshake.contains(wanted) ? wanted : Self.handshake[0], "capabilities": ["tools": [String: Any]()],
                    "serverInfo": Self.about, "instructions": Self.instructions]
        case "ping" where !isModern: return [:]
        case "server/discover" where isModern:
            return ["supportedVersions": [Self.modern] + Self.handshake, "capabilities": ["tools": [String: Any]()], "instructions": Self.instructions,
                    "ttlMs": 3_600_000, "cacheScope": "private"]
        case "tools/list":
            var result: [String: Any] = ["tools": AssistantTool.all.map(\.description)]
            if isModern { result.merge(["ttlMs": 3_600_000, "cacheScope": "private"]) { $1 } }
            return result
        case "tools/call":
            guard let name = params["name"] as? String, let tool = AssistantTool.all.first(where: { $0.name == name }) else {
                throw Failure(code: -32602, message: "Unknown tool: \(params["name"] as? String ?? "")")
            }
            do {
                return ["content": try await tool.run(AssistantTool.Arguments(values: params["arguments"] as? [String: Any] ?? [:])), "isError": false]
            } catch {
                return ["content": [AssistantTool.text(error.localizedDescription)], "isError": true]
            }
        default: throw Failure(code: -32601, message: "Unknown method: \(method)", status: isModern ? 404 : 200)
        }
    }

    private static func reply(id: Any?, failure: Failure) -> HTTPResponse {
        var error: [String: Any] = ["code": failure.code, "message": failure.message]
        if let data = failure.data { error["data"] = data }
        return json(["jsonrpc": "2.0", "id": id ?? NSNull(), "error": error], status: failure.status)
    }

    private static func json(_ object: [String: Any], status: Int = 200) -> HTTPResponse {
        HTTPResponse(status: status, headers: ["Content-Type": "application/json"], body: (try? JSONSerialization.data(withJSONObject: object)) ?? Data())
    }
}

/// A tool as the protocol describes it.
@MainActor
struct AssistantTool {
    struct Arguments {
        var values: [String: Any]
        func string(_ name: String) -> String { values[name] as? String ?? "" }
        func int(_ name: String) -> Int? { (values[name] as? NSNumber)?.intValue }
        func bool(_ name: String) -> Bool { values[name] as? Bool ?? false }
        func required(_ name: String) throws -> String {
            guard let s = values[name] as? String, !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw CoreError(message: "“\(name)” is missing.") }
            return s
        }
    }

    var name: String
    var title: String
    var about: String
    var parameters: [(name: String, type: String, about: String)]
    var required: [String] = []
    var isReading = true
    var run: (Arguments) async throws -> [[String: Any]]

    var description: [String: Any] {
        ["name": name, "title": title, "description": about,
         "inputSchema": ["type": "object", "additionalProperties": false, "required": required,
                         "properties": Dictionary(uniqueKeysWithValues: parameters.map { ($0.name, ["type": $0.type, "description": $0.about]) })] as [String: Any],
         "annotations": ["title": title, "readOnlyHint": isReading, "destructiveHint": false, "idempotentHint": isReading, "openWorldHint": false] as [String: Any]]
    }

    static func text(_ s: String) -> [String: Any] { ["type": "text", "text": s] }

    private static func json(_ object: Any) -> [[String: Any]] {
        let data = try? JSONSerialization.data(withJSONObject: object, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
        return [text(data.flatMap { String(data: $0, encoding: .utf8) } ?? "")]
    }

    private static func about(_ nb: NotebookSummary) -> [String: Any] {
        ["id": nb.info.id, "title": nb.title, "folder": nb.info.folder, "pages": nb.info.pages.count, "modified": nb.info.modifiedDate.ISO8601Format()]
    }

    private static let mostPages = 20
    private static let mostHits = 100

    static let all = [
        AssistantTool(name: "list_notebooks", title: "List notebooks", about: "Lists the notebooks, the last changed first: id, title, folder, number of pages, date.",
                      parameters: [("query", "string", "Only those with these words in the title."), ("folder", "string", "Only those in this folder, such as School/Physics.")]) { a in
            json(try await Assistant().notebooks(matching: a.string("query"), in: a.string("folder")).map(about))
        },
        AssistantTool(name: "search_notes", title: "Search notes",
                      about: "Finds a word or a phrase in titles, handwriting, typed text, PDFs and scans. Case and accents do not matter. Gives notebook, page and the text around.",
                      parameters: [("text", "string", "What to look for: a word or a few that follow each other."), ("limit", "integer", "How many results at most (30 if not given).")],
                      required: ["text"]) { a in
            let (hits, isComplete) = try await Assistant().search(try a.required("text"), limit: min(max(a.int("limit") ?? 30, 1), mostHits))
            let found = hits.map { hit -> [String: Any] in
                var out: [String: Any] = ["notebook": hit.notebook.info.id, "title": hit.notebook.title, "text": hit.text]
                if let page = hit.page { out["page"] = page }
                return out
            }
            return json(["found": found, "complete": isComplete])
                + (isComplete ? [] : [text("There can be more: there are more results than asked for, or pages still being read. Search again in a while.")])
        },
        AssistantTool(name: "read_notebook", title: "Read a notebook", about: "Gives the text of the pages of a notebook, at most \(mostPages) at a time. Handwriting is recognized and can have mistakes.",
                      parameters: [("notebook", "string", "Its id."), ("first_page", "integer", "From 1, the first if not given."), ("last_page", "integer", "The last page to read.")],
                      required: ["notebook"]) { a in
            let assistant = Assistant()
            let nb = try await assistant.notebook(try a.required("notebook"))
            let count = nb.info.pages.count, first = max(a.int("first_page") ?? 1, 1)
            guard first <= count else { throw CoreError(message: "It has \(count) pages.") }
            let last = min(max(a.int("last_page") ?? count, first), first + mostPages - 1, count)
            let pages = await assistant.text(of: nb, pages: first...last)
            let read = pages.map { "--- Page \($0.number) ---\n\($0.text.isEmpty ? "(no text)" : $0.text)" }.joined(separator: "\n\n")
            return [text("\(nb.title), pages \(first) to \(last) of \(count)\n\n\(read)")]
        },
        AssistantTool(name: "view_page", title: "Look at a page", about: "Gives a picture of a page as it looks: for drawings, formulas, or handwriting that was not recognized well.",
                      parameters: [("notebook", "string", "The id of the notebook."), ("page", "integer", "From 1.")], required: ["notebook", "page"]) { a in
            let assistant = Assistant()
            let nb = try await assistant.notebook(try a.required("notebook"))
            guard let page = a.int("page"), let picture = await assistant.picture(of: nb, page: page) else {
                throw CoreError(message: "There is no such page: it has \(nb.info.pages.count).")
            }
            return [["type": "image", "data": picture.base64EncodedString(), "mimeType": "image/jpeg"]]
        },
        AssistantTool(name: "create_notebook", title: "Make a notebook", about: "Makes a new notebook, with text in it if given. The text is plain, not Markdown.",
                      parameters: [("title", "string", "Its title."), ("text", "string", "What to write in it."), ("folder", "string", "Where, such as School/Physics; made if it is not there.")],
                      required: ["title"], isReading: false) { a in
            json(about(try await Assistant().create(title: try a.required("title"), text: a.string("text"), folder: a.string("folder"))))
        },
        AssistantTool(name: "add_text", title: "Add text to a notebook",
                      about: "Adds text at the end of a notebook, on new pages as needed. It never covers or changes what is there. The text is plain, not Markdown.",
                      parameters: [("notebook", "string", "Its id."), ("text", "string", "What to add."), ("new_page", "boolean", "Starts on a new page.")],
                      required: ["notebook", "text"], isReading: false) { a in
            let assistant = Assistant()
            let pages = try assistant.add(try a.required("text"), to: try await assistant.notebook(try a.required("notebook")), onNewPage: a.bool("new_page"))
            return [text(pages.count == 1 ? "Added on page \(pages.lowerBound)." : "Added on pages \(pages.lowerBound) to \(pages.upperBound).")]
        },
    ]
}

// MARK: - HTTP

struct HTTPRequest {
    var method: String
    var path: String
    /// Names in lower case.
    var headers: [String: String]
    var body: Data
}

struct HTTPResponse {
    var status: Int
    var headers: [String: String] = [:]
    var body = Data()

    private static let reasons = [200: "OK", 202: "Accepted", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden", 404: "Not Found",
                                  405: "Method Not Allowed", 411: "Length Required", 413: "Content Too Large"]

    var data: Data {
        var head = "HTTP/1.1 \(status) \(Self.reasons[status] ?? "Error")\r\nContent-Length: \(body.count)\r\nConnection: close\r\n"
        for (name, value) in headers { head += "\(name): \(value)\r\n" }
        return Data((head + "\r\n").utf8) + body
    }
}

/// One request and its answer.
@MainActor
private final class HTTPConnection {
    static let maxConnections = 32
    private(set) static var activeCount = 0
    private static let mostHead = 32 << 10
    private static let mostBody = 4 << 20
    private let connection: NWConnection
    private let answer: (HTTPRequest) async -> HTTPResponse
    private var received = Data()
    private var isClosed = false
    private var timeout: DispatchWorkItem?

    init(_ connection: NWConnection, answer: @escaping (HTTPRequest) async -> HTTPResponse) {
        (self.connection, self.answer) = (connection, answer)
    }

    func start() {
        Self.activeCount += 1
        connection.start(queue: .main)
        receive()
        // One that asks nothing is not waited for. Cancel once answered so `self` is released.
        let work = DispatchWorkItem { [weak self] in self?.close() }
        timeout = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 15, execute: work)
    }

    private func close() {
        guard !isClosed else { return }
        isClosed = true
        timeout?.cancel()
        timeout = nil
        Self.activeCount = max(0, Self.activeCount - 1)
        connection.cancel()
    }

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 << 10) { data, _, isLast, error in
            MainActor.assumeIsolated {
                guard !self.isClosed else { return }
                if let data { self.received += data }
                if let done = self.parse() {
                    self.timeout?.cancel()
                    self.timeout = nil
                    switch done {
                    case .success(let request): Task { self.send(await self.answer(request)) }
                    case .failure(let status):
                        self.send(HTTPResponse(status: status.code, headers: status.code == 401 ? ["WWW-Authenticate": "Bearer"] : [:]))
                    }
                } else if isLast || error != nil {
                    self.close()
                } else {
                    self.receive()
                }
            }
        }
    }

    private struct Status: Error { var code: Int }

    /// nil: there is more to come.
    private func parse() -> Result<HTTPRequest, Status>? {
        guard let end = received.range(of: Data("\r\n\r\n".utf8)) else { return received.count > Self.mostHead ? .failure(Status(code: 413)) : nil }
        guard end.lowerBound <= Self.mostHead else { return .failure(Status(code: 413)) }
        guard let head = String(data: received[..<end.lowerBound], encoding: .utf8) else { return .failure(Status(code: 400)) }
        var lines = head.components(separatedBy: "\r\n")
        let first = lines.removeFirst().split(separator: " ", omittingEmptySubsequences: false)
        guard first.count == 3, !first[1].isEmpty, first[2] == "HTTP/1.1" || first[2] == "HTTP/1.0" else { return .failure(Status(code: 400)) }
        var headers: [String: String] = [:]
        for line in lines {
            guard let colon = line.firstIndex(of: ":") else { return .failure(Status(code: 400)) }
            let name = line[..<colon].lowercased()
            guard !name.isEmpty, headers[name] == nil else { return .failure(Status(code: 400)) }
            headers[name] = line[line.index(after: colon)...].trimmingCharacters(in: .whitespaces)
        }
        if headers["transfer-encoding"] != nil { return .failure(Status(code: 411)) }
        guard let length = Int(headers["content-length"] ?? "0"), length >= 0 else { return .failure(Status(code: 400)) }
        guard length <= Self.mostBody else { return .failure(Status(code: 413)) }
        guard AssistantServer.shared.authorized(headers) else { return .failure(Status(code: 401)) }
        let body = received[end.upperBound...]
        guard body.count >= length else { return nil }
        let path = first[1].split(separator: "?", omittingEmptySubsequences: false)[0]
        return .success(HTTPRequest(method: String(first[0]), path: String(path), headers: headers, body: Data(body.prefix(length))))
    }

    private func send(_ response: HTTPResponse) {
        connection.send(content: response.data, contentContext: .finalMessage, isComplete: true, completion: .contentProcessed { _ in
            MainActor.assumeIsolated { self.close() }
        })
    }
}
#endif
