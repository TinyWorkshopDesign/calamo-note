import Foundation

// `--check`, for scripts/install-mac.sh: that the system lets this build start and use the
// keychain. No notebook is looked at.
if CommandLine.arguments.contains("--check") {
    let works = ServiceSecret.works()
    print(works ? "NotationSearch \(Bundle.main.infoDictionary?["CFBundleShortVersionString"] ?? "?") can start." : "NotationSearch can not use the keychain.")
    exit(works ? 0 : 1)
}
ServiceProgram.run()
