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
    // `-testSize` shows the sizes of an iPhone on the simulator of an iPad.
    UIDevice.current.userInterfaceIdiom == .phone || UserDefaults.standard.string(forKey: "testSize") != nil
    #else
    false
    #endif
}()
