import Foundation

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
