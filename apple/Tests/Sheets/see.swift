// What is really on the screen, seen from outside the app: a sheet can have all of its views and
// still be shown empty.
//   see window <pid>            number of the largest window of a program of the Mac
//   see size <pid> <w> <h>      give that window another size (needs the permission for accessibility)
//   see text <image> <words>…   fails, and says which, if some of the words can not be read
import AppKit
import Vision

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

let arguments = CommandLine.arguments
guard arguments.count > 2 else { fail("see window|size|text …") }

switch arguments[1] {
case "window":
    let windows = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
    func area(_ window: [String: Any]) -> Double {
        let bounds = window[kCGWindowBounds as String] as? [String: Double] ?? [:]
        return (bounds["Width"] ?? 0) * (bounds["Height"] ?? 0)
    }
    let own = windows.filter {
        ($0[kCGWindowOwnerPID as String] as? Int32) == Int32(arguments[2]) && ($0[kCGWindowLayer as String] as? Int) == 0
            && ($0[kCGWindowIsOnscreen as String] as? Bool) == true
    }
    guard let window = own.max(by: { area($0) < area($1) }), let number = window[kCGWindowNumber as String] as? Int else {
        fail("no window")
    }
    print(number)

case "size":
    guard arguments.count == 5, let pid = Int32(arguments[2]), let width = Double(arguments[3]), let height = Double(arguments[4]) else {
        fail("see size <pid> <w> <h>")
    }
    guard AXIsProcessTrusted() else { fail("no permission for accessibility") }
    var windows: CFTypeRef?
    AXUIElementCopyAttributeValue(AXUIElementCreateApplication(pid), kAXWindowsAttribute as CFString, &windows)
    guard let window = (windows as? [AXUIElement])?.first else { fail("no window") }
    var size = CGSize(width: width, height: height)
    AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
    var now: CFTypeRef?
    AXUIElementCopyAttributeValue(window, kAXSizeAttribute as CFString, &now)
    if let now { AXValueGetValue(now as! AXValue, .cgSize, &size) }
    print("\(Int(size.width))x\(Int(size.height))")

case "text":
    guard let image = NSImage(contentsOfFile: arguments[2])?.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
        fail("no image \(arguments[2])")
    }
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = false
    request.recognitionLanguages = ["en-US"]
    do { try VNImageRequestHandler(cgImage: image).perform([request]) } catch { fail("\(error)") }
    let lines = (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }
    let missing = arguments.dropFirst(3).filter { word in !lines.contains { $0.localizedCaseInsensitiveContains(word) } }
    if !missing.isEmpty { fail("not shown: \(missing.joined(separator: ", ")). Read: \(lines.joined(separator: " | "))") }

default: fail("see window|size|text …")
}
