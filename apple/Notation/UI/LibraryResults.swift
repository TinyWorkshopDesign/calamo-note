import SwiftUI

/// Where the searched text is in the documents of the library: the first places
/// of each notebook, which open it there.
struct DocumentResults: View {
    @EnvironmentObject private var store: NotebookStore
    @ObservedObject var search: LibrarySearch
    var open: (URL, FoundText) -> Void

    private static let shown = 3

    var body: some View {
        LazyVStack(spacing: 16) {
            ForEach(search.found) { found in
                if let nb = store.notebooks.first(where: { $0.url == found.url }) { card(nb, found.matches) }
            }
        }
    }

    private func card(_ nb: NotebookSummary, _ matches: [LibrarySearch.Match]) -> some View {
        HStack(alignment: .top, spacing: 16) {
            Group {
                if let image = nb.thumbnail { Image(uiImage: image).resizable().scaledToFit() } else { Color.white }
            }
            .frame(width: 58, height: 80)
            .clipShape(RoundedRectangle(cornerRadius: 4))
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(nb.title).appFont(.headline).lineLimit(1)
                    if !nb.info.folder.isEmpty { Text(nb.info.folder).appFont(.caption1, for: .folders).foregroundStyle(.secondary).lineLimit(1) }
                    Spacer(minLength: 0)
                    Text(count(matches)).appFont(.caption1, digits: true).foregroundStyle(.secondary).fixedSize()
                }
                .padding(.bottom, 4)
                ForEach(Self.first(of: matches)) { m in
                    Divider()
                    Button { open(nb.url, FoundText(query: search.text, pageID: m.pageID, hit: m.id)) } label: {
                        HStack(alignment: .firstTextBaseline, spacing: 12) {
                            (Text(m.before) + Text(m.match).bold().foregroundColor(.primary) + Text(m.after))
                                .appFont(.subheadline)
                                .foregroundStyle(.secondary)
                                .lineLimit(2)
                                .multilineTextAlignment(.leading)
                            Spacer(minLength: 0)
                            Text("Page \(m.page)").appFont(.caption1, digits: true).foregroundStyle(.tertiary).fixedSize()
                        }
                        .padding(.vertical, 9)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(14)
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 12))
    }

    /// The first ones, from different pages if there are enough.
    private static func first(of matches: [LibrarySearch.Match]) -> [LibrarySearch.Match] {
        var pages: Set<Int> = []
        let onePerPage = matches.filter { pages.insert($0.page).inserted }.prefix(shown)
        let others = matches.filter { m in !onePerPage.contains { $0.id == m.id } }.prefix(shown - onePerPage.count)
        return (onePerPage + others).sorted { ($0.page, $0.location) < ($1.page, $1.location) }
    }

    private func count(_ matches: [LibrarySearch.Match]) -> String {
        if matches.count >= LibrarySearch.limit { return loc("\(LibrarySearch.limit)+ results") }
        return matches.count == 1 ? loc("1 result") : loc("\(matches.count) results")
    }
}

/// Follows the finger while notebooks are dragged.
struct DraggedNotebooks: View {
    var notebooks: [NotebookSummary]
    var folders: [NotebookFolder] = []

    var body: some View {
        ZStack {
            if notebooks.isEmpty, let first = folders.first { FolderIcon(color: first.color, symbol: first.symbol, size: 80) }
            ForEach(Array(notebooks.prefix(3).enumerated().reversed()), id: \.offset) { i, nb in
                Group {
                    if let image = nb.thumbnail { Image(uiImage: image).resizable().scaledToFit() } else { Color.white }
                }
                .frame(width: 110, height: 150)
                .rotationEffect(.degrees(Double(i) * 5))
            }
        }
        .overlay(alignment: .topTrailing) {
            if notebooks.count + folders.count > 1 {
                Text("\(notebooks.count + folders.count)")
                    .font(.headline)
                    .foregroundStyle(.white)
                    .padding(.horizontal, 9)
                    .padding(.vertical, 3)
                    .background(Color.accentColor, in: Capsule())
            }
        }
        .padding(16)
    }
}
