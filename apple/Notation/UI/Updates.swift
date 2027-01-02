import SwiftUI

/// A published release newer than this build.
struct AppRelease: Equatable, Sendable {
    let tag: String
    let version: String
    let url: URL
}

/// Checks GitHub Releases for a newer version, at most once a day unless asked.
@MainActor
final class UpdateChecker: ObservableObject {
    static let shared = UpdateChecker()

    static let automaticKey = "notation.updates.automatic"
    static let lastCheckedKey = "notation.updates.lastChecked"
    static let dismissedKey = "notation.updates.dismissed"
    nonisolated static let checkInterval: TimeInterval = 24 * 60 * 60
    nonisolated static let releasesAPI = URL(string: "https://api.github.com/repos/TinyWorkshopDesign/calamo-note/releases/latest")!
    nonisolated static let releasesPrefix = "https://github.com/TinyWorkshopDesign/calamo-note/releases/"
    private nonisolated static let maxResponseBytes = 256 * 1024

    static var currentVersion: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0"
    }

    @Published private(set) var available: AppRelease?
    @Published private(set) var isChecking = false
    @Published private(set) var error: String?
    @Published private(set) var lastChecked: Date?
    @Published var checksAutomatically: Bool {
        didSet { defaults.set(checksAutomatically, forKey: Self.automaticKey) }
    }
    @Published private var dismissedTag: String

    private let defaults: UserDefaults
    private var task: Task<Void, Never>?

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        self.checksAutomatically = defaults.object(forKey: Self.automaticKey) as? Bool ?? true
        let stamp = defaults.double(forKey: Self.lastCheckedKey)
        self.lastChecked = stamp > 0 ? Date(timeIntervalSince1970: stamp) : nil
        self.dismissedTag = defaults.string(forKey: Self.dismissedKey) ?? ""
    }

    /// Shown in the library until dismissed for this version.
    var bannerAvailable: AppRelease? {
        guard let available, available.tag != dismissedTag else { return nil }
        return available
    }

    func dismissBanner() {
        guard let tag = available?.tag else { return }
        dismissedTag = tag
        defaults.set(tag, forKey: Self.dismissedKey)
    }

    /// Checks on launch or when coming back, at most once a day. Skips test runs.
    func checkIfNeeded(now: Date = Date()) {
        guard !isService, testLibraryName == nil else { return }
        guard ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil else { return }
        guard checksAutomatically else { return }
        if let lastChecked, now.timeIntervalSince(lastChecked) < Self.checkInterval { return }
        check(manual: false)
    }

    /// Looks for a newer release now. Automatic checks stay quiet if offline.
    func check(manual: Bool) {
        guard !isChecking else { return }
        isChecking = true
        if manual { error = nil }
        let current = Self.currentVersion
        task?.cancel()
        task = Task { [weak self] in
            let outcome = await Self.fetchLatest(current: current)
            guard let self, !Task.isCancelled else { return }
            self.isChecking = false
            switch outcome {
            case .success(let release):
                let now = Date()
                self.lastChecked = now
                self.defaults.set(now.timeIntervalSince1970, forKey: Self.lastCheckedKey)
                self.available = release
                self.error = nil
            case .failure:
                if manual {
                    self.error = loc("Could not check for updates.")
                }
            }
        }
    }

    private nonisolated static func fetchLatest(current: String) async -> Result<AppRelease?, Error> {
        var request = URLRequest(url: releasesAPI, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 10)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("CalamoNote/\(current)", forHTTPHeaderField: "User-Agent")
        do {
            let (data, response) = try await URLSession.shared.data(for: request)
            guard let http = response as? HTTPURLResponse, http.statusCode == 200, data.count <= maxResponseBytes else {
                return .failure(URLError(.badServerResponse))
            }
            return .success(try parseRelease(data, current: current))
        } catch {
            return .failure(error)
        }
    }

    /// Parses a GitHub release payload; returns nil when up to date or not a stable release.
    nonisolated static func parseRelease(_ data: Data, current: String) throws -> AppRelease? {
        struct Payload: Decodable {
            let tag_name: String
            let html_url: String?
            let draft: Bool?
            let prerelease: Bool?
        }
        let payload = try JSONDecoder().decode(Payload.self, from: data)
        guard payload.draft != true, payload.prerelease != true else { return nil }
        guard let candidate = parseTag(payload.tag_name) else { return nil }
        guard isNewer(candidate.components, than: parseVersion(current)) else { return nil }
        let url = validatedURL(payload.html_url, tag: payload.tag_name)
        return AppRelease(tag: payload.tag_name, version: candidate.version, url: url)
    }

    /// Accepts tags of the form `v1.2` or `v1.2.3`, each part up to 6 digits.
    nonisolated static func parseTag(_ tag: String) -> (version: String, components: [Int])? {
        guard tag.hasPrefix("v") else { return nil }
        let version = String(tag.dropFirst())
        let parts = version.split(separator: ".", omittingEmptySubsequences: false)
        guard (2...3).contains(parts.count) else { return nil }
        var numbers: [Int] = []
        for part in parts {
            guard (1...6).contains(part.count), part.allSatisfy(\.isASCII), part.allSatisfy(\.isNumber),
                  let n = Int(part) else { return nil }
            numbers.append(n)
        }
        return (version, numbers)
    }

    nonisolated static func parseVersion(_ version: String) -> [Int] {
        let stripped = version.hasPrefix("v") ? String(version.dropFirst()) : version
        return stripped.split(separator: ".").prefix(3).map { Int($0) ?? 0 }
    }

    nonisolated static func isNewer(_ a: [Int], than b: [Int]) -> Bool {
        for i in 0..<3 {
            let av = i < a.count ? a[i] : 0
            let bv = i < b.count ? b[i] : 0
            if av != bv { return av > bv }
        }
        return false
    }

    nonisolated static func validatedURL(_ raw: String?, tag: String) -> URL {
        if let raw, raw.hasPrefix(releasesPrefix), let url = URL(string: raw) {
            return url
        }
        return URL(string: "\(releasesPrefix)tag/\(tag)")!
    }
}

/// Settings screen for automatic and manual update checks.
struct UpdateSettingsView: View {
    @ObservedObject private var updates = UpdateChecker.shared
    @Environment(\.openURL) private var openURL

    var body: some View {
        ThemedForm {
            Section {
                LabeledContent("Current Version") {
                    Text(UpdateChecker.currentVersion)
                }
                LabeledContent("Status") {
                    if updates.isChecking {
                        HStack(spacing: 8) {
                            ProgressView()
                            Text("Checking…")
                        }
                    } else if let available = updates.available {
                        Text("Version \(available.version) is available")
                            .foregroundStyle(.tint)
                    } else if let error = updates.error {
                        Text(error)
                            .foregroundStyle(.red)
                    } else if updates.lastChecked != nil {
                        HStack(spacing: 6) {
                            Image(systemName: "checkmark.circle.fill")
                            Text("Up to date")
                        }
                        .foregroundStyle(.green)
                    } else {
                        Text("—").foregroundStyle(.secondary)
                    }
                }
                if let last = updates.lastChecked {
                    LabeledContent("Last Checked") {
                        Text(last.formatted(date: .abbreviated, time: .shortened))
                    }
                }
                if let available = updates.available {
                    Button("View Release") { openURL(available.url) }
                }
                Button("Check Now") { updates.check(manual: true) }
                    .disabled(updates.isChecking)
            }
            Section {
                Toggle("Check Automatically", isOn: $updates.checksAutomatically)
            } footer: {
                Text("Checks GitHub once a day for a newer version. Only the version check uses the network; your notebooks stay on your devices.")
                    .appFont(.footnote)
            }
        }
        .navigationTitle("Updates")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// Discreet banner shown in the library when a newer release is available.
struct UpdateBanner: View {
    var release: AppRelease
    var dismiss: () -> Void
    @Environment(\.openURL) private var openURL

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "arrow.down.circle.fill")
                .font(.title3)
                .foregroundStyle(.tint)
            Text("Version \(release.version) is available")
                .appFont(.subheadline, weight: .medium)
                .foregroundStyle(.theme(\.ink))
                .lineLimit(2)
            Spacer(minLength: 8)
            Button("View Release") { openURL(release.url) }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            Button(action: dismiss) {
                Image(systemName: "xmark")
                    .font(.footnote.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 28, height: 28)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(.theme(\.card), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
}
