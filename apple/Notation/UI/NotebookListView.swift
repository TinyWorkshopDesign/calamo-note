import SwiftUI

struct NotebookListView: View {
    @EnvironmentObject private var store: NotebookStore
    var open: (URL) -> Void

    @State private var creating = false
    @State private var importing = false
    /// A PDF is being imported.
    @State private var busy = false
    @State private var renameTarget: NotebookSummary?
    @State private var renameText = ""
    @State private var deleteTarget: NotebookSummary?

    private let columns = [GridItem(.adaptive(minimum: 170, maximum: 220), spacing: 28)]

    var body: some View {
        ScrollView {
            if let location = store.location {
                Label(location.title, systemImage: location == .iCloud ? "icloud" : "ipad")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 28)
                    .padding(.top, 4)
            }
            if store.location != nil && store.notebooks.isEmpty {
                ContentUnavailableView {
                    Label("No Notebooks", systemImage: "book.closed")
                } description: {
                    Text("Create a notebook to start writing, or import a PDF to write on.")
                } actions: {
                    Button("New Notebook") { creating = true }
                        .buttonStyle(.borderedProminent)
                    Button("Import PDF…") { importing = true }
                }
                .padding(.top, 120)
            }
            LazyVGrid(columns: columns, alignment: .leading, spacing: 32) {
                ForEach(store.notebooks) { nb in
                    Button {
                        open(nb.url)
                    } label: {
                        NotebookCard(notebook: nb)
                    }
                    .buttonStyle(.plain)
                    .contextMenu {
                        Button {
                            renameText = nb.title
                            renameTarget = nb
                        } label: {
                            Label("Rename", systemImage: "pencil")
                        }
                        Button(role: .destructive) {
                            deleteTarget = nb
                        } label: {
                            Label("Delete", systemImage: "trash")
                        }
                    }
                }
            }
            .padding(28)
        }
        .navigationTitle("Notebooks")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button {
                        creating = true
                    } label: {
                        Label("New Notebook", systemImage: "book.closed")
                    }
                    Button {
                        importing = true
                    } label: {
                        Label("Import PDF…", systemImage: "doc.richtext")
                    }
                } label: {
                    Label("Add", systemImage: "plus")
                }
                .disabled(store.location == nil)
            }
        }
        .refreshable { store.refresh() }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.pdf]) { result in
            switch result {
            case .success(let url):
                busy = true
                Task {
                    let nb = await store.importPDF(url)
                    busy = false
                    if let nb { open(nb) }
                }
            case .failure(let error):
                store.lastError = error.localizedDescription
            }
        }
        .disabled(busy)
        .overlay {
            if busy {
                ProgressView("Importing…")
                    .padding(24)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
            }
        }
        .sheet(isPresented: $creating) {
            NewNotebookSheet { title, template in
                if let url = store.create(title: title, template: template) { open(url) }
            }
        }
        .alert("Rename Notebook", isPresented: Binding(get: { renameTarget != nil }, set: { if !$0 { renameTarget = nil } })) {
            TextField("Title", text: $renameText)
            Button("Cancel", role: .cancel) {}
            Button("Rename") {
                if let t = renameTarget { store.rename(t, to: renameText.trimmingCharacters(in: .whitespaces)) }
            }
        }
        .confirmationDialog("Delete \"\(deleteTarget?.title ?? "")\"?",
                            isPresented: Binding(get: { deleteTarget != nil }, set: { if !$0 { deleteTarget = nil } }),
                            titleVisibility: .visible) {
            Button("Delete Notebook", role: .destructive) {
                if let t = deleteTarget { store.delete(t) }
            }
        } message: {
            Text(store.location == .iCloud ? "It will be deleted from all your devices." : "This cannot be undone.")
        }
        .alert("Storage error", isPresented: Binding(get: { store.lastError != nil }, set: { if !$0 { store.lastError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.lastError ?? "")
        }
    }
}

private struct NotebookCard: View {
    var notebook: NotebookSummary

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Group {
                if let image = notebook.thumbnail {
                    Image(uiImage: image).resizable()
                } else {
                    TemplatePreview(template: notebook.info.pages.first?.template ?? .blank)
                }
            }
                .aspectRatio((notebook.info.pages.first?.paper.width ?? 595) / (notebook.info.pages.first?.paper.height ?? 842), contentMode: .fit)
                .background(Color.white)
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .shadow(color: .black.opacity(0.15), radius: 4, y: 2)
            Text(notebook.title)
                .font(.headline)
                .lineLimit(1)
            Text("\(notebook.info.pages.count) \(notebook.info.pages.count == 1 ? "page" : "pages") · \(notebook.info.modifiedDate.formatted(date: .abbreviated, time: .shortened))")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }
}

/// Small drawing of a page template for cards and pickers.
struct TemplatePreview: View {
    var template: PageTemplate

    var body: some View {
        Canvas { ctx, size in
            let s = size.width / 595
            let line = Color(red: 0.77, green: 0.82, blue: 0.86)
            switch template {
            case .blank:
                break
            case .lined:
                var y = 78 * s
                while y < size.height - 26 * s {
                    ctx.fill(Path(CGRect(x: 0, y: y, width: size.width, height: max(0.5, 0.6 * s))), with: .color(line))
                    y += 26 * s
                }
            case .grid:
                var x = 7.5 * s
                while x < size.width {
                    ctx.fill(Path(CGRect(x: x, y: 0, width: max(0.5, 0.6 * s), height: size.height)), with: .color(line.opacity(0.8)))
                    x += 20 * s
                }
                var y = 1 * s
                while y < size.height {
                    ctx.fill(Path(CGRect(x: 0, y: y, width: size.width, height: max(0.5, 0.6 * s))), with: .color(line.opacity(0.8)))
                    y += 20 * s
                }
            case .dotted:
                var y = 11 * s
                while y < size.height {
                    var x = 17.5 * s
                    while x < size.width {
                        let r = max(0.6, 0.9 * s)
                        ctx.fill(Path(ellipseIn: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r)), with: .color(.gray.opacity(0.7)))
                        x += 20 * s
                    }
                    y += 20 * s
                }
            }
        }
    }
}

private struct NewNotebookSheet: View {
    var create: (String, PageTemplate) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var template: PageTemplate = .lined

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $title)
                Section("Paper") {
                    HStack(spacing: 18) {
                        ForEach(PageTemplate.allCases) { t in
                            Button {
                                template = t
                            } label: {
                                VStack(spacing: 6) {
                                    TemplatePreview(template: t)
                                        .aspectRatio(595.0 / 842.0, contentMode: .fit)
                                        .frame(height: 110)
                                        .background(Color.white)
                                        .overlay(RoundedRectangle(cornerRadius: 4)
                                            .stroke(template == t ? Color.accentColor : Color.gray.opacity(0.3), lineWidth: template == t ? 3 : 1))
                                    Text(t.title).font(.caption)
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(.vertical, 8)
                }
            }
            .navigationTitle("New Notebook")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Create") {
                        let t = title.trimmingCharacters(in: .whitespaces)
                        dismiss()
                        create(t.isEmpty ? "Untitled" : t, template)
                    }
                }
            }
        }
        .presentationDetents([.medium])
    }
}
