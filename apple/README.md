# Calamo Note for iPad, iPhone and Mac

SwiftUI app with a Metal canvas. All ink logic (smoothing, width curve,
tessellation, eraser, undo/redo, file format) is in the Rust core (`core/`);
the app forwards Pencil samples to it and draws the triangle meshes it returns.

## Layout

| Path | Role |
| --- | --- |
| `Notation/Core/CoreNotebook.swift` | Swift wrapper over the C ABI (`core/notation-ffi/include/notation_core.h`, imported as module `NotationCoreFFI`) |
| `Notation/Storage/NotebookStore.swift` | notebooks folder (the chosen one, iCloud Drive container or local Documents), list, create, rename, delete |
| `Notation/Storage/LibraryFolder.swift`, `Notation/UI/LibraryLocationView.swift` | the folder chosen for the notebooks: access, moving notebooks there, changes made by a sync service |
| `Notation/Storage/LibraryCopy.swift` | on the Mac, a second folder kept the same as the library, for devices on another sync service (rules in `core/notation-core/src/bridge.rs`) |
| `Notation/Storage/FileDrop.swift` | PDFs and notebooks dragged from other apps, or given to open |
| `Notation/Storage/NotebookSession.swift` | open notebook: file presenter, coordinated writes of this device's log, merge of other devices' logs |
| `Notation/Storage/PdfAssets.swift` | imported PDFs: copy into the package, page sizes, drawing |
| `Notation/Storage/DocumentSearch.swift` | text search in imported documents, handwriting and text boxes |
| `Notation/Storage/ScanDocument.swift`, `Notation/UI/DocumentCamera.swift` | document camera, photos to PDF |
| `Notation/Storage/LibrarySearch.swift`, `Notation/UI/LibraryResults.swift` | search of the whole library: titles and contents |
| `Notation/UI/AppCommands.swift` | menu bar and keyboard shortcuts |
| `Notation/UI/MacWindow.swift` | the window of the Mac: the app stays when it is closed, and there is only one |
| `Notation/UI/TextFormatMenu.swift`, `Notation/Canvas/TextFormatting.swift` | formatting of text: menus and options, and the changes themselves |
| `Notation/UI/PointerDevice.swift` | whether a mouse is connected |
| `Notation/Storage/Handwriting.swift` | on-device text recognition of handwriting, its cache and search |
| `Notation/Core/CoreVault.swift`, `Notation/Storage/SecureNotes.swift`, `Notation/UI/SecureNotesView.swift` | secure notes: encryption by the core, keychain, automatic lock, screens |
| `Notation/Assist/`, `Notation/UI/AssistantSettings.swift` | what Siri, Spotlight and AI apps can do, and how they are let in |
| `Notation/Assist/SearchService.swift`, `SearchService/`, `LaunchAgents/` | the service of the Mac that keeps search ready with the app closed |
| `Localization/` | the translations (see Languages) |
| `Notation/Storage/ScanText.swift` | on-device text recognition of scanned pages and its cache |
| `Notation/Canvas/DocumentPages.swift` | textures of imported pages on the canvas: what to rasterize, when, and what to drop |
| `Notation/Canvas/CanvasView.swift` | pages in a `UIScrollView` (fingers pan/pinch), Pencil input (coalesced + predicted touches), eraser, Pencil double tap |
| `Notation/Canvas/OverviewView.swift` | the page above the fold of an iPhone Duo half open like a laptop |
| `Notation/Canvas/TextBoxes.swift`, `Notation/Canvas/TextBoxEditor.swift` | typed text: layout, textures on the canvas, writing |
| `Notation/Canvas/RulerView.swift` | the ruler over the page: moving, turning, marks, edges that ink follows |
| `Notation/UI/NotebookBar.swift` | the bars floating over an open notebook |
| `Notation/Storage/FolderLibrary.swift`, `Notation/UI/FolderViews.swift` | folders of the list: log beside the notebooks, cards, editing |
| `Notation/Canvas/Covers.swift`, `Notation/UI/CoverPicker.swift`, `Notation/UI/CoverZoom.swift` | notebook covers: title over the core's drawing, choice |
| `Notation/Canvas/Renderer.swift` | Metal: `CAMetalLayer`, 4x MSAA, depth test per stroke, shader compiled at runtime |
| `Notation/UI/` | notebook list, bars, tool presets, choice of the app icon |
| `Notation/Canvas/Exporter.swift` | pages as PDF or PNG |
| `QuickLook/` | the extensions that draw icons and previews of notebooks in Finder and Files |
| `Notation/UI/Theme.swift` | the themes and their colors, and the choice of one |
| `Notation/UI/Updates.swift` | in-app update check against GitHub Releases, banner and settings screen |
| `Notation/UI/ToolDock.swift`, `Notation/UI/ToolPicker.swift` | the bar of the tools, that attaches to the four sides; the choice made by holding one |
| `Notation/UI/PagesRail.swift`, `Notation/UI/CoverEditor.swift` | the cover and the pages beside the canvas, and the cover being changed |
| `Notation/UI/LastPages.swift` | the page to go on writing from, and the pictures of pages in the library |
| `Notation/Assets.xcassets` | written by `scripts/sync-apple-art.py` (icon, tools, folders, cover of Leonardo) and `scripts/render-app-icons.swift` (the other icons): do not edit by hand |

## Build

Requirements: Xcode 27.1 or later, Rust with targets `aarch64-apple-ios` and
`aarch64-apple-ios-sim` (`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`),
and `xcodegen` when `project.yml` changes (the generated project is committed).

The Xcode target has a pre-build phase (`scripts/xcode-build-core.sh`) that builds
the Rust core for the current platform into `~/.cache/build/notation`
(`NOTATION_BUILD_DIR`). Nothing is built inside the repo.

Simulator:

```sh
cd apple
xcodebuild -project Notation.xcodeproj -scheme Notation \
  -destination 'platform=iOS Simulator,name=iPad Pro 11-inch (M5)' \
  -derivedDataPath ~/.cache/build/notation/DerivedData build
```

iPad (the team id is not committed):

```sh
xcodebuild -project Notation.xcodeproj -scheme Notation -configuration Release \
  -destination 'platform=iOS,name=iPad' -derivedDataPath ~/.cache/build/notation/DerivedData \
  DEVELOPMENT_TEAM=<TEAM_ID> -allowProvisioningUpdates build
xcrun devicectl device install app --device <device id> \
  ~/.cache/build/notation/DerivedData/Build/Products/Release-iphoneos/Notation.app
```

### On your iPhone or iPad

Without a paid account Apple lets you put an app you build on your own devices. You need a
Mac with Apple silicon, Xcode 27.1 or later, a cable and a free Apple account.

1. Install Rust from <https://rustup.rs>, then what it needs for the iPhone and iPad:

   ```sh
   rustup target add aarch64-apple-ios aarch64-apple-ios-sim
   ```

2. Get the code, and give the app an identifier of your own: that of the project belongs to
   its team, and Apple does not give it to another. Use only letters, digits and points.

   ```sh
   git clone https://github.com/TinyWorkshopDesign/calamo-note.git
   cd calamo-note
   sed -i '' 's/= design\.tinyworkshop\.notation/= com.example.yourname.notation/' apple/Notation.xcodeproj/project.pbxproj
   open apple/Notation.xcodeproj
   ```

3. In Xcode › Settings › Accounts add your Apple account.
4. Choose the project, and in Signing & Capabilities your *Personal Team* for the three
   targets `Notation`, `NotationThumbnails` and `NotationPreview`.
5. Connect the device, trust the Mac, and turn on Settings › Privacy & Security › Developer Mode.
6. Choose the device at the top of the window and press Run. The first build takes some minutes.
7. If the device says that the developer is not trusted, allow it in Settings › General ›
   VPN & Device Management.

With a free account the app stops opening after 7 days: connect the device and press Run
again. The notebooks stay where they are, as long as the app is not deleted. Choose
a folder in iCloud Drive in Settings › Notebooks, and they are safe also then. The app's own
iCloud container needs a paid account; a folder of choice does not.

XCFramework of the core for other uses: `scripts/build-core-apple.sh xcframework`.
Core tests: `cd core && CARGO_TARGET_DIR=~/.cache/build/notation/cargo cargo test`.

## The Pencil on the canvas

The canvas gets the Pencil from a gesture recognizer that never recognizes
(`Canvas/PencilInput.swift`), not from the touches of the view: with the hand on the screen
iPadOS 27.4 at times takes the Pencil away from the view just after it touched, as for a
system gesture, and lines stopped after a few points. The recognizer keeps getting it until it
is lifted. The mouse and fingers that draw still come from the view.

What the Pencil does ends, and is kept, also when the scene becomes inactive, when the
recognizer loses the contact too, and when a contact taken away had begun within 30
points of an edge of the window, where the gestures of the system begin.

`scripts/test-pencil-input.sh` checks this on the simulator of an iPad, with touches that
pass for a Pencil and a recognizer that takes them away as the system does.

## Storage and iCloud

Notebooks are folders `<uuid>.notation` (format: `docs/file-format.md`).
If the app has an iCloud container (`FileManager.url(forUbiquityContainerIdentifier:)`
returns one), they live in its `Documents` folder, visible in iCloud Drive as
"Notation"; otherwise in the app's local Documents (visible in Files under
On My iPad > Calamo Note). The list shows which one is in use.

### A folder of choice

Settings > Notebooks takes any folder instead, for example one in iCloud Drive or
one that another service keeps in sync. No paid team is needed. With the same
folder chosen on each device, all have the same notebooks.

- An empty folder, one with notebooks, or one named "Notation" is used as it is; in
  one with other things a folder "Notation" is made.
- The folder is remembered with a security-scoped bookmark. If it can not be
  reached the list says so and nothing can be made meanwhile: the app does not
  fall back to another place. It comes back by itself.
- Notebooks can be taken along. Each is copied (`nt_package_merge`), joined with the
  same one if it is there, checked, and only then removed from the app's own
  folder. From a chosen folder they are only copied: other devices use it. One
  that can not be joined stays where it was, with the reason.
- Not every service tells the system about its changes, so names and sizes of the
  logs are compared every 5 seconds in the list and every 3 in an open notebook.
- iCloud Drive takes a package for one document and can set a version of it aside;
  these are joined with the notebook when the list is read (`PackageConflicts`).

### The app's own iCloud container

The container needs a paid Apple Developer team (personal teams cannot use iCloud).
To enable it:

1. In the developer portal, Identifiers > `design.tinyworkshop.notation` > enable
   iCloud (with CloudKit support off is fine: only iCloud Documents is used) and
   create/assign the container `iCloud.design.tinyworkshop.notation`. With
   `-allowProvisioningUpdates` Xcode can do this automatically.
2. Build with `CODE_SIGN_ENTITLEMENTS=Notation/Notation-iCloud.entitlements`
   (or set it in `project.yml`).

## Secure notes

Secure notebooks are encrypted by the core (`core/notation-core/src/vault.rs`,
format in `docs/file-format.md`) with a password that works on every system. The
Apple side is only the keychain and the screens:

- They stay in their folders, with a padlock. Title, folder and cover can be read, and
  changed, while they are locked; what is inside can not.
- `NotebookStore.secure` holds those that are unlocked and `locked` the others.
  They are never in `notebooks`, which is what the search of contents, Siri, Spotlight and
  AI apps go through. `listed` has them all, for the screens.
- The password is asked for to open a notebook or to take its protection away, not to
  make it secure: `KnownVault` keeps the lock of the vault with its public key. A device
  that has never been given the password, or not since a version without this, asks once.
- `BiometricKey` keeps the key of the vault in the keychain of the device, behind
  Face ID or Touch ID; it is gone if faces or fingers change. On the Mac this needs a
  build signed by a developer (see below): with an ad-hoc signature only the password is
  offered. Under a closed lid there is no Touch ID.
- They stay unlocked while the list of Secure Notes is shown, also after closing one, to
  look at several. They lock when that list is left, and when one opened from another
  place is closed. Face ID starts by itself only when the place is chosen.
- A password chosen before the notebooks of the other devices have arrived makes a vault
  with none in it. It is not used while others have some: the password of those is asked
  for, and `KnownVault` and the key for Face ID pass to their vault.
- `KnownVault` also serves a password chosen before there are notebooks. Nothing opens
  with it alone.
- `LeavingWatch` locks when the app is left (on the Mac 5 minutes after another app is
  used; both can be changed), and covers what is shown before the system pictures the
  app for its switcher. Screens can not be closed in the background: they are when
  the app is back, still under the cover.
- Nothing of a secure notebook is written elsewhere: recognized text and thumbnails
  stay in memory and are dropped at the lock. Documents are decrypted in memory.
- A package whose manifest or lock can not be read, as while a sync service replaces it, is
  neither secure nor in clear: `Core.isSecure` throws, and nothing is added or read until it
  is back. `scripts/test-unreadable-lock.sh` checks it on the Mac.
- Making a notebook secure makes a new package, compares it, and removes the old one.
  A sync service can keep the old version, in clear, for as long as it lets people
  recover files. Deleted ones go to Recently Deleted, like the others.

## Assistants

Off until turned on in Settings > Assistants. Everything goes through
`Assist/Assistant.swift`, which can search, read, make notebooks and add text at the
end of one, on a new page unless the last has only typed text. It can not change or
delete.

- The second folder of the Mac (`LibraryCopy.swift`) gets them encrypted, and the old one
  in clear is removed from it as soon as the new one is in both (`replaces` in the manifest).
- **Siri, Shortcuts and Spotlight** (`SiriIntents.swift`): intents to search, open,
  read, create and add. Spotlight gets titles, typed text and what was already
  recognized; notebooks deleted or made secure are taken back.
- **AI apps on the Mac** (`AssistantServer.swift`): a server for the Model Context
  Protocol at `http://127.0.0.1:47811/mcp`, while the app is open. It listens to this
  computer only, wants its key as a bearer token, and refuses web pages (`Origin` and
  `Host` are checked). It speaks revision 2026-07-28 and those with the `initialize`
  handshake from 2025-03-26. Tools: `list_notebooks`, `search_notes`,
  `read_notebook`, `view_page`, `create_notebook`, `add_text`.

- **Always ready** (`SearchService.swift`): on the Mac, a launch agent that runs
  `NotationSearch`, a program without windows inside the app, in
  `Contents/Helpers/NotationSearch.bundle`. It reads new handwriting and scans
  20 seconds after they stop changing, one page at a time, not while the Mac is hot or
  saves its battery; looks for changes every 30 seconds and before each answer; keeps the
  second folder the same as the library, looking every 5 seconds (`LibraryCopy.swift`); leaves
  what it read in the notebooks, for computers that can not recognize text (`SharedReading`,
  `recognized/` in `docs/file-format.md`); and has the server in place of the app. In the logs of the notebooks it is a device of its own
  (`notation.serviceID`), so the app and it never write to the same file. It does not
  tidy the library, and never opens secure notebooks. Texts leave its memory after a
  minute. The app and it tell each other of changes with Darwin notifications.
  It is made of the files of the app, but as a program of the Mac, without UIKit
  (`SearchService/UIKitNames.swift` has the few names that are missing). It was the app
  itself once, and stopped after the first pages: a program with UIKit is an app for the
  system, that suspends it when a framework gives back the time it asked for to work,
  as text recognition does. Tests did not show it, because a program started by hand or
  with `launchctl` is not treated so before it asks. `NotationSearch` has the identifier
  of the app, and with it its folder and preferences, and a copy of the texts; when the app
  finds a service of another build, it registers it again. Only its Info.plist sets
  `LSBackgroundOnly`. Without it, macOS can give the service a second Dock icon
  when it starts processing text.

  The signed app and helper share the data protection keychain. Use
  `NOTATION_MAC_ENTITLEMENTS=Notation-Mac-Signed`, then `scripts/sign-mac-service.sh <app>`:
  the keychain is only for a bundle with a provisioning profile, and the script gives the
  service the one of the app. In 1.1 the service was a bare program beside the app, that can not
  have a profile: the signature was valid and macOS did not let it start. So the script also
  starts it with `--check`, that tries the keychain, looks at no notebook and ends. It is not
  an `.app`, or the system would know two with the same identifier. The app migrates
  the legacy bearer token after a successful keychain write. Without keychain
  access the server stays off. Use an isolated Debug test library for unsigned
  tests. Darwin notifications only wake the receiver. A changed revision in
  the shared keychain authorizes the command and is consumed once per process.

  To try it, start the Debug service as a child of something else, with a library and a port of its own:
  `sh -c '…/Notation.app/Contents/Helpers/NotationSearch.bundle/Contents/MacOS/NotationSearch -testLibrary t -testPort 47899
  -notation.assist.server YES -notation.assist.key k; true'`, and give it a scan with Arabic
  text, which is what makes the system look at it. After searching, check
  `lsappinfo list` for the two executable paths. `NotationSearch` should stay
  `BackgroundOnly` while the app quits and reopens. Only `Notation` should be
  `Foreground` while open.

### The window of the Mac

The red button closes the window and the app stays in the Dock; a click there makes the
window again, and only Quit ends the app. Mac Catalyst ends an app that declares one scene
when its window is closed, so on the Mac, and only there, `NOTATION_KEEPS_RUNNING` declares
that there can be more. `MacWindow` still keeps it to one: two could open the same notebook
and write to the same log. With the window the open notebook is saved and closed and the
secure notes are locked; a notebook that can not be saved is kept for the next window.

With more scenes declared, the system also gives a scene to each sheet and popover, and to the
search field of the toolbar. `MacWindow` leaves those alone, and looks only at scenes with the
role of a window of the app: when it closed them too, the settings opened empty.
`scripts/test-sheets.sh mac` and `scripts/test-sheets.sh <simulator id>` read the settings and the
sheet for a new notebook from a picture of the window, in Debug builds.

### A signed build for the Mac

Touch ID needs the keychain, and that a signature; the service should have one too:

```sh
xcodebuild -project Notation.xcodeproj -scheme Notation -configuration Release \
  -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' -derivedDataPath <folder> \
  DEVELOPMENT_TEAM=<team> NOTATION_MAC_ENTITLEMENTS=Notation-Mac-Signed -allowProvisioningUpdates build
../scripts/sign-mac-service.sh <folder>/Build/Products/Release-maccatalyst/Notation.app
```

Put it in Applications as `Calamo Note.app`, as Finder shows the name of the file, before
turning the service on: macOS starts it from where it is. Leave no older copy there under
another name: they are the same app for the system.
Once a signed build has run, macOS keeps the data of the app from other programs, and
from builds with another signature.

### Updates on the Mac

The app checks GitHub Releases once a day for a newer version (enabled by default; can be
turned off or triggered manually in Settings › Updates, or from the menu bar with
*Check for Updates…*). When a newer release is published, a dismissible banner appears in
the library with a link to the release page.

`NOTATION_TEAM=<team> scripts/install-mac.sh` does the build above and puts it in
Applications, if macOS lets its service start: if not, the copy that is there stays. Then `scripts/update.sh on` keeps it up to date: a launch agent looks every
three hours for a newer version signed with the release key, builds it here and puts it in
place of the old one, signed by the same team. It waits for the app to be closed, and says so.
The rest is as on Linux (`desktop/README.md`, "Updates").

This is for the team that has the identifier of the app. Another team can not sign with it:
build it as in [Mac](#mac), without Touch ID and the server for AI apps.

It needs Xcode. An app to download, for Macs without it, would need a Developer ID and
the notarization of Apple: signed for development it opens only on the Macs of the
developer, and has their name in it.

## Files from other apps

- PDFs and notebooks can be dragged from Finder or Files onto the list, a folder, a
  step of the path or the sidebar. A PDF becomes a notebook titled after the file; a
  notebook is copied, or joined with the same one if it is there (`nt_package_merge`).
  The list stays in view, as several can come at once.
- PDFs dragged onto an open notebook go after the page they are over.
- A `.notation` package opens with a double click. One in the notebooks folder is
  opened, and recovered if it was deleted; for one somewhere else the app asks
  whether to add a copy. An open notebook is closed first.
- PDFs can be opened with "Open With" or the share sheet, and become notebooks. The
  app does not make itself the default for them (`LSHandlerRank: Alternate`).
- Each drop target has one `listDrop`, which takes both what is dragged in the app
  (text, `ListDrag`) and files: of two drop modifiers on a view only one works.

## Icons and previews in Finder and Files

Two Quick Look extensions, embedded in the app, draw notebooks with the app's own
code (the files are listed in the `QuickLook` template of `project.yml`):

- `NotationThumbnails`: the icon is the cover or the first page. Packages are named
  with a code, so the title is written on it when the cover does not show it.
- `NotationPreview` (space bar in Finder): a PDF with the cover and up to 40 pages,
  with the title of the notebook in the window.

They only read. The system draws an icon again when the date of the package changes,
and the date of a folder does not follow the logs in it: in the app's own folder on the
device, the list sets it to when the notebook was last changed (`NotebookStore.date`).
Never in a synced folder: iCloud Drive takes a new date for a change made here, and if
it comes while a newer version is on its way, that one is not downloaded.

The system finds the extensions once the app has been opened. On the Mac the service
for icons (`com.apple.quicklook.ThumbnailsAgent`) picks an extension the first time it
meets a type of file and keeps that choice while it runs: where notebooks were seen
before the extension was installed, icons stay generic until the next login.
`pluginkit -m -v | grep -i notation` lists the extensions; `qlmanage -p <package>`
opens a preview.

## Languages

English and Italian. The language is the one of the system; another one can be chosen
for Calamo Note alone in the system settings.

- The texts in the code are the English ones, and the keys of the translations. These are
  in `Localization` and nowhere else: `Localizable.xcstrings` (app and extensions),
  `AppShortcuts.xcstrings` (what is said to Siri) and `InfoPlist.xcstrings`.
- SwiftUI translates the literals given to its views. Everything else that is shown goes
  through `loc("...")`. Sentences are written whole, never joined from pieces; one and many
  are two texts.
- What stays English: file names, keys, and what is written for AI apps (the names and
  descriptions of the tools).
- After changing texts, build for the simulator and for the Mac, then run
  `scripts/sync-texts.sh <derived data of one> <derived data of the other>`: it adds the new
  texts to the catalogs and lists those with no translation.
- The names of the covers and the messages of the Rust core are not literals in the Swift
  code: they are in the catalog by hand (`"extractionState" : "manual"`), and new ones have
  to be added there. A message with no translation is shown in English.
- A new language is one more entry for every text; run `xcodegen generate` afterwards.
- To see the app in a language: `-AppleLanguages "(it)" -AppleLocale it_IT`.

## Launch arguments

Test and demo commands require a Debug build of the app or search service.
Release ignores these commands, including any saved test library name. Ordinary
preferences such as the writing hand and fonts still apply in both builds.
Use ASCII letters, digits, hyphens and underscores for the test library name.
An invalid name selects a fresh temporary namespace for the run.

| Argument | Effect |
| --- | --- |
| `-testLibrary <name>` | use a library of its own, in the caches folder, not the user's |
| `-chooseLibrary <path>` | choose that folder for the notebooks and move them there; `own`: go back to the app's, with a copy. Use it with `-testLibrary` |
| `-copyLibrary <path>` | on the Mac: keep the notebooks also in that folder. Use it with `-testLibrary` |
| `-testDrop <paths>` | add files as if dropped on the list, separated by commas (it must have a notebook); `-testDropInto <folder>` on a folder |
| `-testInsert <paths>` | with `-openFirst`: add PDFs as if dropped on the first page |
| `-openFirst YES` | open the most recent notebook at launch (creates "Sample" if none) |
| `-selftest YES` | draw synthetic strokes (pressure 0.01-0.23, tilt, highlighter, partial erase) through the core |
| `-fingerDraws YES` | fingers draw too (the simulator has no Pencil); on an iPhone they do unless it is `NO` |
| `-testSize <w>x<h>,…` | on the simulator of an iPad: the window and the behaviour of an iPhone, one size every 8 seconds. `466x678,951x669` is an iPhone Duo being opened; `-testEdge <n>` takes some room on the right, as its system bars do |
| `-testLandscape YES` | turn the simulator of an iPhone on its side |
| `-selftestLasso YES` | with `-selftest`: lasso and rotate the green shapes |
| `-sizePreview YES` | show the size preview bubble (with `-showPalette YES`) |
| `-writingHand left` | preset the writing hand (skips the first-launch question) |
| `-toolboxDemo YES` | add a blue copy of the pen to the toolbox |
| `-selftestPages YES` | with `-selftest`: add an A5 landscape cream grid copy of page 1 |
| `-showPages YES` | open the page manager |
| `-importNotebook <path>` | make a notebook from that PDF and open it |
| `-importPhoto <path>` | make a notebook from a photo, as if scanned (the simulator has no camera) |
| `-importTestPDF <path>` | insert that PDF after the first page and draw on it (once per notebook) |
| `-testPage <n>` | go to page n (from 1) |
| `-testZoom <x>` | zoom, relative to fit-to-width |
| `-testTurn <n>` | turn the page in view clockwise by n quarter turns |
| `-testTwist <degrees>`, `-testHold <s>` | turn it as two fingers would, holding before they lift |
| `-testClick YES` | open the right click menu |
| `-testSearch <text>` | search the imported documents, the handwriting and the text boxes |
| `-testText YES` | add text boxes in several styles, on a page without any |
| `-testFormat YES\|selected` | write and format a text box, then also as a selected box; what is not as expected is written in `format.txt`, in the caches folder |
| `-testTextMenu <n>` | open the right click menu of the n-th text box of the page |
| `-showFonts YES`, `-showColors YES` | open the fonts or the colors in the options of the text |
| `-testWrite <n>` | write in the n-th text box of the page (0: in a new one) |
| `-testSpeed YES` | write how long the canvas takes for each movement of the mouse in `speed.txt`, in the caches folder |
| `-testSmooth YES` | scroll, zoom and write in the open notebook, and say in `smooth.txt`, in the caches folder, how many frames a second there were |
| `-testPassword YES\|plain` | with `-showPlace secure` and no password yet: the same while writing one, `plain` in an ordinary field first |
| `-testMouse YES` | show the arrow as if a mouse were connected |
| `-logPointer YES` | print what the system says about mice being connected |
| `-testClicks YES` | click with the arrow on two text boxes, and start an area |
| `-testLasso drag\|done` | select all of the page, turn and shrink it, before or after lifting |
| `-showNew YES` | open the sheet for a new notebook |
| `-showCover <title>` | open the cover of the notebook with that title |
| `-coverDemo YES` | make a folder with a notebook for every cover design |
| `-showSettings <screen>` | open the settings: `main`, `library`, `secure`, `assistants`, `theme`, `interfaceFont`, `folderFont`, `icon` or `updates` |
| `-font.interface <font>`, `-font.folders <font>` | use a font, e.g. `rounded`, `serif`, `"Avenir Next"` (`interface` for folders: the same) |
| `-showIcons YES` | open the choice of the app icon |
| `-testIcon <asset>` | take that icon, e.g. `IconAnime` (`AppIcon` is the default) |
| `-fileFirst <name>` | move the most recent notebook outside folders into that folder |
| `-showPlace <place>` | open `recents`, `favorites`, `secure` or `deleted` |
| `-securePassword <password>` | choose it for the secure notes, or unlock them with it; then, in this order: |
| `-protectFirst <n>` | make the first notebooks of the list secure; also alone, without the password |
| `-newPassword <password>` | change the password |
| `-testKey YES` | keep the key for Face ID or Touch ID, and say whether it could |
| `-unprotectFirst YES` | take the protection of the first one away |
| `-openSecure YES` | open the first one; alone, ask for its password |
| `-closeAfter <n>`, `-leaveAfter <n>` | close the open notebook, show the main list |
| `-lockAfter <n>` | lock after n seconds |
| `-testPort <n>` | port for the AI apps, also of `NotationSearch` |
| `-testService YES` | start the service with the test library, say in the log how it goes, and stop it |
| `-testSpotlight YES` | give a test library to Spotlight too |
| `-notation.sidebar NO` | hide the sidebar |
| `-findText <text>` | search the library; with `-openFound <n>`, open the last place found after n seconds |
| `-selectFirst <n>`, `-selectFolders <n>` | select the first notebooks and folders of the list |
| `-moveSelected <folder>`, `-deleteSelected ask\|now` | then move or delete them |
| `-showFolder <path>` | open that folder in the list, e.g. `School/Physics` |
| `-folderDemo YES` | make some folders with colors and symbols |
| `-exportTest YES` | write a PDF export to Documents/export-test.pdf |
| `-testTool <kind>` | select a tool, e.g. `eraser` or `lasso` |
| `-showOptions YES` | open the options of the selected tool |
| `-showRuler <degrees>` | lay the ruler on the page at that angle |
| `-testRulerInk YES` | with `-showRuler`: draw shaky strokes along its edges, and one away from it |
| `-testPencil YES` | draw a sheet of pencil lines: pressures, sizes, small writing, leans and crossings |
| `-showPalette YES` | open the floating tool palette (the simulator cannot squeeze); `-paletteAt <x>,<y>` for a Pencil there on the canvas |

## Bars

- The canvas fills the window and scrolls under three floating bars: back; the
  tools; undo, redo, more (page, notebook and Apple Pencil settings), add page
  and all pages. Narrow windows have the tools on a second line. The first page
  starts below them, with the notebook's title above it: tap it to rename.
- Tap the selected tool to open its options under the tools: colors, three
  sizes, type and line. They close when you write, scroll or tap on the page, or
  tap the tool again. Tap a selected color or size to change it.
- After the tools, on every side, two small controls show the color and the line in use. Each opens
  only its part of the options, and closes it: the colors, or the sizes and the types of line.
- Hold a tool to choose its type in one movement, with the Pencil or a finger
  (`UI/ToolPicker.swift`): slide without lifting, what is under the tip is marked, lift to choose
  it. Lifted anywhere else nothing changes; lifted on the tool itself the list stays, for a tap.
  One recognizer on the tool follows the touch to its end, and the list covers the notebook, so the
  canvas gets none of it. On the Mac it is a menu.
- The page number appears at the bottom for a moment when the page changes.
- In dark mode the surroundings of the pages are dark; paper keeps its color.

## iPhone

- The same app. Fingers write, as most iPhones take no Pencil: one writes, two scroll,
  zoom, and undo with a tap. A second finger soon after the first takes back the mark
  that one left. When a Pencil writes (iPhone Duo), fingers go back to scrolling; Draw
  with Finger, in the menu of the notebook, decides for good.
- While fingers write, a tool opens its options as soon as it is chosen; the first line
  closes them.
- What depends on the room asks the window, never the model: an iPhone Duo goes from a
  narrow display to a wide one with the notebook open. Under 720 points the tools have a
  line of their own; where they do not fit in one piece, tools and options are as wide
  as the window and scroll separately. The list has its sidebar where the width is regular.
  Where the height is short there is one line, and the pages are in the menu.
- Pages stay clear of what the system has at the sides, that can differ between them.
- `isPhone` (`Core/Platform.swift`) is only for what depends on the device.
- The iPhone Duo keeps its own bars in a strip at one side. Commands go there as items of
  the system's toolbar, so the page has the whole height. Closed and upright, the strip has
  the tools too: tap the one in use for its options, hold one to choose its type. They are views
  (`SideTool`) and not buttons of the system, which would keep the touch for themselves; tools beyond the sixth are in the menu.
- Half open like a laptop, the iPhone Duo has the page above the fold and a closer view of
  it below, to write on. A frame above shows which part that is: tap or drag to move it.
  While a text is written the canvas goes above and the keyboard below. Half open like a
  book, the bars keep off the fold.
- Its simulator comes with Xcode 27.1 and later. In UI tests `XCUIDevice.shared.hinge` folds
  it. With it open, take coordinates from an element on the canvas: the frame of the app is
  not turned with the display, and touches fall outside.

- Speed is measured on a real iPhone, with `-testSmooth` (`UI/SmoothTest.swift`) and an optimized
  Debug build (`SWIFT_OPTIMIZATION_LEVEL=-O`). The simulator hides what is slow. More than 60 frames a second take
  `CADisableMinimumFrameDurationOnPhone` in the Info.plist. The canvas is drawn once per
  frame, when the layer is laid out: call `renderInput()`, never `render()`, for what comes
  many times a frame.

## Tools

- Toolbox: the bar shows a list of tools, each with its own type, color, size
  and line style; a colored bar under the icon tells copies apart. Touch and
  hold or right click a tool for type/line/pressure, Duplicate, Move
  Left/Right, Remove, Customize Toolbox (also at the end of the bar: reorder by
  dragging, swipe to remove, add tools, reset). Color swatches and sizes are
  shared per kind. Saved in UserDefaults.
- Pen, with types (the line at the end of its options): felt pen (clear pressure taper), ballpoint (even width),
  fountain pen (italic nib: width follows the stroke direction), brush pen
  (strong pressure and tilt response, tapered ends).
- Pencil: graphite on a procedural paper tooth (`Canvas/PaperTexture.swift`,
  fixed to the page). Pressure sets coverage: light strokes only catch the
  tooth's peaks, firm strokes fill the valleys. The tooth shades the line without
  breaking it, over an even film, and both fade out from the centre to the edges.
  The centre line of a stroke is nearer than its edges (`SOFT_LAYERS` in the core), so
  that where it meets itself the darker part stays. The shader is the same in
  `desktop/src/ink.wgsl`: change both. Below normal
  writing angles the lead touches with an ellipse elongated in the lean
  direction (azimuth), so shading is wide across the lean, narrower along it,
  and lighter.
- Highlighter (under all ink; line style and pressure sensitivity at the end
  of its options), eraser (partial or whole stroke).
- Pen and highlighter lines can be solid, dashed or dotted.
- Apple Pencil menu > Draw with Finger: one finger draws, two fingers scroll.
- Writing hand: asked at first launch (Apple Pencil menu > Writing Hand to
  change). The size preview shown while dragging the size slider appears on
  the side of the slider the hand leaves free (left of it for right-handed).
- Lasso: circle strokes and text boxes to select them (those mostly inside). Drag inside the
  frame to move, a corner to scale, the top handle to rotate (snaps to 15°).
  The menu above cuts, copies, duplicates, deletes or recolors; a lasso tap on
  empty paper offers Paste (the clipboard works across notebooks). Every
  change is one undo step.
- Select, the arrow before the tools: on the Mac, and on the iPad and iPhone while a
  mouse or a trackpad is connected. A click takes the stroke or text box on top, a
  drag moves it at once; a drag from an empty place selects an area (what is mostly
  inside, like the lasso). Shift adds and takes out. A double click writes in a
  text box, and the arrow comes back afterwards. The mouse draws with the other
  tools, also on the iPad. On the iPad a finger tap with the arrow selects too; on
  the iPhone the mouse acts as a finger, so with the arrow two fingers scroll.
- Text: tap an empty place to write there, or a text box to change it; a finger
  works too. A new box grows with its text up to the edge of the page; the handle
  on its right gives it a width. The others move and delete it, and with the tool
  a box can also be dragged. A tap elsewhere, Escape or another
  tool ends the writing; an empty box is deleted. Text is under the ink, is not
  erased by the eraser, and stays text in exported PDFs.
- Look of the text: font, size, bold, italic, underline, strikethrough and color
  apply to the selected text; without a selection to the word the cursor is in, else
  to what is typed next; in a box just opened, before typing, to all of it. Alignment
  and line spacing are of the whole box, bulleted and numbered lists of the
  paragraphs. `- `, `* ` or `1. ` at the start of a line starts a list; Return on an
  empty item, or Backspace at its start, ends it. All of this is in the options of
  the tool, in the menu of the right click (or of a long press while writing) and in the
  Format menu with its keys. It also applies to whole boxes selected with the arrow
  or the lasso: "Aa" in the menu above them, or a right click on them.
- Ruler (after the tools in the bar): lies over the page together with any tool
  and stays in place while the page scrolls and zooms under it. One finger moves
  it, two turn it (it stops at multiples of 15°). Ink that starts on it, or
  within 18 pt of an edge, follows that edge, and the length drawn is shown
  instead of the angle. Marks are centimeters and millimeters of the page. Tap
  the angle, or right click the ruler, for common angles and Hide Ruler. The
  eraser and the lasso ignore it.
- Hold the Pencil still at the end of a stroke to snap it to a line, circle,
  ellipse, triangle, rectangle or polygon (Apple Pencil menu > Shape Recognition).
- Two-finger tap: undo. Three-finger tap: redo.
- Five color swatches per tool; long-press a swatch > Edit Color opens the
  system color picker (wheel, hex, eyedropper, saved colors). Saved per tool.
- Hover (Pencil models that support it): a dot with the tool's size and color,
  or the eraser outline, follows the Pencil before it touches (can be turned off).

On iPad and when writing with a finger on iPhone, ink width is in page points:
the same preset gives the same line on paper at any zoom. On Mac and with a pen
on iPhone, zooming in makes new strokes finer on paper. The eraser keeps its
screen size.
Pencil grain scales with the stroke width.

All width and opacity curves are in `core/notation-core/src/ink.rs`.

## Tables

What a table is and how it calculates is in [docs/tables.md](../docs/tables.md). `TableEditor` has
the cell or the cells in use and what is typed, `Tables.swift` draws, `TableOverlay` has what is
touched in the page (names of lines, ends), `TableHandle.swift` what is touched over it, with the
same size at any zoom, and `TableBar` is the bar with the formula.

- One tap chooses a cell and two write in it; another tap on the same one opens its menu. With a
  keyboard, or a Mac, typing takes the place of what is there. Return goes down and Tab to the
  right; at the end they add a row or a column, if the last one has something in it.
- What is on the screen to type with is in `TableKeys.swift`. Two taps on a cell, with a finger or with
  the Pencil, a tap in the bar and the button of the keyboard ask for it. With a keyboard connected,
  also the one of a Mac beside the iPad, the system keeps its own off the screen, and there is no
  public way to call it: when nothing comes in half a second the cell has a keyboard of the app.
  Which keyboard is connected can not be known. Closed from the button it stays closed, as long as one
  is connected, until the button opens it again. The other texts of the app (search, titles, text
  boxes) have only the keyboard of the system.
- The keyboard of the app is `TablePad.swift`: on an iPad letters and numbers side by side, on an
  iPhone one of them at a time. The bar stands on it, in the same color (`PadColors`, from the theme).
  Return and the arrows confirm and go to another cell. The letters with accents of the first language
  of the person have a key; the others come when a key is held. Touches between two keys are never lost.
- The letter or the number of a line selects it, and tapped again opens its menu. Dragged it goes
  elsewhere among the others; its end changes its size.
- The handle selects the whole table, or moves it, in line with other tables and the middle of the
  page. Then dots resize it, and arrows move it by 1 point (10 with Shift).
  What is drawn on a table goes with it, also when it is copied. When the table fills the screen the
  handle is in the bar.
- A table that gets longer pushes down those under it; without room on the page it does not get longer.
- What adds a row or a column can be dragged to add more, or to take away empty ones.
- Cells are filled from the menu, or on the Mac from the yellow dot: formulas move along, and two or
  more numbers at the same distance go on.
- A table goes to another page when it is cut and pasted: what reads it goes on reading it.
- With a tool that writes the Pencil draws over tables as over anything else, but for the handle.

`scripts/test-tables.sh <simulator id>...` does all this with fingers and keys on iPad and iPhone,
and `scripts/test-tables.sh mac` the same steps in a copy of the app with data of its own, never in front.
The launch arguments that start with `-testTable`, and `-testCell`, are explained in `NotebookView`.

## Notebook list

- Sidebar (`Notation/UI/LibrarySidebar.swift`), which can be hidden: all the
  places of the library. Drop notebooks on a folder, on Favorites or on Recently
  Deleted, or on Notebooks to take them out of their folder; folders too, but for
  Favorites. Held over a closed folder, a drag opens it.
- Recents: the 20 notebooks last opened on this device or changed on any.
  The main list starts with the 6 folders last used, at any level: shown, or
  with a notebook opened or changed. The sidebar has them all, by name.
  Favorites: chosen in a notebook's menu, stored in its log, so they sync.
- Folders, in two levels, each with a color and a symbol: New Folder in the +
  menu, Edit Folder in a folder's menu. Drag notebooks and folders onto a folder,
  or onto the path shown at the top of one to take them out; or use Move to
  Folder in their menu. A notebook created or imported inside a folder goes
  there. Giving a folder the name of another in the same place merges them;
  deleting one deletes those inside it and puts the notebooks in Recently
  Deleted; recovering them brings the folder back.
- The folder of a notebook is stored in its log, so it syncs with it and packages
  never move on disk. Empty folders, colors and symbols are in the library log
  beside the notebooks (`Storage/FolderLibrary.swift`), which syncs too.
- Deleting a notebook puts it in Recently Deleted (in the sidebar) for 30 days,
  from its last change if another device wrote in it meanwhile; there it can be
  recovered, in the folder it was in, or removed at once. It is a mark in the
  notebook's log, so it syncs; the rules for removing expired packages are in
  `docs/file-format.md`.
- Select (the check mark) to move, favorite or delete several notebooks at once,
  or to drag them together onto a folder or the sidebar. Folders can be selected
  with them, to be moved or deleted; a folder selected together with one inside it
  counts once. A place is offered only if all the folders fit there (two levels at
  most). Deleting folders asks first, notebooks alone go at once.
- Sort menu: last modified, date created or title. Moving a notebook to a
  folder does not count as a modification.

## Covers

- Chosen in the New Notebook sheet or with Cover… in a notebook's menu: a
  design (Simple, Papers, Patterns), its color, how the title is shown (label,
  framed plate, vertical slip, band, on the cover, none) and, for pasted
  labels, square or rounded corners. Or a photo, or the first page.
- While choosing, a long press or a right click on a cover shows it large; a
  tap, a click or Esc closes it.
- New notebooks get a cover with a motif, another motif and color each time, with
  `automatic` in the file until someone chooses: another design, a color, how the
  title is shown, or the same design again. The sheet shows it as the list will.
  Imported and scanned ones, and those from before covers, show their first page.
- In an open notebook the cover comes before the pages: tap it to change its title,
  color and motif in place. Leaving with changes asks whether to save them.
- Narrower than 80 points, a cover with a motif has a few thick lines and no title.
- With the theme Leonardo, `automatic` covers show a winch. Only the picture on the
  screen changes. Covers without the mark, as all of those of before, never do.
- The core draws the covers (`core/notation-core/src/cover.rs`), so other shells
  get the same ones; `Canvas/Covers.swift` lays out the title and the label
  is drawn around it: short titles get large letters, long ones a larger label
  and, at its limit, smaller letters. On slips it runs down, and Japanese or
  Chinese titles are set vertically. Nothing is stored but the choice; the paper
  of each notebook is slightly different.

## Themes

Theme in the settings (`UI/Theme.swift`), a choice of each device: System, Apple Light
and Dark, Leonardo, Gruvbox, Catppuccin, Nord, Tokyo Night and Everforest. They color
the app and the desk around the page, not what is written. With Leonardo white paper is
shown warm; files and exports keep it white, and the colors of strokes do not change.
New views take `.theme(\.role)` for their colors, and forms are a `ThemedForm`.

## Tools and pages

- The bar of the tools is dragged by its grip to any of the four sides. Tapping the
  grip offers the same places in a menu, as do View > Move Tools, the arrow keys on the
  grip and the actions of VoiceOver. Wide windows, narrow ones and low ones each
  remember their own.
- The cover and the pages are in a rail beside the canvas, or a strip above it in
  narrow windows; Show or Hide Pages is ⌥⌘S. Pages are drawn when the pen is up.
- The library offers to go on from the last page used on this device, and search
  results show their page. Neither is kept or drawn for secure notebooks.

## Settings

The gear in the notebook list. The fonts (`UI/AppFonts.swift`) are a choice of
each device, among those of the system:

- Interface: titles, labels, lists and the notebook's title on the canvas. Menus
  and alerts are drawn by the system in its own font.
- Folders: names of folders in the list, in the path and as the title of an open
  one; the same as the interface unless changed.

Sizes follow the text size set in the system. New text in the app takes
`.appFont(style)` instead of `.font`, and screens with a title `.barTitleFont()`.

## App icon

App Icon in the settings changes the icon: Nib (default),
Blueprint, Anime, Terminal, Ribbon, Page, Dots, each with light, dark and tinted
versions. Nib, the drawings of the tools and of the folders are shared with the Linux
app, in `assets/calamo-v2`; after changing them run `scripts/sync-apple-art.py`. The
other icons are drawn in code; after changing `scripts/render-app-icons.swift`:

```sh
swiftc -O scripts/render-app-icons.swift -o ~/.cache/build/notation/render-app-icons
~/.cache/build/notation/render-app-icons apple/Notation/Assets.xcassets
```

## Mac

The same app built with Mac Catalyst, with the controls of the Mac:

```sh
xcodebuild -project Notation.xcodeproj -scheme Notation \
  -destination 'platform=macOS,variant=Mac Catalyst,arch=arm64' \
  -derivedDataPath ~/.cache/build/notation/DerivedData-mac \
  CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual build
```

- Apple silicon only; needs the Rust targets `aarch64-apple-ios-macabi` and
  `aarch64-apple-darwin` (for the service).
- A mouse sends many events per frame: they only change what is drawn, and the
  canvas is drawn once per frame. Drawing at each event would wait for the screen.
- The mouse draws, at a constant pressure; the trackpad scrolls and zooms; a
  right click opens the menu of a text box, of what is selected, of a page or of the ruler.
- `UI/AppCommands.swift` has the menu bar and its keys, which also work with a
  keyboard on the iPad: tools Cmd-1 to 9, the
  arrow Shift-Cmd-S, undo, find, zoom, pages. Copy, cut,
  paste and delete act on the lasso selection, paste where the pointer is.
- The app is sandboxed (`Notation-Mac.entitlements`): without iCloud, notebooks
  are in the Documents folder of its container, apart from those of the iPad, unless
  the same folder is chosen on both. The `bookmarks.app-scope` entitlement lets the
  app back into it at the next launch.

## Search

In the library, the field at the top searches every place but Recently Deleted:

- Names of folders and titles of notebooks that have all the words, at once; then
  the text of the imported documents, of the handwriting and of the text boxes,
  notebook by notebook, at most 100 results each. A result opens the notebook there, with its own search open.
- The text of each PDF is read once per device and kept in the app's caches;
  handwritten and scanned pages not read yet are recognized last, as below.

In a notebook:

- The magnifying glass (Cmd-F), shown when a notebook has imported pages,
  handwriting or text boxes, searches their text ignoring case, accents and line breaks. It starts from the
  page in view and wraps around; previous / next (Cmd-G) and a list of the
  results with their context. At most 500 results.
- Runs in the background, one page at a time, and is cancelled when the text
  changes. Only the text of the pages is kept, until the search is closed.
- Scanned pages (less than 16 characters of text) are read with the system's
  on-device text recognition while the search is open: after the pages that have
  text, from the page in view on, one at a time at low priority, pausing when
  the device is hot. The text read is kept in the app's caches, not in the
  notebook, so each page is read once per device (again if the system clears
  the caches). Pages scanned sideways are found once turned upright.

Handwriting (`core/notation-core/src/writing.rs`, `Storage/Handwriting.swift`):

- The core splits the strokes of a page in lines, without highlighters, rules and
  large drawings. Each line is drawn in black on white with a pen of constant width,
  in three sizes, and recognized each time with its second and third guesses: which
  words come out right changes with the size, so a search looks in all the readings.
  A place found in several counts once. Results show the reading that matched.
- `ink` in the information of a page, and the key of each line, come from the ids of
  their strokes, which never change. What was read is kept in the app's caches with
  them; when a page changes only its new lines are read again.
- Pages written on are read when their notebook is closed; the others during the
  first search, before the scans. The system prepares its model the first time, which
  can take half a minute.
- It is meant for finding, not for turning notes into text: some words are wrong in
  every reading, short ones above all.

## Pages and export

- Page menu (page counter): All Pages… (thumbnails: tap to go, drag to
  reorder, long press to insert after, duplicate, move, delete), Paper…
  (template, ruling spacing, size A4/A5/Letter/Legal/Square, orientation,
  paper color; Apply to All Pages), template shortcuts, Add Page After,
  Duplicate Page, Delete Page. Pages of different sizes stack centered.
- PDF import: the + menu of the notebook list makes a notebook from a PDF; the
  page menu inserts one after the current page (one undo step). The file is
  stored once in the package (`assets/`), each document page becomes a page of
  its size, and ink goes on top. If the paper size is changed, the document is
  fitted and centered. Password-protected files are refused.
- Scanning: Scan Document (list, + menu) or Scan Pages (page menu) opens the
  system's document camera. The pages become a PDF, imported like any other:
  photos are reduced to 2400 pixels on the long side (about 200 dpi on A4) and
  stored as JPEG, on A4 or Letter pages when their proportions are close.
- Turning imported and scanned pages by quarter turns, with the ink on them.
  Touch: turn two fingers on the page; it follows them and goes to the nearest
  quarter when they lift (it starts at 20°, and not once the fingers have
  zoomed, so that pinching does not turn pages). Mouse, also on iPad and iPhone:
  right click on the page. Both also under Rotate in the page menu and in the
  page manager; the menus can turn all pages of the same PDF at once. One undo
  step. The PDF is not rewritten: the rotation is a property of the page
  (`docs/file-format.md`). Exports, search and text recognition use the page as
  shown, so a scan taken sideways can be searched once it is turned.
  Shells for other systems follow the same rule: touch turns with two fingers,
  mouse (Mac, Linux) with the right click menu.
- Zoom: 0.2 to 12 times fit-to-width. Content smaller than the view can be
  dragged anywhere inside it and stays there.
- Imported pages on screen: one texture per page in or next to the view, at
  fit-to-width resolution (6 Mpixel at most; half of it in each direction when
  zoomed out below 0.45, with many pages in view); zoomed in, once the view rests,
  the visible part is redrawn at the exact screen resolution. Memory depends on
  the screen, not on the zoom or the number of pages. A file that is not
  downloaded yet is looked for again every few seconds.
- Export button: PDF of all pages (each page at its paper size; ink and own
  paper rendered at 250 dpi with the canvas renderer, imported pages kept as
  vectors with their text) or the current page as PNG, through the share sheet
  (Files, AirDrop, Mail, print...).

## Input

- Pencil draws or erases; fingers scroll and pinch-zoom (pan and pinch only accept
  direct touches; both are disabled while the Pencil is down).
- Pencil double tap and squeeze (Apple Pencil Pro) run an action chosen in the
  Apple Pencil menu (under More): system setting (default), eraser on/off,
  eraser while squeezing (squeeze only: eraser while held, previous tool on
  release), switch to previous tool, show tool palette (floating, above the
  Pencil tip), undo, or off. "System setting" follows Settings > Apple Pencil.
  One-shot squeeze actions run when the squeeze is released.
- Width: `width × (0.3 + 0.95·(1 − e^(−p/0.12))) × (1 + 0.6·tilt)` with `p` the
  normalized force, so the measured writing range 0.01-0.23 maps to about 0.38-1.1×
  the nominal width.

### Local Pencil diagnostics on iPad

For a signed development build only, use the iPad command above with
`-configuration Debug` and add the following argument to xcodebuild.

```sh
'SWIFT_ACTIVE_COMPILATION_CONDITIONS=$(inherited) PENCIL_DIAGNOSTICS'
```

Launch normally without a debugger. Use a disposable, non-secure notebook.
Draw ten equal, quick vertical lines in each pass at the same zoom. Return to
the library after **each** pass and reopen the notebook for the next one.
Keep a tally of short and missing marks, without erasing or undoing.

1. Pencil tool, palm raised.
2. Pencil tool, palm resting on the screen.
3. Pen tool, palm resting on the screen.

The build creates an empty array in the app cache on first launch. On close
or background it writes the last three non-secure notebook visits with Pencil
contact, oldest first. Backgrounding updates the same visit. Each visit holds
totals and up to 100 recent ink summaries. This file has no coordinates, absolute
timestamps, notebook or device identifiers, or diagnostic network requests. Retrieve before further drawing or cache
eviction. With the iPad connected and unlocked, copy just this file to a new
temporary directory on the Mac.

```sh
out=$(mktemp -d)
xcrun devicectl device copy from --device "<physical iPad ID>" \
  --domain-type appDataContainer --domain-identifier design.tinyworkshop.notation \
  --source Library/Caches/PencilCounts.json --destination "$out/PencilCounts.json"
cat "$out/PencilCounts.json"
```

- Compare intended contacts with `began` at the canvas and `ink` accepted by
  the core. `moves` counts move callbacks. `samples` counts actual ink samples
  including the initial and final batches, excluding predictions.
- `noMoveEnds` and `atMostTwoSamples` help identify dots. `unmatchedMoveSamples`
  and `unmatchedEndSamples` count samples ignored without a matching touch.
  `afterSnap` counts samples ignored by the core after successful shape recognition.
  A zero-force batch is still ingested. `delayedBatches` exceed the hold interval.
- Compare `ended + cancelled` with `committed` and `flushed`. Cancellation keeps
  received ink. A successful flush records the cumulative number committed,
  including any subsequently undone. `undoTaps` counts two-finger shortcuts.
- `missingLiveMesh` checks the final live mesh. `missingPageMesh` counts failed
  uploads of nonempty page meshes. Neither verifies pixels on the display.
  Reopen to check persistence. Only after collecting the file, check pinch,
  finger scrolling, tool changes and deliberate hold-to-snap separately.


Each new summary records the contact number within the visit and the tool at
touch-down. A gap in numbering can include a non-ink tool or a contact denied
before ink began. Compare duration, sample count and `inputLength` with
`committedLength` in page points. The input path uses actual samples including
the final batch, after ruler projection. The core path includes smoothing,
quantization and intentional shape recognition. Its length is measured at
commit. The per-stroke `flushed` flag confirms a successful log write, without
reading the notebook back. A cancelled prefix can therefore be short in both
measurements and still be saved correctly.

Compare `recognizersAtStart` and `recognizersAtEnd` for both successful and
cancelled contacts. Each snapshot covers the recognizers UIKit associates
with that touch, including their class, view scope, state and cancellation
setting. `pencilListed` reports explicit membership in the allowed touch
types. Class names serve only as diagnostic labels. No instance descriptions
or view contents are read. `activeCancellers` summarizes recognizers that
cancel touches and appear active at the final callback. This is a snapshot,
not a causal trace. Missing snapshot fields identify older builds where
`activeCancellers` was populated only on cancellation. An empty list cannot
rule out system cancellation. Direct touch may be a finger or palm. Zoom, drag, hover, background transitions and window state indicate
coincidence only. Compare a continuous Pencil-to-Pen change with closing and
reopening before Pen, then with backgrounding and returning before Pen. Keep
the zoom fixed during each series and repeat after a completed pinch.

#### Days of normal use

The same build also keeps `Library/Application Support/PencilTrace.json`
(`Canvas/PencilTrace.swift`), for a defect that does not appear on request. It
survives relaunches and any number of visits, is not in backups, and is never sent.
Copy it with the command above and this `--source`, quoted for the space.

- `cancelled` holds the last 200 contacts that were cancelled or whose ink was
  `lost`: not committed, or under 70% of the path received. `short` holds the
  last 100 that ended with at most two samples, or within 150 ms and 5 page points.
  Dots and commas are there too. The file is limited to 512 KB. The oldest
  short ones go first, and `dropped` counts what was removed.
- Each has its measures, the time since the first screen of the app and since the
  notebook was opened (without the time the device sleeps), screen points from the
  left, top, right and bottom edges of the window, up to five previous strokes, the
  fingers or palms UIKit reported, and the recognizers at start and end as indexes
  in `labels`. A palm rejected by the system before delivery is not seen.
- `firstSamples` has up to 24 samples: ms, distance from the first one in hundredths
  of a page point, force in thousandths. `earlyLength` is the path in the first 84 ms.
  Neither tells a direction or a shape. No page, notebook, text or date is recorded.
- `rescued` strokes went on after the system took the Pencil from the view. They are kept in full
  with the cancelled ones and counted in `totals` and `visitLog`. `takenMS` and `takenLength`
  tell when it did and how long the line was: earlier builds ended it there.
- `contacts` has a row for each of the last 4000 Pencil contacts at most, also the normal ones:
  visit, contact, outcome, x and y in the window to the nearest 5 points, index in
  `places`, most fingers or palms reported, ms since the previous Pencil contact ended,
  distance from where it ended in screen points, ms since a finger or palm was last seen on
  the canvas (-1 for none; rows of older builds end before these three). The size of the window in `places` gives
  the distance from the other two edges.
  Outcomes: 0 normal, 1 cancelled, 2 short, 3 lost, 4 rescued. Without ink: 10 while another
  Pencil contact was going on, 11 while another touch was, 12 refused, 13 in a text box,
  14 outside the pages, 15 a tool without ink, 16 not begun by the core.
- `places` has the orientation (`UIInterfaceOrientation`), the window (x, y, width,
  height) and the screen in points, whether the window fills it, and the deferred
  edges. When the file is full, the rows go after the short ones and before the cancelled.
- `totals` counts the strokes of each tool. `stillStart` counts normal ones that
  moved at most 1.5 points in the first 84 ms, like the cancelled contacts seen so far.
- Secure notebooks are not recorded. Totals are written on closing or leaving the
  app, incidents at once. An unreadable file is set aside as
  `PencilTrace.unreadable.json`.

- `stale` counts samples of earlier contacts that came with a stroke and were left
  out (`Canvas/ContactSamples.swift`, checked by `scripts/test-contact-samples.sh`).
  Records without it are from builds that drew them.

##### Visits

`visitLog` has the last 300 visits with the counts of their strokes and of the
contacts without ink (`noInk`). `defers` is whether the notebook asked the system to
defer its gestures at the edges of the screen, and `received` the edges (`UIRectEdge`,
15 for all) of the view controller UIKit asks, read at the contacts. One earlier build
asked on every other visit: strokes were cancelled as well, so later ones never ask.

##### Contacts that go on after a cancellation

One build had two passive recognizers, on the view that draws and on the window, to see whether a
contact cancelled for the canvas goes on for them. `witness` is what they saw: samples before and
after, for how long and how far, how it ended, and in a visit how many ended how. All three
cancelled contacts went on for both until the Pencil was lifted.

Check the record on the Mac with `scripts/test-pencil-trace.sh`.
