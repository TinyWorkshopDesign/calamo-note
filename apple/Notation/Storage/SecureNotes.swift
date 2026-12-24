import LocalAuthentication
import Security
import os

/// The key of the secure notes in the keychain of this device, given by the system
/// only after a look at the face or the finger of its owner. It never leaves the
/// device, and is gone if faces or fingers are changed: then the password is needed.
enum BiometricKey {
    /// Tests have their own.
    private static let test = UserDefaults.standard.string(forKey: "testLibrary").map { "-\($0)" } ?? ""
    private static let vaultKey = "notation.secure.biometricVault" + test

    /// Vault whose key is kept; nil: none.
    static var vault: String? { UserDefaults.standard.string(forKey: vaultKey) }

    /// "Face ID" or "Touch ID"; nil if this device has none, or it is not set up. Kept: the
    /// system takes a while to answer, and screens ask at every letter typed in them.
    static var name: String? {
        if let known = known.withLock({ $0 }) { return known }
        return refreshName()
    }

    private static let known = OSAllocatedUnfairLock<String??>(initialState: nil)

    /// Asks the system again: it can be set up while the app is in the background.
    @discardableResult
    static func refreshName() -> String? {
        let name = systemName
        known.withLock { $0 = .some(name) }
        return name
    }

    private static var systemName: String? {
        guard isAllowed else { return nil }
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: nil) else { return nil }
        switch context.biometryType {
        case .faceID: return "Face ID"
        case .touchID: return "Touch ID"
        case .opticID: return "Optic ID"
        default: return nil
        }
    }

    /// It has Touch ID, but not now: under the lid of a Mac that is closed.
    static var isUnderLid: Bool {
        guard isMac, isAllowed else { return false }
        let context = LAContext()
        var error: NSError?
        return !context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &error)
            && context.biometryType == .touchID && error?.code != LAError.biometryNotEnrolled.rawValue
    }

    static var symbol: String { name == "Touch ID" ? "touchid" : name == "Optic ID" ? "opticid" : "faceid" }

    private static let item: [CFString: Any] = [
        kSecClass: kSecClassGenericPassword,
        kSecAttrService: "design.tinyworkshop.notation.secure",
        kSecAttrAccount: "vault" + test,
        kSecUseDataProtectionKeychain: true,
    ]

    /// Copies of the app that are not signed by a developer have no keychain on the Mac.
    private static let isAllowed: Bool = {
        let context = LAContext()
        context.interactionNotAllowed = true
        return SecItemCopyMatching(item.merging([kSecUseAuthenticationContext: context]) { $1 } as CFDictionary, nil) != errSecMissingEntitlement
    }()

    private static func check(_ status: OSStatus) throws {
        guard status != errSecSuccess else { return }
        throw CoreError(message: SecCopyErrorMessageString(status, nil) as String? ?? loc("Keychain error \(status)."))
    }

    static func save(vault: String) throws {
        let secret = try Core.secret(ofVault: vault)
        guard let access = SecAccessControlCreateWithFlags(nil, kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly, .biometryCurrentSet, nil) else {
            throw CoreError(message: loc("This device can not keep the key."))
        }
        forget()
        try check(SecItemAdd(item.merging([kSecValueData: Data(secret.utf8), kSecAttrAccessControl: access]) { $1 } as CFDictionary, nil))
        UserDefaults.standard.set(vault, forKey: vaultKey)
    }

    static func forget() {
        SecItemDelete(item as CFDictionary)
        UserDefaults.standard.removeObject(forKey: vaultKey)
    }

    /// Asks for the face or the finger and unlocks. False if that was cancelled.
    /// Waits for the person: call off the main thread.
    static func unlock() throws -> Bool {
        let context = LAContext()
        context.localizedReason = loc("Unlock your secure notes")
        context.localizedFallbackTitle = ""
        var found: CFTypeRef?
        let status = SecItemCopyMatching(item.merging([kSecReturnData: true, kSecUseAuthenticationContext: context]) { $1 } as CFDictionary, &found)
        switch status {
        case errSecSuccess: break
        case errSecUserCanceled, errSecAuthFailed: return false
        case errSecItemNotFound:
            forget()
            throw CoreError(message: loc("The faces or fingers of this device have changed. Unlock with the password."))
        default: try check(status)
        }
        guard let data = found as? Data, let secret = String(data: data, encoding: .utf8) else { return false }
        _ = try Core.unlock(secret: secret)
        return true
    }
}

/// The lock of the vault in use, kept on this device: without it, a password chosen
/// before there is any notebook would be forgotten at the first lock.
enum KnownVault {
    /// Tests have their own.
    private static let key = "notation.secure.vault" + (UserDefaults.standard.string(forKey: "testLibrary").map { "-\($0)" } ?? "")

    static var saved: (id: String, lock: String)? {
        guard let d = UserDefaults.standard.dictionary(forKey: key) as? [String: String], let id = d["id"], let lock = d["lock"] else { return nil }
        return (id, lock)
    }

    static func save(_ id: String) {
        guard let lock = try? Core.lock(ofVault: id), saved?.lock != lock else { return }
        UserDefaults.standard.set(["id": id, "lock": lock], forKey: key)
    }

    static func forget() { UserDefaults.standard.removeObject(forKey: key) }
}

/// When secure notes lock by themselves, once the app is left. They always do when their
/// list is left, or when one opened from another place is closed.
enum AutoLock: Int, CaseIterable, Identifiable {
    case now = 0, minute = 60, fiveMinutes = 300, quarter = 900, hour = 3600

    static let key = "notation.secure.autoLock"
    /// On the Mac another app is often used beside the note that is open.
    static let initial = isMac ? AutoLock.fiveMinutes : .now
    static var current: AutoLock {
        let d = UserDefaults.standard
        return d.object(forKey: key) == nil ? initial : AutoLock(rawValue: d.integer(forKey: key)) ?? initial
    }

    var id: Int { rawValue }
    var name: String {
        switch self {
        case .now: return loc("Immediately")
        case .minute: return loc("After 1 minute")
        case .fiveMinutes: return loc("After 5 minutes")
        case .quarter: return loc("After 15 minutes")
        case .hour: return loc("After 1 hour")
        }
    }
}
