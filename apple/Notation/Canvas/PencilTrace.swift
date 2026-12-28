#if PENCIL_DIAGNOSTICS
import Foundation

/// Technical record of suspicious Pencil strokes over days of normal use. Every list
/// and the file have a limit. Of a contact only where it began is kept, for normal ones
/// to the nearest 5 points, and movement as a distance from there: no line can be
/// drawn again from it.
struct PencilTrace: Codable {
    static let maxCancelled = 200, maxShort = 100, maxBytes = 512 * 1024
    static let maxSamples = 24, maxPrevious = 5, maxLabels = 256
    /// The cancelled contacts seen so far lasted 42 to 84 ms and moved about one point.
    static let earlyMS = 84, stillLength = 1.5
    static let shortMS = 150, shortLength = 5.0

    /// Lengths are in page points.
    struct Stroke: Codable, Equatable {
        var tool = ""
        var durationMS = 0, samples = 0, moves = 0
        var inputLength = 0.0
        var committedLength: Double?
        /// Path in the first `earlyMS`.
        var earlyLength = 0.0
        /// First hover callback after touch-down, if one came during the contact.
        var hoverMS: Int?
        var cancelled = false, snapped = false, direct = false
        /// Samples of earlier contacts that came with it and were not drawn. nil in older records.
        var stale: Int?
        /// When the system took the Pencil from the view, and the path until then. Earlier builds ended
        /// the stroke there; later ones go on. nil when it did not.
        var takenMS: Int?, takenLength: Double?

        /// Why it is kept in full; nil for a normal stroke.
        var reason: String? {
            if cancelled { return "cancelled" }
            guard let committedLength else { return "lost" }
            if !snapped, inputLength > PencilTrace.shortLength, committedLength < inputLength * 0.7 { return "lost" }
            if takenMS != nil { return "rescued" }
            if samples <= 2 || (durationMS < PencilTrace.shortMS && inputLength < PencilTrace.shortLength) { return "short" }
            return nil
        }
    }

    struct Previous: Codable, Equatable {
        var stroke: Stroke
        /// From its end to the start of the suspicious one.
        var gapMS: Int
        var sameVisit: Bool
    }

    /// Fingers and palms, as far as UIKit reports them to the app. A palm the system
    /// rejected before delivery cannot be seen.
    struct Direct: Codable, Equatable {
        var atStart = 0, atEnd = 0, most = 0
        var largestRadius = 0.0
        /// Since the last one seen on the canvas before the stroke, and whether it was cancelled.
        var sinceLastMS: Int?
        var lastWasCancelled = false
    }

    /// What is known when the Pencil touches the page.
    struct Start: Codable, Equatable {
        /// In the app since its first screen, and in the notebook since it was opened.
        /// Time the device sleeps does not count.
        var sinceLaunchMS = 0, sinceOpenMS = 0
        /// Contact of the Pencil in this visit.
        var contact = 0
        var backgrounds = 0
        /// Screen points from the left, top, right and bottom edge of the window.
        var edges: [Int] = []
        /// Relative to the page fitting the window.
        var zoom = 1.0
        var zooming = false, dragging = false
        /// nil in older records.
        var gap: Gap?
    }

    /// Since the hand was last doing something, for contacts that begin as it is put down.
    struct Gap: Codable, Equatable {
        /// From where and when the previous contact of the Pencil in this visit ended for the
        /// canvas, in screen points.
        var previousMS: Int?, distance: Int?
        /// Since a finger or palm was last seen on the canvas.
        var directMS: Int?
    }

    /// What a passive recognizer saw of a contact that was cancelled for the canvas.
    struct Witness: Codable, Equatable {
        /// Samples up to the cancellation, and later ones.
        var before = 0, after = 0
        /// From the cancellation to the last sample, and the path since, in page points.
        var afterMS = 0, afterLength = 0.0
        /// ended, cancelled, reset by UIKit, or replaced by another contact. nil while it goes on.
        var end: String?
        /// From the cancellation; negative when it came first.
        var endMS: Int?
    }

    struct Incident: Codable, Equatable {
        var reason: String
        var launch: Int, visit: Int
        var start: Start
        var stroke: Stroke
        var direct: Direct
        /// Indexes in `labels`; -1 when that list is full.
        var recognizersAtStart: [Int], recognizersAtEnd: [Int]
        var inactiveAtEnd = false, detachedAtEnd = false
        /// The first ones: ms, distance from the first in hundredths of a point, force in thousandths.
        var firstSamples: [[Int]]
        /// The nearest is the last.
        var previous: [Previous]
        /// By where the recognizer is: "content" or "window". nil in older records.
        var witness: [String: Witness]?
    }

    struct Totals: Codable, Equatable {
        var normal = 0, cancelled = 0, short = 0, lost = 0
        /// Of the normal ones.
        var durationMS = 0, samples = 0, length = 0.0
        var direct = 0, hover = 0
        /// Normal strokes that began as still as the cancelled ones and went on.
        var stillStart = 0
        /// Whole strokes that went on after the system took the Pencil from the view.
        var rescued: Int?
    }

    /// One opening of a notebook with Pencil contacts.
    struct Visit: Codable, Equatable {
        var number: Int, launch: Int
        /// Whether the notebook asked the system to defer its gestures at the edges of the screen,
        /// as every other visit of one earlier build did.
        var defers: Bool
        /// The edges (`UIRectEdge`) of the view controller UIKit asks, at the first contact and
        /// whenever they changed: proof that the request got there.
        var received: [Int] = []
        var normal = 0, cancelled = 0, short = 0, lost = 0
        /// Contacts that began no ink, by `NoInk`.
        var noInk: [String: Int]?
        /// nil in builds that did not go on.
        var rescued: Int?
        /// How contacts ended for the passive recognizers, as "window ended", or
        /// "window ended after cancel" when the canvas had lost them. nil without recognizers.
        var witness: [String: Int]?

        mutating func count(_ reason: String?) {
            switch reason {
            case "cancelled": cancelled += 1
            case "lost": lost += 1
            case "short": short += 1
            case "rescued": rescued = (rescued ?? 0) + 1
            default: normal += 1
            }
        }

        var strokes: Int { normal + cancelled + short + lost + (rescued ?? 0) }
    }

    /// What was around a contact. The same one is written once.
    struct Place: Codable, Equatable {
        /// `UIInterfaceOrientation`.
        var orientation = 0
        /// In points; the origin of the window is in the screen, as far as UIKit tells.
        var window: [Int] = [], screen: [Int] = []
        var fullScreen = false
        /// The edges deferred by the view controller UIKit asks.
        var deferred = 0
    }

    /// Why a Pencil contact on the canvas began no ink.
    enum NoInk: String, CaseIterable {
        /// Another contact was still going on: of the Pencil, or of something else.
        case pencilBusy, otherBusy
        /// Not taken by the canvas, such as with a secondary button.
        case refused
        /// In the text box being written.
        case textBox
        /// Beside the pages.
        case outsidePage
        /// The eraser, the lasso, text or the arrow: as intended.
        case tool
        /// The core did not begin the stroke.
        case core
    }

    static let maxVisits = 300, maxPlaces = 64, maxContacts = 4000
    /// Third number of a row of `contacts`; `NoInk` follows from 10 in its order.
    static let outcomes = ["normal", "cancelled", "short", "lost", "rescued"]

    var version = 1
    var launches = 0, visits = 0
    var totals: [String: Totals] = [:]
    /// "class|where|category|state|cancels touches|lists Pencil"
    var labels: [String] = []
    var cancelled: [Incident] = [], short: [Incident] = []
    /// Older incidents removed to stay within the limits.
    var dropped = 0
    /// The last visits. nil in records of earlier builds, which never deferred.
    var visitLog: [Visit]?
    var places: [Place]?
    /// The last contacts, without names to stay small: visit, contact in the visit, outcome,
    /// x and y in the window, index in `places` (-1 when full), fingers or palms at most, and
    /// the three of `Gap` (-1 for none). Older rows end before these.
    var contacts: [[Int]]?

    mutating func place(_ place: Place) -> Int {
        if let i = places?.firstIndex(of: place) { return i }
        guard (places?.count ?? 0) < Self.maxPlaces else { return -1 }
        places = (places ?? []) + [place]
        return places!.count - 1
    }

    mutating func contact(visit: Int, number: Int, outcome: Int, edges: [Int], place: Place, direct: Int, gap: Gap = .init()) {
        let near = { (n: Int?) in n.map { Int((Double($0) / 5).rounded()) * 5 } ?? -1 }
        // In place: this is for each stroke.
        if contacts == nil { contacts = [] }
        contacts!.append([visit, number, outcome, near(edges.first), near(edges.dropFirst().first), self.place(place), direct,
                          gap.previousMS ?? -1, near(gap.distance), gap.directMS ?? -1])
        if contacts!.count > Self.maxContacts { contacts!.removeFirst(Self.maxContacts / 10) }
    }

    mutating func inVisit(_ number: Int, _ change: (inout Visit) -> Void) {
        guard let i = visitLog?.lastIndex(where: { $0.number == number }) else { return }
        change(&visitLog![i])
    }

    mutating func label(_ text: String) -> Int {
        let text = String(text.prefix(160))
        if let i = labels.firstIndex(of: text) { return i }
        guard labels.count < Self.maxLabels else { return -1 }
        labels.append(text)
        return labels.count - 1
    }

    mutating func count(_ s: Stroke) {
        var t = totals[s.tool] ?? Totals()
        switch s.reason {
        case "cancelled": t.cancelled += 1
        case "lost": t.lost += 1
        case "short": t.short += 1
        case "rescued": t.rescued = (t.rescued ?? 0) + 1
        default:
            t.normal += 1
            t.durationMS += s.durationMS
            t.samples += s.samples
            t.length += s.inputLength
            if s.direct { t.direct += 1 }
            if s.hoverMS != nil { t.hover += 1 }
            if s.durationMS > Self.earlyMS, s.earlyLength <= Self.stillLength { t.stillStart += 1 }
        }
        totals[s.tool] = t
    }

    /// Dots are short too, and frequent: they never push out the cancelled strokes.
    mutating func add(_ incident: Incident) {
        if incident.reason == "short" {
            short.append(incident)
            if short.count > Self.maxShort { short.removeFirst(); dropped += 1 }
        } else {
            cancelled.append(incident)
            if cancelled.count > Self.maxCancelled { cancelled.removeFirst(); dropped += 1 }
        }
    }

    func encoded(limit: Int = maxBytes) throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = .sortedKeys
        var copy = self
        var data = try encoder.encode(copy)
        while data.count > limit, !(copy.short.isEmpty && copy.cancelled.isEmpty && copy.contacts?.isEmpty != false) {
            if copy.short.isEmpty, let n = copy.contacts?.count, n > 0 {
                copy.contacts!.removeFirst(max(1, n / 4))
            } else if copy.short.isEmpty {
                let n = max(1, copy.cancelled.count / 10)
                copy.cancelled.removeFirst(n)
                copy.dropped += n
            } else {
                let n = max(1, copy.short.count / 5)
                copy.short.removeFirst(n)
                copy.dropped += n
            }
            data = try encoder.encode(copy)
        }
        return data
    }
}

/// Measures one contact while it lasts.
struct PencilProbe {
    let start: PencilTrace.Start
    let recognizers: [String]
    var direct = PencilTrace.Direct()
    var place = PencilTrace.Place()
    var stale = 0
    private(set) var firstSamples: [[Int]] = []
    private(set) var earlyLength = 0.0
    private var first: (x: Double, y: Double, time: TimeInterval)?
    private var last: (x: Double, y: Double)?

    init(start: PencilTrace.Start, recognizers: [String]) {
        self.start = start
        self.recognizers = recognizers
    }

    mutating func add(x: Double, y: Double, pressure: Double, time: TimeInterval) {
        let origin = first ?? (x, y, time)
        first = origin
        let ms = PencilTrace.ms(time - origin.time)
        if let last, ms <= PencilTrace.earlyMS { earlyLength += hypot(x - last.x, y - last.y) }
        last = (x, y)
        guard firstSamples.count < PencilTrace.maxSamples else { return }
        firstSamples.append([ms, PencilTrace.int(hypot(x - origin.x, y - origin.y) * 100), PencilTrace.int(pressure * 1000)])
    }

    mutating func sees(directs count: Int, radius: Double) {
        direct.most = max(direct.most, count)
        direct.largestRadius = max(direct.largestRadius, (radius * 10).rounded() / 10)
    }
}

/// Measures a contact for a passive recognizer, before and after the canvas lost it.
struct PencilWatch {
    private(set) var result = PencilTrace.Witness()
    private var last: (x: Double, y: Double, time: TimeInterval)?
    private var lostAt: TimeInterval?

    mutating func add(x: Double, y: Double, time: TimeInterval) {
        // Repeated, or left over from earlier contacts.
        if let last, time <= last.time { return }
        if let lostAt, time > lostAt {
            result.after += 1
            result.afterMS = PencilTrace.ms(time - lostAt)
            if let last { result.afterLength += hypot(x - last.x, y - last.y) }
        } else {
            result.before += 1
        }
        last = (x, y, time)
    }

    mutating func lost(at time: TimeInterval) {
        lostAt = time
        if result.end != nil, let endedAt { result.endMS = PencilTrace.int((endedAt - time) * 1000) }
    }

    private var endedAt: TimeInterval?

    mutating func end(_ how: String, at time: TimeInterval) {
        guard result.end == nil else { return }
        result.end = how
        endedAt = time
        result.afterLength = (result.afterLength * 100).rounded() / 100
        if let lostAt { result.endMS = PencilTrace.int((time - lostAt) * 1000) }
    }
}

extension PencilTrace {
    static func int(_ value: Double) -> Int { value.isFinite ? Int(max(-1e9, min(1e9, value.rounded()))) : -1 }
    static func ms(_ seconds: TimeInterval) -> Int { int(max(0, seconds) * 1000) }
}

/// Keeps the trace in memory and writes it away from the main thread.
@MainActor
final class PencilTraceRecorder {
    /// Not in Caches, which the system may empty between one day and the next.
    static let shared = PencilTraceRecorder(url: URL.applicationSupportDirectory.appendingPathComponent("PencilTrace.json"))

    private let url: URL
    private let queue = DispatchQueue(label: "pencil trace", qos: .utility)
    private(set) var trace = PencilTrace()
    private var isLoaded = false, isDirty = false
    private(set) var launchedAt = ProcessInfo.processInfo.systemUptime
    private var recent: [(stroke: PencilTrace.Stroke, end: TimeInterval, visit: Int)] = []

    init(url: URL) { self.url = url }

    func launched() {
        launchedAt = ProcessInfo.processInfo.systemUptime
        trace.launches += 1
        isDirty = true
        save()
    }

    /// The number of the new visit.
    func opened(defers: Bool = false) -> Int {
        load()
        guard isLoaded else { return 0 }
        trace.visits += 1
        trace.visitLog = (trace.visitLog ?? []).suffix(PencilTrace.maxVisits - 1) + [.init(number: trace.visits, launch: trace.launches, defers: defers)]
        isDirty = true
        return trace.visits
    }

    /// A contact that began no ink.
    func noInk(_ reason: PencilTrace.NoInk, visit: Int, number: Int, edges: [Int], place: PencilTrace.Place, direct: Int, gap: PencilTrace.Gap = .init()) {
        load()
        guard isLoaded else { return }
        trace.contact(visit: visit, number: number, outcome: 10 + PencilTrace.NoInk.allCases.firstIndex(of: reason)!,
                      edges: edges, place: place, direct: direct, gap: gap)
        trace.inVisit(visit) { $0.noInk = ($0.noInk ?? [:]).merging([reason.rawValue: 1], uniquingKeysWith: +) }
        deferring(place.deferred, visit: visit)
        isDirty = true
    }

    /// What the recognizer at `place` saw of a contact; nil if nothing. `lost` when it was cancelled
    /// for the canvas: then this comes after `finished`, again when the contact is over there too.
    func witnessed(_ seen: PencilTrace.Witness?, at place: String, visit: Int, contact: Int, lost: Bool) {
        guard isLoaded else { return }
        isDirty = true
        if lost, let seen, let i = trace.cancelled.lastIndex(where: { $0.visit == visit && $0.start.contact == contact }) {
            trace.cancelled[i].witness = (trace.cancelled[i].witness ?? [:]).merging([place: seen]) { $1 }
        }
        // One that goes on is counted when it is over.
        if lost, seen != nil, seen?.end == nil { return }
        let key = "\(place) \(seen.map { $0.end ?? "late" } ?? "missed")" + (lost ? " after cancel" : "")
        trace.inVisit(visit) { $0.witness = ($0.witness ?? [:]).merging([key: 1], uniquingKeysWith: +) }
        if lost { save() }
    }

    /// The edges UIKit defers at a contact.
    private func deferring(_ edges: Int, visit: Int) {
        trace.inVisit(visit) { if $0.received.last != edges, $0.received.count < 8 { $0.received.append(edges) } }
    }

    func finished(_ stroke: PencilTrace.Stroke, probe: PencilProbe, visit: Int, began: TimeInterval, ended: TimeInterval,
                  recognizersAtEnd: [String], inactive: Bool, detached: Bool) {
        load()
        guard isLoaded else { return }
        trace.count(stroke)
        trace.inVisit(visit) { $0.count(stroke.reason) }
        deferring(probe.place.deferred, visit: visit)
        trace.contact(visit: visit, number: probe.start.contact, outcome: PencilTrace.outcomes.firstIndex(of: stroke.reason ?? "normal") ?? 0,
                      edges: probe.start.edges, place: probe.place, direct: max(probe.direct.most, probe.direct.atStart), gap: probe.start.gap ?? .init())
        isDirty = true
        if let reason = stroke.reason {
            let previous = recent.map {
                PencilTrace.Previous(stroke: $0.stroke, gapMS: PencilTrace.ms(began - $0.end), sameVisit: $0.visit == visit)
            }
            trace.add(PencilTrace.Incident(
                reason: reason, launch: trace.launches, visit: visit, start: probe.start, stroke: stroke, direct: probe.direct,
                recognizersAtStart: probe.recognizers.map { trace.label($0) }, recognizersAtEnd: recognizersAtEnd.map { trace.label($0) },
                inactiveAtEnd: inactive, detachedAtEnd: detached, firstSamples: probe.firstSamples, previous: previous))
            save()
        }
        recent.append((stroke, ended, visit))
        if recent.count > PencilTrace.maxPrevious { recent.removeFirst() }
    }

    /// Continues what earlier launches wrote. A file that cannot be read now, as before
    /// the first unlock, is left alone and tried again later: nothing is recorded until then.
    private func load() {
        guard !isLoaded else { return }
        guard FileManager.default.fileExists(atPath: url.path) else { isLoaded = true; return }
        guard let data = try? Data(contentsOf: url) else { return }
        isLoaded = true
        guard var old = try? JSONDecoder().decode(PencilTrace.self, from: data), old.version == trace.version else {
            // Kept aside rather than lost, and out of the way of the new one.
            let aside = url.deletingPathExtension().appendingPathExtension("unreadable.json")
            try? FileManager.default.removeItem(at: aside)
            do { try FileManager.default.moveItem(at: url, to: aside) } catch { isLoaded = false }
            return
        }
        // Launches are the only thing counted before the first successful reading.
        old.launches += trace.launches
        trace = old
    }

    /// `waiting` when the app may be about to end.
    func save(waiting: Bool = false) {
        load()
        if isLoaded, isDirty {
            isDirty = false
            let copy = trace, url = url
            queue.async {
                guard let data = try? copy.encoded() else { return }
                try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
                #if os(iOS)
                try? data.write(to: url, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
                #else
                try? data.write(to: url, options: .atomic)
                #endif
                var values = URLResourceValues(), file = url
                values.isExcludedFromBackup = true
                try? file.setResourceValues(values)
            }
        }
        if waiting { queue.sync {} }
    }
}
#endif
