import SwiftUI

/// Cover and title being changed.
struct CoverEdit: Equatable {
    var draft: CoverDraft
    var title: String

    init(_ info: NotebookInfo) { (draft, title) = (CoverDraft(cover: info.cover), info.title) }

    /// Another design, in the same color if it has it.
    mutating func take(_ id: String) {
        let variants = Covers.design(id)?.variants ?? []
        let color = variants.first { $0.color == draft.cover.color }?.color ?? variants.first?.color ?? ""
        draft = CoverDraft(cover: CoverInfo(design: id, color: color))
    }
}

/// The cover in the place of the page: title, color and motif, seen as they change.
struct CoverEditor: View {
    @ObservedObject var session: NotebookSession
    let thumbnails: PageThumbnails
    @Binding var edit: CoverEdit
    var cancel: () -> Void
    var save: () -> Void

    @State private var choosing = false
    @State private var zoomed: ZoomedCover?

    private var cover: CoverInfo { edit.draft.cover }
    private var title: String {
        let t = edit.title.trimmingCharacters(in: .whitespaces)
        return t.isEmpty ? loc("Untitled") : t
    }
    private var photo: CoverPhoto? { edit.draft.photo.map(CoverPhoto.temporary) ?? session.info.cover.asset.map { .asset($0, in: session.url) } }

    var body: some View {
        GeometryReader { geo in
            let isWide = geo.size.width >= 640
            let layout = isWide ? AnyLayout(HStackLayout(alignment: .top, spacing: 48)) : AnyLayout(VStackLayout(spacing: 24))
            ScrollView {
                layout {
                    preview(width: isWide ? min(330, geo.size.width * 0.42, max(180, (geo.size.height - 80) * Covers.aspectRatio)) : min(200, geo.size.width * 0.5))
                    fields.frame(maxWidth: isWide ? 320 : 420)
                }
                .padding(isWide ? 40 : 24)
                .frame(maxWidth: .infinity)
            }
            .scrollBounceBehavior(.basedOnSize)
            .coverZoom($zoomed)
        }
        .background { Rectangle().fill(.theme(\.desk)).ignoresSafeArea() }
        .foregroundStyle(.theme(\.ink))
        .sheet(isPresented: $choosing) { styles }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Cover")
    }

    @ViewBuilder
    private func preview(width: CGFloat) -> some View {
        if cover.isFirstPage, let first = session.info.pages.first {
            PageThumbnail(session: session, thumbnails: thumbnails, page: first)
                .frame(width: width, height: width / Covers.aspectRatio)
                .shadow(color: .black.opacity(0.2), radius: 5, y: 2)
        } else {
            CoverView(cover: cover, title: title, notebook: session.info.id, photo: photo, width: width, sketchFirst: true)
                .onEnlarge { zoomed = ZoomedCover(cover: cover, title: title, notebook: session.info.id, photo: photo) }
                .accessibilityLabel(title)
        }
    }

    private var fields: some View {
        VStack(alignment: .leading, spacing: 22) {
            field("Title") {
                TextField("Untitled", text: $edit.title)
                    .textFieldStyle(.plain)
                    .submitLabel(.done)
                    .padding(.horizontal, 14)
                    .frame(minHeight: 46)
                    .background(.theme(\.background), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.theme(\.line)))
                    .accessibilityLabel("Title")
            }
            if let design = Covers.design(cover.design), design.variants.count > 1 {
                field("Color") { colors(design) }
            }
            field("Motif") {
                Menu {
                    Picker("Motif", selection: Binding(get: { cover.design }, set: { if $0 != cover.design || cover.automatic { edit.take($0) } })) {
                        ForEach(Covers.motifs.compactMap(Covers.design)) { Text($0.name).tag($0.id) }
                        Divider()
                        ForEach(Covers.catalog.filter { !Covers.motifs.contains($0.id) }) { Text($0.name).tag($0.id) }
                        Divider()
                        Text("First Page").tag("")
                        if cover.isPhoto { Text("Photo").tag(CoverInfo.photoDesign) }
                    }
                } label: {
                    HStack {
                        Text(cover.isFirstPage ? loc("First Page") : cover.isPhoto ? loc("Photo") : Covers.design(cover.design)?.name ?? cover.design)
                        Spacer()
                        Image(systemName: "chevron.up.chevron.down").font(.footnote)
                    }
                    .padding(.horizontal, 14)
                    .frame(minHeight: 46)
                    .background(.theme(\.background), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 12, style: .continuous).strokeBorder(.theme(\.line)))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Motif")
            }
            Button("More Styles…") { choosing = true }.foregroundStyle(.theme(\.accent)).frame(minHeight: 32)
            HStack(spacing: 16) {
                Button("Cancel", role: .cancel, action: cancel).frame(minHeight: 44).keyboardShortcut(.cancelAction)
                Spacer()
                Button(action: save) { Text("Save").fontWeight(.semibold).padding(.horizontal, 8) }
                    .buttonStyle(.borderedProminent)
                    .buttonBorderShape(.capsule)
                    .controlSize(.large)
                    .foregroundStyle(.theme(\.onAccent))
                    .keyboardShortcut("s", modifiers: .command)
                    .disabled(edit == CoverEdit(session.info))
            }
        }
    }

    private func field(_ name: LocalizedStringKey, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(name).appFont(.subheadline, weight: .semibold).foregroundStyle(.theme(\.secondary)).accessibilityHidden(true)
            content()
        }
    }

    private func colors(_ design: CoverDesign) -> some View {
        let current = design.variants.first { $0.color == cover.color } ?? design.variants[0]
        return LazyVGrid(columns: [GridItem(.adaptive(minimum: 44), spacing: 0)], alignment: .leading, spacing: 4) {
            ForEach(design.variants) { v in
                Button { (edit.draft.cover.automatic, edit.draft.cover.color) = (false, v.color) } label: {
                    Circle().fill(Color(rgba: v.rgba)).frame(width: 30, height: 30)
                        .overlay(Circle().strokeBorder(.theme(\.line)))
                        .padding(4)
                        .overlay { if v.id == current.id { Circle().strokeBorder(.theme(\.ink), lineWidth: 2) } }
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(v.name)
                .accessibilityAddTraits(v.id == current.id ? .isSelected : [])
            }
        }
    }

    /// Every design, photos and how the title is shown.
    private var styles: some View {
        NavigationStack {
            ThemedForm {
                Section { CoverChooser(draft: $edit.draft, title: title, notebook: session.info.id, currentPhoto: photo) }
            }
            .navigationTitle("Cover")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Done") { choosing = false } } }
        }
        .presentationDetents([.medium, .large])
    }
}
