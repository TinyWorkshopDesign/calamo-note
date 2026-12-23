import SwiftUI

/// What assistants may do: nothing, until it is turned on here.
struct AssistantSettingsView: View {
    @EnvironmentObject private var store: NotebookStore
    @AppStorage(Assistant.siriKey) private var allowsSiri = false

    var body: some View {
        Form {
            Section {
                Toggle("Siri, Spotlight and Shortcuts", isOn: $allowsSiri)
            } footer: {
                Text("They find your notebooks by title and by what is in them, and can make new ones or add text. The system keeps an index on this device.").appFont(.footnote)
            }
            #if targetEnvironment(macCatalyst)
            ServerSection()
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
    @AppStorage(Assistant.serverKey) private var isOn = false
    @State private var copied: String?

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
                    switch server.state {
                    case .off, .starting: Text("Starting…")
                    case .on: Label("Ready", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
                    case .failed(let why): Text(why).foregroundStyle(.red)
                    }
                }
                LabeledContent("Address") { Text(AssistantServer.address).textSelection(.enabled) }
                copyButton("Copy Configuration", configuration)
                copyButton("Copy Command for Claude Code", command)
                Button("New Key") { server.renewKey() }
            }
        } footer: {
            Text("Programs that speak the Model Context Protocol (MCP) can search and read your notebooks and add to them, while Notation is open. "
                 + "Only those on this Mac to which you give the key, that is in the configuration. An AI that runs on the internet receives what it reads; one that runs on this Mac does not send it anywhere. "
                 + "A new key shuts out those that have the old one.")
                .appFont(.footnote)
        }
        .onChange(of: isOn) { server.update() }
    }

    private func copyButton(_ title: String, _ text: String) -> some View {
        Button(copied == title ? "Copied" : title) {
            UIPasteboard.general.string = text
            copied = title
        }
    }
}
#endif
