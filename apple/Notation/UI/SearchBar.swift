import SwiftUI

/// Search in the imported documents, the handwriting and the text boxes: field, count, previous and
/// next, and a list of the results with the text around them.
struct SearchBar: View {
    @ObservedObject var search: PageSearch
    /// Notebook page number (from 1) by page id.
    var pageNumber: (String) -> Int?
    /// Whether typing starts at once.
    var startsTyping = true
    var onClose: () -> Void

    @FocusState private var focused: Bool
    @State private var showingList = false

    var body: some View {
        HStack(spacing: isPhone ? 11 : 14) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
                TextField("Search", text: $search.query)
                    .focused($focused)
                    .autocorrectionDisabled()
                    .textInputAutocapitalization(.never)
                    .submitLabel(.search)
                    .onSubmit {
                        search.next()
                        focused = false
                    }
                if search.isSearching { ProgressView().controlSize(.small) }
                if !search.query.isEmpty {
                    Button {
                        search.query = ""
                        focused = true
                    } label: {
                        Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary)
                    }
                    .accessibilityLabel("Clear")
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .background(.primary.opacity(0.07), in: Capsule())

            VStack(alignment: .trailing, spacing: 1) {
                if !status.isEmpty { Text(status).appFont(.subheadline, digits: true) }
                if !isPhone, let p = search.scanning {
                    Text("Reading pages \(p.done + 1)/\(p.total)").appFont(.caption1, digits: true)
                }
            }
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .fixedSize()

            Group {
                Button { search.previous() } label: { Image(systemName: "chevron.up") }
                    .accessibilityLabel("Previous Result")
                Button { search.next() } label: { Image(systemName: "chevron.down") }
                    .keyboardShortcut("g", modifiers: .command)
                    .accessibilityLabel("Next Result")
                // Without results it only takes room from the text.
                if !isPhone || !search.hits.isEmpty {
                    Button { showingList = true } label: { Image(systemName: "list.bullet") }
                        .accessibilityLabel("All Results")
                        .popover(isPresented: $showingList) { list }
                }
            }
            .disabled(search.hits.isEmpty)

            Group {
                if isPhone {
                    Button(action: onClose) { Image(systemName: "xmark") }.accessibilityLabel("Done")
                } else {
                    Button("Done", action: onClose)
                }
            }
            .keyboardShortcut(.cancelAction)
        }
        .buttonStyle(.borderless)
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .barSurface(RoundedRectangle(cornerRadius: 24, style: .continuous))
        .frame(maxWidth: 700)
        .onAppear { focused = startsTyping }
    }

    private var status: String {
        if search.hits.isEmpty {
            if search.hasNoText { return loc("No text found") }
            return search.isSearching || search.query.isEmpty ? "" : loc("Not found")
        }
        let count = search.hits.count >= PageSearch.limit ? "\(PageSearch.limit)+" : "\(search.hits.count)"
        return search.currentIndex.map { loc("\($0 + 1) of \(count)") } ?? count
    }

    private var list: some View {
        ScrollViewReader { proxy in
            List(search.hits) { hit in
                Button {
                    search.current = hit.id
                    showingList = false
                } label: {
                    VStack(alignment: .leading, spacing: 3) {
                        (Text(hit.before) + Text(hit.match).bold().foregroundColor(.primary) + Text(hit.after))
                            .appFont(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                        if let n = pageNumber(hit.pageID) {
                            Text("Page \(n)").appFont(.caption1).foregroundStyle(.tertiary)
                        }
                    }
                }
                .listRowBackground(hit.id == search.current ? Color.accentColor.opacity(0.12) : nil)
            }
            .listStyle(.plain)
            .onAppear { if let c = search.current { proxy.scrollTo(c, anchor: .center) } }
        }
        .frame(minWidth: isPhone ? nil : 380, idealWidth: 380, minHeight: isPhone ? nil : 420, idealHeight: 420)
    }
}
