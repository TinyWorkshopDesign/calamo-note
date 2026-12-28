import Foundation

/// Keeps the samples of one contact in order. When the system takes a contact away,
/// the coalesced touches of that last event can include the ends of contacts it took
/// away before, even in another notebook (seen on iPadOS 27.4). They are older than
/// what the contact already gave, and drawn they would be long lines across the page.
struct ContactSamples {
    private var last = -TimeInterval.infinity

    mutating func inOrder<Sample>(_ batch: [Sample], time: (Sample) -> TimeInterval) -> [Sample] {
        batch.filter {
            let t = time($0)
            guard t >= last else { return false }
            last = t
            return true
        }
    }
}
