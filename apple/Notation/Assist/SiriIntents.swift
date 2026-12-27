import AppIntents
import Foundation
import UIKit

struct OpenNotebookIntent: OpenIntent {
    static let title: LocalizedStringResource = "Open Notebook"
    static let description = IntentDescription("Opens a notebook.")
    static let openAppWhenRun = true
    @Parameter(title: "Notebook") var target: NotebookEntity

    @MainActor
    func perform() async throws -> some IntentResult {
        try requireSiri()
        let nb = try await Assistant().notebook(target.id)
        NotebookStore.shared.asksToOpen = nb.url
        #if targetEnvironment(macCatalyst)
        if !AppActions.shared.hasWindow { UIApplication.shared.requestSceneSessionActivation(nil, userActivity: nil, options: nil) }
        #endif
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
