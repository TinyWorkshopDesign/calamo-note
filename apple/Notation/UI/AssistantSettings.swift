import SwiftUI

/// What assistants may do: nothing, until it is turned on here.
struct AssistantSettingsView: View {
    @EnvironmentObject private var store: NotebookStore
    @AppStorage(Assistant.siriKey) private var allowsSiri = false

    var body: some View {
        ThemedForm {
            Section {
                Toggle("Siri, Spotlight and Shortcuts", isOn: $allowsSiri)
            } footer: {
                Text("They find your notebooks by title and by what is in them, and can make new ones or add text. The system keeps an index on this device.").appFont(.footnote)
            }
            #if targetEnvironment(macCatalyst)
            ServerSection()
            ServiceSection()
            #endif
            Section {} footer: {
                Text("Assistants can not change or delete what you wrote. Secure notes are never shown to them, not even while unlocked.").appFont(.footnote)
            }
        }
        .navigationTitle("Assistants")
        .barTitleFont()
        .navigationBarTitleDisplayMode(.inline)
        .onChange(of: allowsSiri) { SpotlightIndex.shared.update(store.notebooks) }
    }
}

#if targetEnvironment(macCatalyst)
private struct ServerSection: View {
    @ObservedObject private var server = AssistantServer.shared
    @ObservedObject private var service = SearchService.shared
    @AppStorage(Assistant.serverKey) private var isOn = false
    @State private var copied: String?

    /// Of the service, when that is who answers.
    private var state: AssistantServer.State {
        guard service.isOn else { return server.state }
        switch service.report?.server ?? "" {
        case "": return .starting
        case "on": return .on
        case let why: return .failed(why)
        }
    }

    private var configuration: String {
        """
        {
          "mcpServers": {
            "notation": {
              "type": "http",
              "url": "\(AssistantServer.address)",
              "headers": { "Authorization": "Bearer \(server.key)" }
            }
          }
        }
        """
    }

    private var command: String { "claude mcp add --transport http notation \(AssistantServer.address) --header \"Authorization: Bearer \(server.key)\"" }

    var body: some View {
        Section {
            Toggle("AI Apps on This Mac", isOn: $isOn)
            if isOn {
                LabeledContent("Status") {
                    switch state {
                    case .off, .starting: Text("Starting…")
                    case .on: Ready()
                    case .failed(let why): Text(why).foregroundStyle(.red)
                    }
                }
                LabeledContent("Address") { Text(AssistantServer.address).textSelection(.enabled) }
                copyButton(loc("Copy Configuration"), configuration)
                copyButton(loc("Copy Command for Claude Code"), command)
                Button("New Key") { server.renewKey() }
            }
        } footer: {
            Text("""
                Programs that speak the Model Context Protocol (MCP) can search and read your notebooks and add to them, while Calamo Note is open or its service is on. \
                Only those on this Mac to which you give the key, that is in the configuration. An AI that runs on the internet receives what it reads; one that runs on this Mac does not send it anywhere. \
                A new key shuts out those that have the old one.
                """)
                .appFont(.footnote)
        }
        .onChange(of: isOn) { server.update() }
    }

    private func copyButton(_ title: String, _ text: String) -> some View {
        Button(copied == title ? loc("Copied") : title) {
            UIPasteboard.general.setItems([["public.utf8-plain-text": text]],
                                          options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(120)])
            copied = title
        }
    }
}

/// The service that keeps search ready.
private struct ServiceSection: View {
    @ObservedObject private var service = SearchService.shared

    var body: some View {
        Section {
            Toggle("Always Ready", isOn: Binding(get: { service.isOn }, set: { service.set($0) }))
            if service.needsApproval {
                Text("The Mac asks you to allow it: turn on Calamo Note in Login Items.")
                Button("Open System Settings") { service.openSystemSettings() }
            } else if service.isOn {
                LabeledContent("Status") {
                    if let report = service.report {
                        if report.reading > 0 {
                            Text(report.reading == 1 ? "Reading a notebook…" : "Reading \(report.reading) notebooks…")
                        } else {
                            Ready()
                        }
                    } else {
                        Text("Starting…")
                    }
                }
            }
            if let error = service.error { Text(error).foregroundStyle(.red) }
        } header: {
            Text("Search").appFont(.subheadline)
        } footer: {
            Text("A small service with no window starts with the Mac. It reads new handwriting and scans as they come from your other devices, so that they are found at once, and answers AI apps also while Calamo Note is closed. It also keeps your notebooks the same in the second folder, if you chose one. What it reads is kept in the notebooks, so that also computers that can not read handwriting find it. Secure notes stay out of it.")
                .appFont(.footnote)
        }
        // It can be allowed or turned off in the settings of the system meanwhile.
        .onReceive(NotificationCenter.default.publisher(for: Notification.Name("NSApplicationDidBecomeActiveNotification"))) { _ in service.look() }
        .onAppear { service.look() }
    }
}

private struct Ready: View {
    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "checkmark.circle.fill")
            Text("Ready")
        }
        .foregroundStyle(.green)
    }
}
#endif
