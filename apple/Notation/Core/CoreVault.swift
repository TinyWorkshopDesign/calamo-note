import Foundation
import NotationCoreFFI

/// Secure notebooks in the core: encrypted packages, that open while their vault is
/// unlocked (docs/file-format.md). Safe from any thread.
extension Core {
    /// What can be read of any package, also while locked.
    struct PackageID: Decodable {
        var id: String
        /// nil: it is not a secure notebook.
        var vault: String?
        /// Of several of a vault, the greatest has the latest password.
        var revision: UInt64
    }

    static func identify(_ package: URL) -> PackageID? {
        guard let json = takeString(nt_package_json(package.path)) else { return nil }
        return try? JSONDecoder().decode(PackageID.self, from: Data(json.utf8))
    }

    /// Throws if it can not be told, as while a sync service replaces the lock: a secure
    /// notebook must never be taken for one in clear.
    static func isSecure(_ package: URL) throws -> Bool {
        guard let identity = identify(package) else { throw CoreError(message: loc("It is not a readable notebook.")) }
        return identity.vault != nil
    }

    /// The same password is typed with different characters on different systems.
    private static func normal(_ password: String) -> String { password.precomposedStringWithCanonicalMapping }

    private static func string(_ p: UnsafeMutablePointer<CChar>?) throws -> String {
        guard let s = takeString(p) else { throw CoreError.last() }
        return s
    }

    private static func check(_ done: Bool) throws { if !done { throw CoreError.last() } }

    /// Slow on purpose, as is unlocking: call off the main thread.
    static func createVault(password: String) throws -> String { try string(nt_vault_create(normal(password))) }

    /// Unlocks every notebook of the vault of this one.
    static func unlock(_ package: URL, password: String) throws -> String { try string(nt_vault_unlock(package.path, normal(password))) }

    static func secret(ofVault id: String) throws -> String { try string(nt_vault_secret(id)) }
    static func unlock(secret: String) throws -> String { try string(nt_vault_restore(secret)) }

    /// The lock of a vault, that opens with the password only. With it notebooks are made
    /// secure while the vault is locked.
    static func lock(ofVault id: String) throws -> String { try string(nt_vault_lock_json(id)) }
    static func unlock(lock: String, password: String) throws -> String { try string(nt_vault_unlock_json(lock, normal(password))) }

    /// Not with one kept by an older version, until the vault is unlocked again.
    static func canProtect(lock: String) -> Bool { nt_vault_can_protect(lock) }

    static var unlockedVaults: Set<String> {
        (takeString(nt_vaults_unlocked_json())?.data(using: .utf8)).flatMap { try? JSONDecoder().decode(Set<String>.self, from: $0) } ?? []
    }

    static func lockVaults() { nt_vaults_lock() }

    static func isPassword(_ password: String, ofVault id: String) -> Bool { nt_vault_is_password(id, normal(password)) == 1 }
    static func changePassword(ofVault id: String, to password: String) throws { try check(nt_vault_change_password(id, normal(password))) }
    static func isLockOld(_ package: URL) -> Bool { nt_package_is_lock_old(package.path) }
    static func updateLock(_ package: URL) throws { try check(nt_package_update_lock(package.path)) }

    /// Makes a copy with another id, secure in a vault or (nil) not secure, and compares it.
    static func convert(_ package: URL, into: URL, id: String, vault: String?) throws {
        try check(nt_package_convert(package.path, into.path, id, vault))
    }

    /// Makes a secure copy with the lock of a vault, that can be locked.
    static func protect(_ package: URL, into: URL, id: String, lock: String) throws {
        try check(nt_package_protect_locked(package.path, into.path, id, lock))
    }

    /// A document of a package, in clear; nil if it can not be read.
    static func document(_ path: String, in package: URL) -> Data? {
        guard let p = nt_asset_read(package.path, path) else { return nil }
        // Kept by the core as long as it is used, then erased.
        guard let bytes = p.pointee.data, p.pointee.count > 0 else {
            nt_bytes_free(p)
            return Data()
        }
        return Data(bytesNoCopy: UnsafeMutableRawPointer(mutating: bytes), count: p.pointee.count, deallocator: .custom { _, _ in nt_bytes_free(p) })
    }

    static func addDocument(_ source: URL, as path: String, to package: URL) throws {
        try check(nt_asset_add(package.path, path, source.path))
    }
}

extension CoreNotebook {
    /// A secure notebook, if `vault` is given: it has to be unlocked.
    static func create(at url: URL, device: String, id: String, title: String, template: PageTemplate, vault: String?) throws -> CoreNotebook {
        guard let vault else { return try create(at: url, device: device, id: id, title: title, template: template) }
        guard let p = nt_notebook_create_secure(vault, url.path, device, id, title, template.index) else { throw CoreError.last() }
        return CoreNotebook(p)
    }
}
