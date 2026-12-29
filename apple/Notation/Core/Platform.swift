import Foundation
#if os(iOS)
import UIKit
#endif

/// Whether this is the Mac app, or its service.
let isMac: Bool = {
    #if targetEnvironment(macCatalyst) || os(macOS)
    true
    #else
    false
    #endif
}()

/// Whether this is the service of the Mac app, that has no windows (`SearchService`).
let isService: Bool = {
    #if os(macOS)
    true
    #else
    false
    #endif
}()

/// Whether this is an iPhone. For what depends on the device, such as fingers that write;
/// what depends on the room asks the size of the window: an iPhone Duo has two.
let isPhone: Bool = {
    #if os(iOS) && !targetEnvironment(macCatalyst)
    #if DEBUG
    // `-testSize` shows the sizes of an iPhone on the simulator of an iPad.
    if UserDefaults.standard.string(forKey: "testSize") != nil { return true }
    #endif
    return UIDevice.current.userInterfaceIdiom == .phone
    #else
    return false
    #endif
}()

/// The app and search service use the same test namespace for files, preferences and keys.
let testLibraryName: String? = {
    #if DEBUG
    guard let name = UserDefaults.standard.string(forKey: "testLibrary") else { return nil }
    // Never run test actions against the real library after a malformed argument.
    guard !name.isEmpty, name.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }) else {
        return UUID().uuidString
    }
    return name
    #else
    return nil
    #endif
}()
