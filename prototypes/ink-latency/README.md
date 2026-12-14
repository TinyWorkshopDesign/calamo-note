# Ink Latency (prototype)

Throwaway iPad app to decide the app stack: the same stroke model drawn with
native Metal and in a WKWebView canvas (what a Tauri app on iOS would use), so the
difference can be felt with an Apple Pencil on a real iPad.

## Build and run

Requirements: Xcode (tested with Xcode 27 beta, iPadOS 27 SDK) and `xcodegen`
if `project.yml` changes (the generated `InkLatency.xcodeproj` is committed).
The Metal shader is compiled at runtime from source, so Xcode's optional Metal
toolchain download is not needed.

Simulator:

```sh
cd prototypes/ink-latency
xcodebuild -project InkLatency.xcodeproj -scheme InkLatency \
  -destination 'platform=iOS Simulator,name=iPad Pro 11-inch (M5)' \
  -derivedDataPath ~/Library/Developer/Xcode/DerivedData/notation build
```

In the simulator, mouse/finger touches draw (there is no Pencil); on a device
only the Pencil draws.

iPad (the development team is not committed; pass yours):

```sh
xcodebuild -project InkLatency.xcodeproj -scheme InkLatency \
  -destination 'platform=iOS,name=iPad' \
  -derivedDataPath ~/Library/Developer/Xcode/DerivedData/notation \
  DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates build
xcrun devicectl device install app --device <device id> \
  ~/Library/Developer/Xcode/DerivedData/notation/Build/Products/Debug-iphoneos/InkLatency.app
```

Or open `InkLatency.xcodeproj` in Xcode, pick a team under Signing &
Capabilities, select the iPad and press Run. With a personal team, the first
launch may need Settings → General → VPN & Device Management → trust the
developer certificate. Personal-team builds expire after 7 days.

Launch arguments (also usable from Xcode's scheme editor):

| Argument | Effect |
| --- | --- |
| `-mode web` | start in web mode |
| `-probe YES` | start with the latency probe on |
| `-unlock120 YES` | start with the web 120 Hz unlock on |
| `-selftest YES` | draw three synthetic strokes (pressure ramp; the third also tilts) through each mode's real input path |

Both modes print one `[stats] ...` line per second to the console
(`xcrun devicectl device process launch --console ...`).

## What each mode does

Top bar: mode picker, **Latency probe** toggle, **Web 120 Hz (private API)**
toggle (web mode only), **Clear**. The HUD at the top right shows rates per second.

Shared stroke model (`StrokeModel.swift`, mirrored in `Web/ink.html`):

- width = 2.4 pt × (0.25 + 1.5·√pressure) × (1 + 1.2·(1 − altitude/90°));
  pressure is normalized force (0…1), tilting the Pencil widens the line.
- Exponential smoothing on position (k = 0.55) and width (k = 0.35); each
  input sample commits one round-capped segment.
- Temporary tail, redrawn on every event: last smoothed point → last raw point →
  predicted points (unsmoothed). This hides the smoothing lag and shows prediction.

**Native (Metal):** `UIView` backed by `CAMetalLayer`. Uses
`coalescedTouches(for:)` and `predictedTouches(for:)`, `preciseLocation`, `force`,
`altitudeAngle`. Pencil only (`touch.type == .pencil`); fingers do nothing.
Committed segments are rendered once into an offscreen texture; every frame
blits it to the drawable and draws the tail on top. Segments are instanced quads
with a distance-field fragment shader (tapered capsule, 1 px antialiasing).
It renders right in the touch handler; a `CADisplayLink` with
`preferredFrameRateRange` 80–120 (preferred 120) catches up when no drawable was
free and drives the stats. HUD: presented frames (from presented handlers),
renders, vsync ticks, touch events, coalesced samples, predicted count, pressure,
altitude.

**Web (WKWebView):** bundled `Web/ink.html`, loaded with `loadFileURL`. Two
stacked `<canvas>` elements with 2D contexts created with
`{desynchronized: true}`: committed ink on one, tail and probe on the other
(cleared by dirty rectangle). PointerEvents with `getCoalescedEvents()` and
`getPredictedEvents()`, `pressure`, `altitudeAngle` (fallback from
`tiltX/tiltY`). Pen only (`pointerType === "pen"`). `touch-action: none`,
scrolling, zoom, selection and callouts disabled. Nothing crosses the native
bridge while drawing; the page posts its stats line once per second only for the
console. HUD: rAF frames, pointer events, coalesced samples, predicted count,
pressure, altitude and feature detection (desynchronized, coalesced, predicted,
altitudeAngle, pointerrawupdate).

**Web 120 Hz (private API):** WebKit caps page rendering updates (rAF) near
60 fps by default. The toggle recreates the web view after turning off the
`PreferPageRenderingUpdatesNear60FPSEnabled` feature through private
`WKPreferences` API (`_features`, `_setEnabled:forFeature:`). A Tauri app could do
the same, but that is private API (App Store risk).

**Latency probe:** the tail turns blue, a red dot marks the last real input
sample and a green dot the last predicted sample; a disc at the top left flips
black/grey on every rendered frame. Film the Pencil tip with a 240 fps
slow-motion video, then measure the distance from the tip to the red dot (true
latency) and to the end of the blue tail (perceived latency), and count frames
with the flipping disc. In native mode the probe also makes it render every frame.

## Known limits

- Simulator: there's no presented-time callback in the simulator SDK, so
  "presented" there counts committed frames; the simulator shows 60 Hz.
- Rotation or resize clears the native canvas (offscreen texture recreated).
- Web segments use the mean width per segment (canvas lines cannot taper);
  native tapers inside each segment. With 240 Hz input the difference is not
  visible.
- `touchesEstimatedPropertiesUpdated` is ignored (the first samples of a stroke
  can have a slightly low force).
- Feature detection only shows that an API exists. Whether WebKit really returns
  coalesced and predicted pen samples, and whether `desynchronized` changes
  anything, is visible in the HUD while drawing (samples/s vs events/s,
  predicted count).
