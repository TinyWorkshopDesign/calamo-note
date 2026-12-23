import AppIntents
import CoreSpotlight
import Foundation

// Siri, Shortcuts and Spotlight. All of it works only once turned on in the settings.

/// A notebook as Siri and Spotlight know it. Never a secure one.
struct NotebookEntity: AppEntity, IndexedEntity {
    static let typeDisplayRepresentation: TypeDisplayRepresentation = "Notebook"
    static let defaultQuery = NotebookQuery()

    var id: String
    @Property(title: "Title") var title: String
    @Property(title: "Folder") var folder: String
    /// What Spotlight looks in.
    var text = ""

    init(_ nb: NotebookSummary, text: String = "") {
        id = nb.info.id
        self.text = text
        title = nb.title
        folder = nb.info.folder
    }

    var displayRepresentation: DisplayRepresentation {
        folder.isEmpty ? DisplayRepresentation(title: "\(title)", image: .init(systemName: "book.closed"))
            : DisplayRepresentation(title: "\(title)", subtitle: "\(folder)", image: .init(systemName: "book.closed"))
    }

    var attributeSet: CSSearchableItemAttributeSet {
        let set = defaultAttributeSet
        set.displayName = title
        set.textContent = text
        return set
    }
}

struct NotebookQuery: EntityStringQuery {
    @MainActor
    func entities(for ids: [String]) async throws -> [NotebookEntity] {
        try requireSiri()
        return try await Assistant().notebooks().filter { ids.contains($0.info.id) }.map { NotebookEntity($0) }
    }

    @MainActor
    func entities(matching string: String) async throws -> [NotebookEntity] {
        try requireSiri()
        return try await Assistant().notebooks(matching: string).map { NotebookEntity($0) }
    }

    @MainActor
    func suggestedEntities() async throws -> [NotebookEntity] {
        guard Assistant.allowsSiri else { return [] }
        return try await Assistant().notebooks().prefix(20).map { NotebookEntity($0) }
    }
}

@MainActor
private func requireSiri() throws {
    if !Assistant.allowsSiri { throw AssistantOff() }
}

private struct AssistantOff: Error, CustomLocalizedStringResourceConvertible {
    var localizedStringResource: LocalizedStringResource { "Turn on Siri and Spotlight in the settings of Notation first, under Assistants." }
}

struct OpenNotebookIntent: OpenIntent {
    static let title: LocalizedStringResource = "Open Notebook"
    static let description = IntentDescription("Opens a notebook.")
    static let openAppWhenRun = true
    @Parameter(title: "Notebook") var target: NotebookEntity

    @MainActor
    func perform() async throws -> some IntentResult {
        try requireSiri()
        let nb = try await Assistant().notebook(target.id)
        NotebookStore.shared.asksToOpen.send(nb.url)
        return .result()
    }
}

struct SearchNotesIntent: AppIntent {
    static let title: LocalizedStringResource = "Search Notes"
    static let description = IntentDescription("Finds notebooks by what is written in them: handwriting, typed text, PDFs and scans.")
    @Parameter(title: "Text", requestValueDialog: "What are you looking for?") var text: String

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<[NotebookEntity]> & ProvidesDialog {
        try requireSiri()
        // Siri does not wait for long.
        let hits = try await Assistant().search(text, limit: 100, wait: .seconds(8)).hits
        var seen: Set<String> = []
        let found = hits.filter { seen.insert($0.notebook.info.id).inserted }
        guard let first = found.first else { return .result(value: [], dialog: "I found nothing about \(text).") }
        let title = first.notebook.title
        var answer = first.page.map { loc("I found it in \(title), page \($0).") } ?? loc("I found it in the title of \(title).")
        if found.count > 1 { answer += " " + (found.count == 2 ? loc("It is in another notebook too.") : loc("It is in \(found.count - 1) more notebooks too.")) }
        return .result(value: found.map { NotebookEntity($0.notebook) }, dialog: "\(answer)")
    }
}

struct ReadNotebookIntent: AppIntent {
    static let title: LocalizedStringResource = "Get Text of Notebook"
    static let description = IntentDescription("Gives the text of a notebook: handwriting, typed text, PDFs and scans.")
    @Parameter(title: "Notebook") var notebook: NotebookEntity

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        try requireSiri()
        let assistant = Assistant()
        let nb = try await assistant.notebook(notebook.id)
        let pages = await assistant.text(of: nb, pages: 1...max(nb.info.pages.count, 1))
        return .result(value: pages.map(\.text).filter { !$0.isEmpty }.joined(separator: "\n\n"))
    }
}

struct CreateNotebookIntent: AppIntent {
    static let title: LocalizedStringResource = "Create Notebook"
    static let description = IntentDescription("Makes a notebook, with text in it if given.")
    @Parameter(title: "Title", requestValueDialog: "What is its title?") var name: String
    @Parameter(title: "Text") var text: String?
    @Parameter(title: "Folder") var folder: String?

    @MainActor
    func perform() async throws -> some IntentResult & ReturnsValue<NotebookEntity> & ProvidesDialog {
        try requireSiri()
        let nb = try await Assistant().create(title: name, text: text ?? "", folder: folder ?? "")
        return .result(value: NotebookEntity(nb), dialog: "I made \(nb.title).")
    }
}

struct AddTextIntent: AppIntent {
    static let title: LocalizedStringResource = "Add Text to Notebook"
    static let description = IntentDescription("Adds text at the end of a notebook. What is there is not changed.")
    @Parameter(title: "Text", requestValueDialog: "What do you want to add?") var text: String
    @Parameter(title: "Notebook") var notebook: NotebookEntity

    @MainActor
    func perform() async throws -> some IntentResult & ProvidesDialog {
        try requireSiri()
        let assistant = Assistant()
        let nb = try await assistant.notebook(notebook.id)
        try assistant.add(text, to: nb)
        return .result(dialog: "Added to \(nb.title).")
    }
}

struct NotationShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(intent: SearchNotesIntent(), phrases: ["Search my notes in \(.applicationName)", "Search \(.applicationName)", "Find something in \(.applicationName)"],
                    shortTitle: "Search Notes", systemImageName: "magnifyingglass")
        AppShortcut(intent: AddTextIntent(), phrases: ["Add to my notes in \(.applicationName)", "Add text to \(\.$notebook) in \(.applicationName)"],
                    shortTitle: "Add Text", systemImageName: "text.append")
        AppShortcut(intent: CreateNotebookIntent(), phrases: ["Create a notebook in \(.applicationName)", "New \(.applicationName) notebook"],
                    shortTitle: "New Notebook", systemImageName: "plus")
        AppShortcut(intent: OpenNotebookIntent(), phrases: ["Open \(\.$target) in \(.applicationName)"],
                    shortTitle: "Open Notebook", systemImageName: "book.closed")
    }
}

/// Gives Spotlight the titles and the text of the notebooks, and takes back those that
/// are deleted, made secure, or all of them when it is turned off.
@MainActor
final class SpotlightIndex {
    static let shared = SpotlightIndex()
    private static let knownKey = "notation.assist.indexed"
    /// Date of the last change of the notebooks given, by id.
    private var known = UserDefaults.standard.dictionary(forKey: knownKey) as? [String: Int64] ?? [:]
    private var task: Task<Void, Never>?

    func update(_ notebooks: [NotebookSummary]) {
        // Notebooks of tests stay out of the system.
        guard UserDefaults.standard.string(forKey: "testLibrary") == nil || UserDefaults.standard.bool(forKey: "testSpotlight") else { return }
        let before = task
        before?.cancel()
        task = Task {
            await before?.value
            // Several changes together.
            try? await Task.sleep(for: .seconds(2))
            guard !Task.isCancelled else { return }
            load()
            Assistant.allowsSiri ? await give(notebooks) : await clear()
        }
    }

    /// More of the text of a notebook is known, though it did not change.
    func textChanged(_ id: String, in notebooks: [NotebookSummary]) {
        load()
        guard known.removeValue(forKey: id) != nil else { return }
        save()
        update(notebooks)
    }

    /// The app and its service both give notebooks: each goes on from what the other did.
    private func load() { known = UserDefaults.standard.dictionary(forKey: Self.knownKey) as? [String: Int64] ?? [:] }

    private func give(_ notebooks: [NotebookSummary]) async {
        let index = CSSearchableIndex.default()
        let ids = Set(notebooks.map(\.info.id))
        let gone = known.keys.filter { !ids.contains($0) }
        if !gone.isEmpty, (try? await index.deleteAppEntities(identifiedBy: gone, ofType: NotebookEntity.self)) != nil {
            gone.forEach { known[$0] = nil }
            save()
        }
        for nb in notebooks where known[nb.info.id] != nb.info.modified {
            guard !Task.isCancelled else { return }
            let text = await knownText(of: nb)
            do {
                try await index.indexAppEntities([NotebookEntity(nb, text: text)])
            } catch {
                NSLog("Spotlight did not take a notebook: %@", error.localizedDescription)
                return
            }
            known[nb.info.id] = nb.info.modified
            save()
        }
        if !isService { NotationShortcuts.updateAppShortcutParameters() }
    }

    /// Typed text and what was read before; nothing is recognized just for this.
    private func knownText(of nb: NotebookSummary) async -> String {
        var parts: [String] = []
        for page in nb.info.pages {
            parts += page.texts.map(\.text)
            if page.ink != 0, let writing = await HandwritingReader.shared.known(page, of: nb.info.id) { parts += writing.lines.compactMap { $0.readings.first?.text } }
            if let bg = page.background, let text = await DocumentIndex.shared.pageText(package: nb.url, background: bg, recognizing: false) { parts.append(text) }
            if parts.reduce(0, { $0 + $1.utf8.count }) > 200_000 { break }
        }
        return parts.joined(separator: "\n")
    }

    private func clear() async {
        guard !known.isEmpty, (try? await CSSearchableIndex.default().deleteAppEntities(ofType: NotebookEntity.self)) != nil else { return }
        known = [:]
        save()
    }

    private func save() { UserDefaults.standard.set(known, forKey: Self.knownKey) }
}
