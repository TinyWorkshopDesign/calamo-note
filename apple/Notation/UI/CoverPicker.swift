import PhotosUI
import SwiftUI

/// A cover being chosen, with the new picture if it is a photo.
struct CoverDraft: Equatable {
    var cover = CoverInfo.firstPage
    /// Temporary file, copied into the notebook when it is saved.
    var photo: URL?

    private static let nextKey = "notation.nextCover"
    /// Cover proposed for a new notebook: plain, a different color each time.
    static var next: CoverDraft {
        guard let plain = Covers.catalog.first, !plain.variants.isEmpty else { return CoverDraft() }
        let i = UserDefaults.standard.integer(forKey: nextKey)
        return CoverDraft(cover: CoverInfo(design: plain.id, color: plain.variants[i % plain.variants.count].color))
    }

    static func advance() {
        UserDefaults.standard.set((UserDefaults.standard.integer(forKey: nextKey) + 1) % 1000, forKey: nextKey)
    }
}

/// A cover drawn in the background.
struct CoverView: View {
    var cover: CoverInfo
    var title: String
    var notebook: String?
    var photo: URL?
    /// In points.
    var width: CGFloat
    /// Shows a small drawing while a large one is made.
    var sketchFirst = false

    @Environment(\.displayScale) private var displayScale
    @State private var image: CGImage?

    private struct Key: Equatable {
        var cover: CoverInfo, title: String, photo: URL?, width: CGFloat
    }

    var body: some View {
        Group {
            if let image {
                Image(decorative: image, scale: displayScale).resizable()
            } else {
                Rectangle().fill(.quaternary)
            }
        }
        .frame(width: width, height: width / Covers.aspectRatio)
        .clipShape(CoverShape(size: width))
        .shadow(color: .black.opacity(0.22), radius: width / 40, y: width / 70)
        .task(id: Key(cover: cover, title: title, photo: photo, width: width)) {
            let (cover, title, notebook, photo, pixels) = (cover, title, notebook, photo, Int(width * displayScale))
            if sketchFirst, image == nil {
                image = await Task.detached(priority: .userInitiated) {
                    Covers.image(cover, title: title, notebook: notebook, photo: photo, width: 200)
                }.value
            }
            let drawn = await Task.detached(priority: .userInitiated) {
                Covers.image(cover, title: title, notebook: notebook, photo: photo, width: pixels)
            }.value
            if !Task.isCancelled { image = drawn }
        }
    }
}

/// Outline of a book: rounder on the side that opens.
struct CoverShape: Shape {
    var size: CGFloat
    func path(in rect: CGRect) -> Path {
        UnevenRoundedRectangle(topLeadingRadius: size * 0.012, bottomLeadingRadius: size * 0.012,
                               bottomTrailingRadius: size * 0.035, topTrailingRadius: size * 0.035).path(in: rect)
    }
}

/// Rows of a form to choose design, color and title of a cover.
struct CoverChooser: View {
    @Binding var draft: CoverDraft
    var title: String
    var notebook: String?
    /// Picture the notebook already has.
    var currentPhoto: URL?

    private enum Tab: String, CaseIterable, Identifiable {
        case simple, paper, pattern, other
        var id: String { rawValue }
        var name: String {
            switch self {
            case .simple: return loc("Simple")
            case .paper: return loc("Papers")
            case .pattern: return loc("Patterns")
            case .other: return loc("Other")
            }
        }
        var group: CoverDesign.Group? {
            switch self {
            case .simple: return .simple
            case .paper: return .paper
            case .pattern: return .pattern
            case .other: return nil
            }
        }
    }

    @State private var tab = Tab.simple
    @State private var picked: PhotosPickerItem?
    @State private var pickingPhoto = false
    @State private var zoomed: ZoomedCover?
    @State private var error: String?

    private var design: CoverDesign? { Covers.design(draft.cover.design) }

    var body: some View {
        Group {
            Picker("Style", selection: $tab) {
                ForEach(Tab.allCases) { Text($0.name).tag($0) }
            }
            .pickerStyle(.segmented)
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(alignment: .top, spacing: 16) {
                    if tab == .other { others } else { designs }
                }
                .padding(.vertical, 8)
                .padding(.horizontal, 4)
            }
            .coverZoom($zoomed)
            .photosPicker(isPresented: $pickingPhoto, selection: $picked, matching: .images)
            if let design, design.variants.count > 1 { colors(design) }
            if !draft.cover.isFirstPage {
                let label = Covers.label(of: draft.cover), round = Covers.hasRoundLabel(draft.cover)
                Picker("Title", selection: Binding(get: { label }, set: { setLabel($0, round: round) })) {
                    ForEach(CoverLabel.allCases) { Text($0.name).tag($0) }
                }
                if label.hasCorners {
                    Toggle("Rounded Corners", isOn: Binding(get: { round }, set: { setLabel(label, round: $0) }))
                }
            }
        }
        .onAppear {
            switch design?.group {
            case .simple: tab = .simple
            case .paper: tab = .paper
            case .pattern: tab = .pattern
            case nil: tab = .other
            }
        }
        .onChange(of: picked) { _, item in
            guard let item else { return }
            picked = nil
            Task {
                do {
                    guard let data = try await item.loadTransferable(type: Data.self) else { return }
                    let file = try await Task.detached { try Covers.preparePhoto(data) }.value
                    draft = CoverDraft(cover: CoverInfo(design: CoverInfo.photoDesign), photo: file)
                } catch {
                    self.error = error.localizedDescription
                }
            }
        }
        .alert("Could not use the picture", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    private func setLabel(_ label: CoverLabel, round: Bool) {
        draft.cover.label = label.rawValue + (round && label.hasCorners ? CoverLabel.round : "")
    }

    private var designs: some View {
        ForEach(Covers.catalog.filter { $0.group == tab.group }) { d in
            let selected = d.id == draft.cover.design
            let cover = selected ? draft.cover : CoverInfo(design: d.id, color: color(for: d))
            Button {
                // Lifting the finger after a long press is not a choice.
                if !selected, zoomed == nil { draft = CoverDraft(cover: cover) }
            } label: {
                item(d.name, selected: selected) { CoverView(cover: cover, title: title, notebook: notebook, width: 84) }
            }
            .buttonStyle(.plain)
            .onEnlarge { zoomed = ZoomedCover(cover: cover, title: title, notebook: notebook) }
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }

    /// Simple designs share their colors: keep the chosen one when changing design.
    private func color(for d: CoverDesign) -> String {
        d.variants.first { $0.color == draft.cover.color }?.color ?? d.variants.first?.color ?? ""
    }

    @ViewBuilder
    private var others: some View {
        Button {
            draft = CoverDraft()
        } label: {
            item(loc("First Page"), selected: draft.cover.isFirstPage) { placeholder("doc.text") }
        }
        .buttonStyle(.plain)
        Button {
            if zoomed == nil { pickingPhoto = true }
        } label: {
            item(draft.cover.isPhoto ? loc("Change Photo…") : loc("Photo…"), selected: draft.cover.isPhoto) {
                if draft.cover.isPhoto {
                    CoverView(cover: draft.cover, title: title, photo: draft.photo ?? currentPhoto, width: 84)
                } else {
                    placeholder("photo")
                }
            }
        }
        .buttonStyle(.plain)
        .onEnlarge {
            guard draft.cover.isPhoto else { return }
            zoomed = ZoomedCover(cover: draft.cover, title: title, photo: draft.photo ?? currentPhoto)
        }
    }

    private func placeholder(_ symbol: String) -> some View {
        Image(systemName: symbol)
            .font(.title2)
            .foregroundStyle(.secondary)
            .frame(width: 84, height: 84 / Covers.aspectRatio)
            .background(.background, in: CoverShape(size: 84))
            .overlay(CoverShape(size: 84).stroke(.quaternary))
    }

    private func item(_ name: String, selected: Bool, @ViewBuilder content: () -> some View) -> some View {
        VStack(spacing: 8) {
            content()
                .padding(4)
                .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color.accentColor, lineWidth: selected ? 3 : 0))
            Text(name).appFont(.caption1).lineLimit(1).fixedSize()
        }
        .contentShape(Rectangle())
    }

    private func colors(_ design: CoverDesign) -> some View {
        let current = design.variants.first { $0.color == draft.cover.color } ?? design.variants[0]
        return HStack(spacing: 14) {
            ForEach(design.variants) { v in
                Button {
                    draft.cover.color = v.color
                } label: {
                    Circle()
                        .fill(Color(rgba: v.rgba))
                        .overlay(Circle().stroke(.quaternary))
                        .frame(width: 30, height: 30)
                        .padding(3)
                        .overlay(Circle().stroke(Color.accentColor, lineWidth: v.id == current.id ? 3 : 0))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(v.name)
                .accessibilityAddTraits(v.id == current.id ? .isSelected : [])
            }
            Spacer(minLength: 0)
        }
    }
}

/// Changes the cover of a notebook.
struct CoverSheet: View {
    var notebook: NotebookSummary
    var save: (CoverDraft) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var draft: CoverDraft
    @State private var firstPage: UIImage?
    @State private var zoomed: ZoomedCover?

    init(notebook: NotebookSummary, save: @escaping (CoverDraft) -> Void) {
        self.notebook = notebook
        self.save = save
        _draft = State(initialValue: CoverDraft(cover: notebook.info.cover))
    }

    private var currentPhoto: URL? { notebook.info.cover.asset.map { notebook.url.appendingPathComponent($0) } }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack {
                        Spacer()
                        if draft.cover.isFirstPage {
                            Group {
                                if let firstPage { Image(uiImage: firstPage).resizable().scaledToFit() } else { Color.clear }
                            }
                            .frame(width: 190, height: 190 / Covers.aspectRatio)
                            .shadow(color: .black.opacity(0.2), radius: 5, y: 2)
                        } else {
                            CoverView(cover: draft.cover, title: notebook.title, notebook: notebook.info.id,
                                      photo: draft.photo ?? currentPhoto, width: 190)
                                .onEnlarge {
                                    zoomed = ZoomedCover(cover: draft.cover, title: notebook.title, notebook: notebook.info.id,
                                                         photo: draft.photo ?? currentPhoto)
                                }
                                .accessibilityIdentifier("coverPreview")
                        }
                        Spacer()
                    }
                    .padding(.vertical, 6)
                    .coverZoom($zoomed)
                    .listRowBackground(Color.clear)
                }
                Section {
                    CoverChooser(draft: $draft, title: notebook.title, notebook: notebook.info.id, currentPhoto: currentPhoto)
                }
            }
            .task {
                let url = notebook.url
                firstPage = await Task.detached { Thumbnails.shared.firstPage(of: url) }.value
            }
            .navigationTitle("Cover")
            .barTitleFont()
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        dismiss()
                        if draft != CoverDraft(cover: notebook.info.cover) { save(draft) }
                    }
                }
            }
        }
    }
}
