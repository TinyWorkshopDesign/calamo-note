import SwiftUI

/// Where the searched text is in the documents of the library: the first places
/// of each notebook, which open it there.
struct DocumentResults: View {
    @EnvironmentObject private var store: NotebookStore
    @ObservedObject var search: LibrarySearch
    var open: (URL, FoundText) -> Void

    private static let shown = 3
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        LazyVStack(spacing: 0) {
            ForEach(search.found) { found in
                // Only of those that are not secure: `LibrarySearch` never reads the others.
                if let nb = store.notebooks.first(where: { $0.url == found.url }) {
                    ForEach(Self.first(of: found.matches)) { row(nb, $0) }
                    if found.matches.count > Self.shown {
                        Text(count(found.matches)).appFont(.caption1, digits: true).foregroundStyle(.theme(\.secondary))
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.vertical, 8)
                    }
                }
            }
        }
    }

    private func row(_ nb: NotebookSummary, _ m: LibrarySearch.Match) -> some View {
        let size = sizeClass == .compact ? CGSize(width: 104, height: 84) : CGSize(width: 190, height: 112)
        return Button { open(nb.url, FoundText(query: search.text, pageID: m.pageID, hit: m.id)) } label: {
            HStack(spacing: sizeClass == .compact ? 14 : 22) {
                Group {
                    if let page = nb.info.pages.first(where: { $0.id == m.pageID }) { PagePicture(notebook: nb, page: page, height: m.height) } else { Rectangle().fill(.theme(\.card)) }
                }
                .frame(width: size.width, height: size.height)
                .clipShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(.theme(\.line)))
                VStack(alignment: .leading, spacing: 6) {
                    Text(nb.title).appFont(.headline).foregroundStyle(.theme(\.ink)).lineLimit(1)
                    Text(Self.marked(m)).appFont(.subheadline).foregroundStyle(.theme(\.ink)).lineLimit(2).multilineTextAlignment(.leading)
                    Text(nb.info.folder.isEmpty ? loc("Page \(m.page)") : "\(nb.info.folder) · \(loc("Page \(m.page)"))")
                        .appFont(.caption1, digits: true).foregroundStyle(.theme(\.secondary)).lineLimit(1)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(.theme(\.secondary))
            }
            .padding(.vertical, 14)
            .contentShape(Rectangle())
            .overlay(alignment: .bottom) { Rectangle().fill(.theme(\.line)).frame(height: 0.5) }
        }
        .buttonStyle(.plain)
    }

    /// The text around the occurrence, that is as if gone over with a highlighter.
    private static func marked(_ m: LibrarySearch.Match) -> AttributedString {
        var match = AttributedString(m.match)
        match.backgroundColor = Color(rgb: 0xFFE5A0)
        match.foregroundColor = Color(rgb: 0x382605)
        return AttributedString(m.before) + match + AttributedString(m.after)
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

/// The notebook last used, to go on where it was left.
struct ResumeCard: View {
    var notebook: NotebookSummary
    /// With the id of the page.
    var open: (String) -> Void
    @Environment(\.horizontalSizeClass) private var sizeClass

    var body: some View {
        let index = LastPages.index(in: notebook.info), page = notebook.info.pages[index]
        let isCompact = sizeClass == .compact
        let layout = isCompact ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
        Button { open(page.id) } label: {
            layout {
                PagePicture(notebook: notebook, page: page).frame(height: isCompact ? 150 : 200)
                VStack(alignment: .leading, spacing: 7) {
                    if !isCompact { Text("Continue Writing").appFont(.subheadline).foregroundStyle(.theme(\.secondary)) }
                    Text(notebook.title).themeTitle(isCompact ? .title3 : .title2).lineLimit(2).multilineTextAlignment(.leading)
                    Text("\(loc("Page \(index + 1)")) · \(notebook.info.modifiedDate.formatted(.relative(presentation: .named)))")
                        .appFont(.subheadline, digits: true).foregroundStyle(.theme(\.secondary)).lineLimit(1)
                    if !isCompact {
                        HStack(spacing: 6) {
                            Text("Resume")
                            Image(systemName: "chevron.right").font(.footnote.weight(.semibold))
                        }
                        .appFont(.headline).foregroundStyle(.theme(\.accent)).padding(.top, 10)
                    }
                }
                .padding(.horizontal, isCompact ? 16 : 26)
                .padding(.vertical, 14)
                .frame(maxWidth: isCompact ? .infinity : 320, alignment: .leading)
            }
            .background(.theme(\.rail))
            .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 20, style: .continuous).strokeBorder(.theme(\.line), lineWidth: 0.5))
            .contentShape(RoundedRectangle(cornerRadius: 20))
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Continue Writing: \(notebook.title), page \(index + 1)")
        .accessibilityAddTraits(.isButton)
    }
}

/// Follows the finger while notebooks are dragged.
struct DraggedNotebooks: View {
    @Environment(\.appTheme) private var theme
    var notebooks: [NotebookSummary]
    var folders: [NotebookFolder] = []

    var body: some View {
        ZStack {
            if notebooks.isEmpty, let first = folders.first { FolderIcon(color: first.color, symbol: first.symbol, size: 80) }
            ForEach(Array(notebooks.prefix(3).enumerated().reversed()), id: \.offset) { i, nb in
                Group {
                    if LeonardoCover.suits(nb.info.cover, theme: theme) {
                        LeonardoCover(title: nb.title)
                    } else if !nb.showsCover, !nb.isSecure, let page = nb.info.pages.first {
                        PagePicture(notebook: nb, page: page).aspectRatio(page.paper.width / page.paper.height, contentMode: .fit)
                    } else if let image = nb.thumbnail, nb.showsCover {
                        Image(uiImage: image).resizable().scaledToFit()
                    } else { Color.white }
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
