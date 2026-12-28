// Run with scripts/test-contact-samples.sh. ContactSamples.swift needs only Foundation.
import Foundation

struct Sample: Equatable { var x: Double, y: Double, time: Double }

func check(_ ok: Bool, _ what: String, line: Int = #line) {
    guard ok else { print("FAILED line \(line): \(what)"); exit(1) }
}

/// The path of a contact given to the canvas in these batches.
func drawn(_ batches: [[Sample]]) -> [Sample] {
    var contact = ContactSamples()
    return batches.flatMap { contact.inOrder($0, time: \.time) }
}

func length(_ s: [Sample]) -> Double { zip(s, s.dropFirst()).reduce(0) { $0 + hypot($1.1.x - $1.0.x, $1.1.y - $1.0.y) } }

// A contact as measured on the iPad: 17 ms, then cancelled. Its last event had the ends of
// three contacts cancelled in another notebook a minute and a half before.
let real = [Sample(x: 305.4, y: 105.7, time: 100), Sample(x: 305.4, y: 105.8, time: 100.004), Sample(x: 305.4, y: 106.1, time: 100.008),
            Sample(x: 305.4, y: 106.2, time: 100.013), Sample(x: 305.5, y: 106.3, time: 100.017)]
let old = [Sample(x: 320.7, y: 38.9, time: 10.8), Sample(x: 328.9, y: 33.1, time: 11.0), Sample(x: 339.9, y: 34.4, time: 11.3)]
let kept = drawn([[real[0]], [real[1], real[2]], [real[3], real[4]], old + [real[4]]])
check(length(kept) < 1, "false line of \(Int(length(kept))) points")
check(kept == real + [real[4]], "own samples kept")

// Older ones between those of the contact.
check(drawn([[real[0]], [real[1], old[0], real[2]]]) == Array(real[0...2]), "between")
// Ordinary batches are untouched, also with the same time twice.
check(drawn([[real[0]], [real[0], real[1]], [real[1]]]) == [real[0], real[0], real[1], real[1]], "same time")
check(drawn([[], [real[0]]]) == [real[0]], "empty batch")
// Each contact starts anew.
check(drawn([[old[0]], [old[1]]]) == Array(old[0...1]), "another contact")
print("ContactSamples: all checks passed")
