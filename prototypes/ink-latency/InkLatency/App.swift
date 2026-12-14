import SwiftUI

@main
struct InkLatencyApp: App {
    var body: some Scene {
        WindowGroup { ContentView() }
    }
}

enum InkMode: String, CaseIterable, Identifiable {
    case native = "Native (Metal)"
    case web = "Web (WKWebView)"
    var id: String { rawValue }
}

struct ContentView: View {
    // Launch arguments can preset these, e.g. `-mode web -probe YES -unlock120 YES`.
    @State private var mode: InkMode = UserDefaults.standard.string(forKey: "mode") == "web" ? .web : .native
    @State private var probe = UserDefaults.standard.bool(forKey: "probe")
    @State private var unlock120 = UserDefaults.standard.bool(forKey: "unlock120")
    @State private var clearToken = 0

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 16) {
                Picker("Mode", selection: $mode) {
                    ForEach(InkMode.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 360)
                Toggle("Latency probe", isOn: $probe).fixedSize()
                if mode == .web {
                    Toggle("Web 120 Hz (private API)", isOn: $unlock120).fixedSize()
                }
                Spacer()
                Button("Clear") { clearToken += 1 }
                    .buttonStyle(.borderedProminent)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            .background(.bar)
            Divider()
            Group {
                switch mode {
                case .native:
                    NativeInkView(probe: probe, clearToken: clearToken)
                case .web:
                    WebInkView(probe: probe, clearToken: clearToken, unlock120: unlock120)
                        .id(unlock120) // the preference only applies to a new web view
                }
            }
            .ignoresSafeArea(edges: .bottom)
        }
        .background(Color.white)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        .defersSystemGestures(on: .all)
    }
}
