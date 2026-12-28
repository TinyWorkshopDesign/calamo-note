// Run with scripts/test-pencil-trace.sh. PencilTrace.swift needs only Foundation.
import Foundation

func check(_ ok: Bool, _ what: String, line: Int = #line) {
    guard ok else { print("FAILED line \(line): \(what)"); exit(1) }
}

typealias Stroke = PencilTrace.Stroke

func stroke(ms: Int = 200, samples: Int = 48, length: Double = 45, committed: Double? = 45, cancelled: Bool = false) -> Stroke {
    var s = Stroke()
    s.tool = "pen"; s.durationMS = ms; s.samples = samples; s.moves = samples / 2
    s.inputLength = length; s.committedLength = committed; s.earlyLength = min(length, 15); s.cancelled = cancelled
    return s
}

func probe(labels: [String] = ["Gate|window|other|possible|true|true"]) -> PencilProbe {
    var p = PencilProbe(start: .init(sinceLaunchMS: 5000, sinceOpenMS: 2000, contact: 3, edges: [100, 200, 700, 900]), recognizers: labels)
    for i in 0..<30 { p.add(x: 50 + Double(i) * 0.05, y: 80, pressure: 0.1, time: 10 + Double(i) / 240) }
    return p
}

@MainActor func add(_ r: PencilTraceRecorder, _ s: Stroke, visit: Int, at time: TimeInterval, end: [String] = []) {
    var p = probe()
    p.place.deferred = r.trace.visitLog?.last?.defers == true ? 15 : 0
    r.finished(s, probe: p, visit: visit, began: time, ended: time + Double(s.durationMS) / 1000,
               recognizersAtEnd: end, inactive: false, detached: false)
}

/// The folder is a new one made by the script, which also removes it.
@MainActor func run(in folder: URL) throws {
    let url = folder.appendingPathComponent("new/PencilTrace.json")
    func read() throws -> PencilTrace { try JSONDecoder().decode(PencilTrace.self, from: Data(contentsOf: url)) }

    // Classification: contacts like those measured on the iPad, and the edges of each rule.
    check(stroke(ms: 71, samples: 18, length: 1.15, committed: 1.15, cancelled: true).reason == "cancelled", "measured cancellation")
    check(stroke(ms: 133, samples: 30, length: 34.4, committed: 34.3).reason == nil, "quick line")
    check(stroke(ms: 854, samples: 203, length: 29.6, committed: 29.6).reason == nil, "slow line")
    check(stroke(ms: 80, samples: 19, length: 1, committed: 1).reason == "short", "dot")
    check(stroke(ms: 300, samples: 70, length: 1, committed: 1).reason == nil, "a long rest is not a short contact")
    check(stroke(ms: 300, samples: 2).reason == "short", "two samples")
    check(stroke(committed: nil).reason == "lost", "nothing committed")
    check(stroke(committed: 20).reason == "lost", "committed much shorter")
    var snapped = stroke(committed: 20)
    snapped.snapped = true
    check(snapped.reason == nil, "a shape replaces the path")

    // Taken from the view and gone on, or lost all the same.
    var rescued = stroke()
    rescued.takenMS = 29
    rescued.takenLength = 1.35
    check(rescued.reason == "rescued", "went on")
    rescued.cancelled = true
    check(rescued.reason == "cancelled", "taken from the recognizer too")
    rescued.cancelled = false
    let saved = PencilTraceRecorder(url: folder.appendingPathComponent("rescued.json"))
    let first = saved.opened()
    add(saved, stroke(), visit: first, at: 1)
    add(saved, rescued, visit: first, at: 2)
    check(saved.trace.visitLog?[0].rescued == 1 && saved.trace.visitLog?[0].strokes == 2 && saved.trace.totals["pen"]?.rescued == 1, "rescued counted")
    check(saved.trace.cancelled.map(\.reason) == ["rescued"] && saved.trace.contacts?.last?[2] == 4, "rescued kept in full")

    // First samples: relative, limited, with the path of the first 84 ms.
    var p = probe()
    check(p.firstSamples.count == PencilTrace.maxSamples && p.firstSamples[0] == [0, 0, 100], "first samples")
    check(p.firstSamples[23] == [96, 115, 100], "distance from the start: \(p.firstSamples[23])")
    check(abs(p.earlyLength - 1.0) < 0.0001, "early path \(p.earlyLength)")
    p.add(x: .nan, y: 0, pressure: .infinity, time: 11)
    p.sees(directs: 2, radius: 21.26)
    p.sees(directs: 1, radius: 5)
    check(p.direct.most == 2 && p.direct.largestRadius == 21.3, "palm")
    check(PencilTrace.int(.nan) == -1 && PencilTrace.int(1e30) == 1_000_000_000 && PencilTrace.ms(-1) == 0, "odd numbers")

    // Still starts among the normal strokes.
    var starts = PencilTrace()
    var still = stroke(ms: 854)
    still.earlyLength = 0.8
    starts.count(still)
    starts.count(stroke())
    check(starts.totals["pen"]?.stillStart == 1 && starts.totals["pen"]?.normal == 2, "still start")

    // Eight launches of one visit each: more than three visits, and every one in the file.
    for day in 1...8 {
        let r = PencilTraceRecorder(url: url)
        r.launched()
        let visit = r.opened()
        check(visit == day, "visit \(visit) on day \(day)")
        for i in 0..<10 { add(r, stroke(), visit: visit, at: Double(i)) }
        add(r, stroke(ms: 71, samples: 18, length: 1.15, committed: 1.15, cancelled: true), visit: visit, at: 10.5,
            end: ["Gate|window|other|began|true|true"])
        r.save(waiting: true)
    }
    var t = try read()
    check(t.launches == 8 && t.visits == 8 && t.cancelled.map(\.visit) == Array(1...8), "survives relaunch")
    check(t.cancelled.map(\.launch) == Array(1...8), "launch numbers")
    check(t.totals["pen"]?.normal == 80 && t.totals["pen"]?.cancelled == 8 && t.totals["pen"]?.samples == 80 * 48, "totals")
    check(t.labels.count == 2 && t.cancelled[7].recognizersAtStart == [0] && t.cancelled[7].recognizersAtEnd == [1], "labels shared")
    let kept = t.cancelled[7]
    check(kept.previous.count == 5 && kept.previous.last?.gapMS == 1300 && kept.previous.allSatisfy(\.sameVisit), "previous strokes")
    check(kept.start.edges == [100, 200, 700, 900] && kept.start.sinceLaunchMS == 5000 && kept.start.sinceOpenMS == 2000, "start")

    // An incident is on disk without waiting for the app to go to the background.
    let killed = PencilTraceRecorder(url: url)
    killed.launched()
    add(killed, stroke(cancelled: true), visit: killed.opened(), at: 1)
    for _ in 0..<100 where try read().cancelled.count != 9 { usleep(10_000) }
    check(try read().cancelled.count == 9, "written at once")
    check(try URL(fileURLWithPath: url.path).resourceValues(forKeys: [.isExcludedFromBackupKey]).isExcludedFromBackup == true, "not in backups")

    // Many dots never push out cancellations, and each list has its limit.
    let many = PencilTraceRecorder(url: url)
    many.launched()
    let visit = many.opened()
    for i in 0..<1000 { add(many, stroke(ms: 60, samples: 14, length: 1, committed: 1), visit: visit, at: Double(i)) }
    many.save(waiting: true)
    t = try read()
    check(t.cancelled.count == 9 && t.short.count == PencilTrace.maxShort && t.dropped == 900, "dots")
    check(t.totals["pen"]?.short == 1000, "all dots counted")

    // The largest possible content stays under the limit of the file, newest kept.
    var full = PencilTrace()
    for i in 0..<400 { _ = full.label("\(i)" + String(repeating: "y", count: 300)) }
    check(full.labels.count == PencilTrace.maxLabels && full.label("new") == -1, "labels limited")
    let previous = (0..<5).map { PencilTrace.Previous(stroke: stroke(), gapMS: $0, sameVisit: true) }
    for i in 0..<500 {
        for reason in ["cancelled", "short"] {
            full.add(PencilTrace.Incident(reason: reason, launch: 1, visit: i, start: probe().start, stroke: stroke(), direct: .init(),
                recognizersAtStart: Array(repeating: 255, count: 40), recognizersAtEnd: Array(repeating: 255, count: 40),
                firstSamples: Array(repeating: [100_000, 100_000, 1000], count: 24), previous: previous,
                witness: Dictionary(uniqueKeysWithValues: ["content", "window"].map {
                    ($0, .init(before: 10_000, after: 10_000, afterMS: 100_000, afterLength: 10_000.25, end: "cancelled", endMS: -100_000))
                })))
        }
    }
    full.visits = 10_000
    full.visitLog = (0..<PencilTrace.maxVisits).map {
        .init(number: 10_000 + $0, launch: 10_000, defers: false, received: Array(repeating: 15, count: 8), normal: 10_000, cancelled: 10_000, short: 10_000,
              lost: 10_000, noInk: Dictionary(uniqueKeysWithValues: PencilTrace.NoInk.allCases.map { ($0.rawValue, 10_000) }))
    }
    for i in 0..<5000 {
        full.contact(visit: 10_000, number: i, outcome: 16, edges: [10_000, 10_000], place: .init(orientation: i % 100, window: [1000, 1000, 1000, 1000], screen: [1000, 1000]), direct: 10, gap: .init(previousMS: 10_000_000, distance: 10_000, directMS: 10_000_000))
    }
    let data = try full.encoded()
    let small = try JSONDecoder().decode(PencilTrace.self, from: data)
    check(data.count <= PencilTrace.maxBytes, "file limit \(data.count)")
    check(small.cancelled.last?.visit == 499 && small.cancelled.count + small.short.count + small.dropped == 1000, "newest kept, rest counted")
    check(try full.encoded(limit: 1).count < 160_000, "ends with nothing left to remove")

    // Each visit keeps what it asked and got at the edges, and its counts, across relaunches.
    let turns = folder.appendingPathComponent("turns.json")
    for (day, mode) in [true, false, false, true].enumerated() {
        let r = PencilTraceRecorder(url: turns)
        r.launched()
        let visit = r.opened(defers: mode)
        for n in 1...2 { r.noInk(.outsidePage, visit: visit, number: n, edges: [3, 4, 5, 6], place: .init(deferred: mode ? 15 : 0), direct: 1, gap: .init(previousMS: 120, distance: 41)) }
        if day != 1 { add(r, stroke(cancelled: day == 0), visit: visit, at: 1) }
        r.save(waiting: true)
    }
    let log = try JSONDecoder().decode(PencilTrace.self, from: Data(contentsOf: turns)).visitLog ?? []
    check(log.map(\.number) == [1, 2, 3, 4] && log.map(\.received) == [[15], [0], [0], [15]], "what each visit asked and got")
    check(log[0].cancelled == 1 && log[2].normal == 1 && log[1].strokes == 0, "strokes of each visit")
    check(log.allSatisfy { $0.noInk == ["outsidePage": 2] }, "contacts without ink")

    // Where each contact began, in short.
    var where_ = try JSONDecoder().decode(PencilTrace.self, from: Data(contentsOf: turns))
    check(where_.contacts?.prefix(3) == [[1, 1, 14, 5, 5, 0, 1, 120, 40, -1], [1, 2, 14, 5, 5, 0, 1, 120, 40, -1], [1, 3, 1, 100, 200, 0, 0, -1, -1, -1]], "contacts \(where_.contacts ?? [])")
    check(where_.contacts?.count == 11 && where_.places?.map(\.deferred) == [15, 0], "places written once")
    let raw = String(decoding: try Data(contentsOf: turns), as: UTF8.self)
    check(PencilTrace.NoInk.allCases.map(\.rawValue) == ["pencilBusy", "otherBusy", "refused", "textBox", "outsidePage", "tool", "core"] && raw.contains("[1,3,1,100,200,0,0,-1,-1,-1]"), "codes as in the README")
    for i in 0..<10_000 {
        where_.contact(visit: 1000 + i, number: 100_000, outcome: 16, edges: [10_000, 10_000], place: .init(orientation: i % 100), direct: 10)
    }
    check(where_.contacts!.count <= PencilTrace.maxContacts && where_.contacts?.last?[0] == 10_999 && where_.places?.count == PencilTrace.maxPlaces, "contacts limited")

    // A passive recognizer: what comes after the canvas lost the contact.
    var goesOn = PencilWatch()
    for i in 0..<5 { goesOn.add(x: Double(i), y: 0, time: 10 + Double(i) / 100) }
    goesOn.lost(at: 10.04)
    goesOn.add(x: 90, y: 90, time: 3)
    goesOn.add(x: 4, y: 0, time: 10.04)
    for i in 5..<15 { goesOn.add(x: Double(i), y: 0, time: 10 + Double(i) / 100) }
    check(goesOn.result.end == nil, "goes on")
    goesOn.end("ended", at: 10.15)
    goesOn.end("reset", at: 11)
    check(goesOn.result == .init(before: 5, after: 10, afterMS: 100, afterLength: 10, end: "ended", endMS: 110), "goes on: \(goesOn.result)")
    var together = PencilWatch()
    together.add(x: 0, y: 0, time: 10)
    together.end("cancelled", at: 10.02)
    together.lost(at: 10.03)
    check(together.result == .init(before: 1, end: "cancelled", endMS: -10), "cancelled first: \(together.result)")
    let watched = PencilTraceRecorder(url: folder.appendingPathComponent("watched.json"))
    let day = watched.opened()
    add(watched, stroke(), visit: day, at: 1)
    watched.witnessed(.init(before: 9, end: "ended"), at: "window", visit: day, contact: 3, lost: false)
    watched.witnessed(nil, at: "content", visit: day, contact: 3, lost: false)
    add(watched, stroke(cancelled: true), visit: day, at: 2)
    watched.witnessed(.init(before: 5), at: "window", visit: day, contact: 3, lost: true)
    check(watched.trace.cancelled[0].witness?["window"]?.end == nil && watched.trace.visitLog?[0].witness?.count == 2, "waits for the end")
    watched.witnessed(goesOn.result, at: "window", visit: day, contact: 3, lost: true)
    watched.witnessed(together.result, at: "content", visit: day, contact: 3, lost: true)
    watched.save(waiting: true)
    let reread = try JSONDecoder().decode(PencilTrace.self, from: Data(contentsOf: folder.appendingPathComponent("watched.json")))
    check(reread.cancelled[0].witness == ["window": goesOn.result, "content": together.result], "written with the stroke")
    check(reread.visitLog?[0].witness == ["window ended": 1, "content missed": 1, "window ended after cancel": 1, "content cancelled after cancel": 1], "how contacts ended")

    // Records of earlier builds are continued with all they had.
    var old = try JSONSerialization.jsonObject(with: Data(contentsOf: turns)) as! [String: Any]
    for key in ["visitLog", "places", "contacts"] { old[key] = nil }
    try JSONSerialization.data(withJSONObject: old).write(to: turns)
    let updated = PencilTraceRecorder(url: turns)
    check(updated.opened(defers: true) == 5 && updated.trace.cancelled.count == 1 && updated.trace.totals["pen"]?.normal == 2, "older record kept")
    for _ in 0..<400 { _ = updated.opened() }
    check(updated.trace.visitLog?.count == PencilTrace.maxVisits && updated.trace.visitLog?.last?.number == 405, "visits limited")

    // A damaged file is kept aside, and recording goes on.
    try Data("damaged".utf8).write(to: url)
    let after = PencilTraceRecorder(url: url)
    after.launched()
    after.save(waiting: true)
    check(try read().launches == 1, "starts again")
    let aside = url.deletingPathExtension().appendingPathExtension("unreadable.json")
    check(try Data(contentsOf: aside) == Data("damaged".utf8), "damaged file kept")

    // A file that cannot be read now is not replaced, and is continued once it can.
    try FileManager.default.setAttributes([.posixPermissions: 0], ofItemAtPath: url.path)
    let locked = PencilTraceRecorder(url: url)
    locked.launched()
    check(locked.opened() == 0, "no visit while unreadable")
    locked.save(waiting: true)
    try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    check(try read().launches == 1, "unreadable file untouched")
    check(locked.opened() == 1, "tried again")
    locked.save(waiting: true)
    check(try read().launches == 2, "continued")
    print("PencilTrace: all checks passed; largest file \(data.count) bytes")
}

try MainActor.assumeIsolated { try run(in: URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)) }
