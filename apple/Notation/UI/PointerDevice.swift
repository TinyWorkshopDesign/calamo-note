import Combine
import GameController
import UIKit

/// Whether there is a mouse or a trackpad: always on the Mac, on the iPad and the
/// iPhone while one is connected.
@MainActor
final class PointerDevice: ObservableObject {
    static let shared = PointerDevice()

    @Published private(set) var isConnected = false
    /// As listed by the system. When one leaves it can still be in the list.
    private var mice: Set<ObjectIdentifier> = []
    /// Of a pointer the system does not list.
    private var lastUse: Date?
    private var watches: Set<AnyCancellable> = []

    private init() {
        mice = Set(GCMouse.mice().map(ObjectIdentifier.init))
        let center = NotificationCenter.default
        center.publisher(for: .GCMouseDidConnect).receive(on: DispatchQueue.main).sink { [weak self] n in
            if let mouse = n.object as? GCMouse { self?.mice.insert(ObjectIdentifier(mouse)) }
            self?.update("connect")
        }.store(in: &watches)
        center.publisher(for: .GCMouseDidDisconnect).receive(on: DispatchQueue.main).sink { [weak self] n in
            if let mouse = n.object as? GCMouse { self?.mice.remove(ObjectIdentifier(mouse)) } else { self?.mice.removeAll() }
            self?.lastUse = nil
            self?.update("disconnect")
        }.store(in: &watches)
        // It may have left meanwhile.
        center.publisher(for: UIApplication.didBecomeActiveNotification).sink { [weak self] _ in
            self?.mice = Set(GCMouse.mice().map(ObjectIdentifier.init))
            self?.lastUse = nil
            self?.update("active")
        }.store(in: &watches)
        update("start")
    }

    private func update(_ reason: String) {
        // Debug: `-testMouse YES` as if one were connected.
        let now = isMac || !mice.isEmpty || lastUse != nil || UserDefaults.standard.bool(forKey: "testMouse")
        // Debug: `-logPointer YES` prints what the system says about mice.
        if UserDefaults.standard.bool(forKey: "logPointer") {
            print("pointer \(reason): listed \(GCMouse.mice().map { $0.vendorName ?? "?" }), known \(mice.count), used \(lastUse != nil) -> \(now)")
            fflush(stdout)
        }
        if now != isConnected { isConnected = now }
    }

    /// Something moved the pointer, whatever the system lists.
    func wasUsed() {
        lastUse = Date()
        if !isConnected { update("used") }
    }

    /// A finger or the Pencil is working: a pointer that is not listed and has been
    /// still for a while is taken for gone, until it moves again.
    func otherWasUsed() {
        guard mice.isEmpty, let last = lastUse, Date().timeIntervalSince(last) > 5 else { return }
        lastUse = nil
        update("other used")
    }
}
