import SwiftUI

/// Deleted notebooks, until they expire: they can be recovered, or removed for good.
struct RecentlyDeletedView: View {
    @EnvironmentObject private var store: NotebookStore
    /// About to be removed for good.
    @State private var removing: [NotebookSummary] = []

    var body: some View {
        ScrollView {
            if store.deleted.isEmpty {
                ContentUnavailableView {
                    Label("No Deleted Notebooks", systemImage: "trash")
                } description: {
                    Text("Notebooks you delete stay here for 30 days.").appFont(.subheadline)
                }
                .padding(.top, 120)
            } else {
                Text("Notebooks stay here for 30 days, then they are removed for good. Recover one to open it.")
                    .appFont(.subheadline)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 28)
                    .padding(.top, 4)
                LazyVGrid(columns: NotebookCard.columns, alignment: .leading, spacing: 32) {
                    ForEach(store.deleted) { nb in
                        // Opens with a tap, a long press or a right click.
                        Menu {
                            Button { store.recover([nb]) } label: { Label("Recover", systemImage: "arrow.uturn.backward") }
                            let same = store.deleted.filter { $0.info.folder == nb.info.folder }
                            if !nb.info.folder.isEmpty, same.count > 1 {
                                Button { store.recover(same) } label: {
                                    Label("Recover All \(same.count) in \"\(NotebookFolder.name(nb.info.folder))\"", systemImage: "folder")
                                }
                            }
                            Button(role: .destructive) { removing = [nb] } label: { Label("Delete Now…", systemImage: "trash") }
                        } label: {
                            NotebookCard(notebook: nb, detail: detail(nb))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(28)
            }
        }
        .background { Rectangle().fill(.theme(\.background)).ignoresSafeArea() }
        .navigationTitle("Recently Deleted")
        .barTitleFont()
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button { store.recover(store.deleted) } label: { Label("Recover All", systemImage: "arrow.uturn.backward") }
                    Button(role: .destructive) { removing = store.deleted } label: { Label("Delete All Now…", systemImage: "trash") }
                } label: {
                    Label("More", systemImage: "ellipsis")
                }
                .disabled(store.deleted.isEmpty)
            }
        }
        .refreshable { store.refresh() }
        .alert(removing.count == 1 ? "Delete \"\(removing[0].title)\" for good?" : "Delete \(removing.count) notebooks for good?",
               isPresented: Binding(get: { !removing.isEmpty }, set: { if !$0 { removing = [] } }), presenting: removing) { items in
            Button("Delete", role: .destructive) { store.remove(items) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text(store.location?.isShared == true ? "This can not be undone, and applies to all your devices." : "This can not be undone.")
        }
    }

    private func detail(_ nb: NotebookSummary) -> String {
        let days = Int((nb.info.expiryDate.timeIntervalSinceNow / 86400).rounded(.up))
        let left = days < 1 ? loc("Removed soon") : days == 1 ? loc("1 day left") : loc("\(days) days left")
        return nb.info.folder.isEmpty ? left : "\(left) · \(nb.info.folder)"
    }
}
