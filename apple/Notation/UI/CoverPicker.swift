import PhotosUI
import SwiftUI

/// A cover drawn in the background, or what the theme shows for it.
struct CoverView: View {
    var cover: CoverInfo
    var title: String
    var notebook: String?
    var photo: CoverPhoto?
    /// In points.
    var width: CGFloat
    /// Shows a small drawing while a large one is made.
    var sketchFirst = false

    @Environment(\.displayScale) private var displayScale
    @Environment(\.appTheme) private var theme
    @State private var image: CGImage?

    private struct Key: Equatable {
        var cover: CoverInfo, title: String, photo: CoverPhoto?, width: CGFloat
    }

    var body: some View {
        if LeonardoCover.suits(cover, theme: theme) {
            LeonardoCover(title: title).frame(width: width)
        } else {
            drawn
        }
    }

    private var drawn: some View {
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

/// The motifs where a cover is too small for its cloth, its title and all of the lines: after the
/// small versions in `assets/calamo-v2/covers`.
struct MiniCover: View {
    var cover: CoverInfo
    var width: CGFloat

    /// Whether the cover has one, and is to be shown so small.
    static func suits(_ cover: CoverInfo, width: CGFloat) -> Bool { width < 80 && Covers.motifs.contains(cover.design) }

    var body: some View {
        let color = (Covers.design(cover.design)?.variants).flatMap { all in all.first { $0.color == cover.color } ?? all.first }?.rgba ?? 0x135954FF
        Canvas { ctx, size in
            let whole = CGRect(origin: .zero, size: size)
            ctx.fill(Path(whole), with: .color(Color(rgba: color)))
            let fold: [Gradient.Stop] = [.init(color: .black.opacity(0.27), location: 0), .init(color: .black.opacity(0), location: 0.04),
                                         .init(color: .black.opacity(0.2), location: 0.07), .init(color: .white.opacity(0.13), location: 0.08),
                                         .init(color: .white.opacity(0), location: 0.11)]
            ctx.fill(Path(whole), with: .linearGradient(Gradient(stops: fold), startPoint: .zero, endPoint: CGPoint(x: size.width, y: 0)))
            ctx.scaleBy(x: size.width / 540, y: size.width / 540)
            ctx.fill(Path(CGRect(x: 464, y: 0, width: 27, height: 750)), with: .color(Color(rgb: 0x141718).opacity(0.36)))
            ctx.translateBy(x: 0, y: 30)
            ctx.scaleBy(x: 3, y: 3)
            ctx.stroke(Self.lines(cover.design), with: .color(Color(rgb: 0xFFF1CE)), style: StrokeStyle(lineWidth: 2.8, lineJoin: .round))
        }
        .frame(width: width, height: width / Covers.aspectRatio)
        .clipShape(CoverShape(size: width))
        .shadow(color: .black.opacity(0.22), radius: width / 40, y: width / 70)
    }

    /// One in three of the lines, on a grid of 180 x 230.
    private static func lines(_ design: String) -> Path {
        var out = Path()
        func turned(_ path: Path, _ degrees: Double, about c: CGPoint) {
            out.addPath(path, transform: CGAffineTransform(translationX: c.x, y: c.y).rotated(by: degrees * .pi / 180).translatedBy(x: -c.x, y: -c.y))
        }
        for i in stride(from: 0, to: 15, by: 3) {
            let j = Double(i)
            switch design {
            case "rosette": turned(Path(ellipseIn: CGRect(x: 28, y: 89, width: 120, height: 50)), 12 * j, about: CGPoint(x: 88, y: 114))
            case "orbit": turned(Path(CGRect(x: 45, y: 71, width: 87, height: 87)), 4 * j, about: CGPoint(x: 89, y: 114))
            case "waves":
                let y = 65 + 7 * j
                out.move(to: CGPoint(x: 25, y: y))
                out.addQuadCurve(to: CGPoint(x: 87, y: y - 8), control: CGPoint(x: 60, y: y - 62))
                out.addQuadCurve(to: CGPoint(x: 155, y: y - 18), control: CGPoint(x: 114, y: y + 46))
            default:
                out.move(to: CGPoint(x: 89, y: 184))
                out.addQuadCurve(to: CGPoint(x: 90, y: 40), control: CGPoint(x: 15 + 10 * j, y: 120))
                out.addQuadCurve(to: CGPoint(x: 89, y: 184), control: CGPoint(x: 170 - 9 * j, y: 100))
            }
        }
        return out
    }
}

/// What the Leonardo theme shows for a cover the app gave and nobody chose. It is not one of the
/// covers that can be saved.
struct LeonardoCover: View {
    var title: String

    static func suits(_ cover: CoverInfo, theme: AppTheme) -> Bool { theme == .leonardo && cover.isGiven }

    var body: some View {
        GeometryReader { geo in
            let w = geo.size.width, isMini = w < 80
            Image(isMini ? "LeonardoCoverMini" : "LeonardoCover").resizable()
                .overlay(alignment: .bottom) {
                    if !isMini {
                        Text(title).font(.custom("Georgia-Bold", fixedSize: w * 0.07)).lineLimit(2).multilineTextAlignment(.center)
                            .foregroundStyle(Color(rgb: 0x573419))
                            .frame(maxWidth: w * 0.71)
                            .padding(.bottom, w * 0.06)
                            .offset(x: -w * 0.011)
                    }
                }
                .clipShape(CoverShape(size: w))
        }
        .aspectRatio(Covers.aspectRatio, contentMode: .fit)
        .shadow(color: .black.opacity(0.13), radius: 4, y: 3)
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
    var currentPhoto: CoverPhoto?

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
        draft.cover.automatic = false
        draft.cover.label = label.rawValue + (round && label.hasCorners ? CoverLabel.round : "")
    }

    private var designs: some View {
        ForEach(Covers.catalog.filter { $0.group == tab.group }) { d in
            let selected = d.id == draft.cover.design
            let cover = selected ? draft.cover.chosen : CoverInfo(design: d.id, color: color(for: d))
            Button {
                // Lifting the finger after a long press is not a choice.
                if !selected || draft.cover.automatic, zoomed == nil { draft = CoverDraft(cover: cover) }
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
                    CoverView(cover: draft.cover, title: title, photo: draft.photo.map(CoverPhoto.temporary) ?? currentPhoto, width: 84)
                } else {
                    placeholder("photo")
                }
            }
        }
        .buttonStyle(.plain)
        .onEnlarge {
            guard draft.cover.isPhoto else { return }
            zoomed = ZoomedCover(cover: draft.cover, title: title, photo: draft.photo.map(CoverPhoto.temporary) ?? currentPhoto)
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
                    draft.cover.automatic = false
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
    @State private var zoomed: ZoomedCover?

    init(notebook: NotebookSummary, save: @escaping (CoverDraft) -> Void) {
        self.notebook = notebook
        self.save = save
        _draft = State(initialValue: CoverDraft(cover: notebook.info.cover))
    }

    private var currentPhoto: CoverPhoto? { notebook.info.cover.asset.map { .asset($0, in: notebook.url) } }

    var body: some View {
        NavigationStack {
            ThemedForm {
                Section {
                    HStack {
                        Spacer()
                        if draft.cover.isFirstPage {
                            Group {
                                if !notebook.isSecure, let page = notebook.info.pages.first {
                                    PagePicture(notebook: notebook, page: page)
                                        .aspectRatio(page.paper.width / page.paper.height, contentMode: .fit)
                                } else { Color.white }
                            }
                            .frame(width: 190, height: 190 / Covers.aspectRatio)
                            .shadow(color: .black.opacity(0.2), radius: 5, y: 2)
                        } else {
                            CoverView(cover: draft.cover, title: notebook.title, notebook: notebook.info.id,
                                      photo: draft.photo.map(CoverPhoto.temporary) ?? currentPhoto, width: 190)
                                .onEnlarge {
                                    zoomed = ZoomedCover(cover: draft.cover, title: notebook.title, notebook: notebook.info.id,
                                                         photo: draft.photo.map(CoverPhoto.temporary) ?? currentPhoto)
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
