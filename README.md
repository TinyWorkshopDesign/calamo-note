<p align="center"><img src="assets/calamo-v2/app/linux.png" width="112" alt=""></p>

<h1 align="center">Calamo Note</h1>

<p align="center">Handwritten notes for iPad, iPhone, Mac and Linux.<br>
Your notebooks are files in a folder of yours. No account, no server, no tracking.</p>

<p align="center"><a href="#installing">Install it</a> · <a href="https://ko-fi.com/K8C82AR8S0">Help it get to the App Store</a></p>

![A Mac notebook with a pen sketch of Lago di Braies and handwritten annotations](docs/images/notebook.png)

## Your notes stay yours

- **They are on your devices.** There is no account to make and no server of ours. Your
  notebooks stay offline and are never sent anywhere. By default the app checks GitHub once
  a day for newer versions; you can turn this off in Settings › Updates.
- **They are plain files.** A notebook is a folder with a [documented format](docs/file-format.md):
  text logs that are only ever added to, with the PDFs you imported beside them. You can copy
  them, back them up and read them without this app.
- **You choose how they travel.** Put the folder in iCloud Drive, Syncthing or anything else that
  syncs files. Every device writes only its own files, so two that write at once do not
  overwrite each other.
- **Handwriting is read on your device**, with the recognition of Apple's systems. The text is
  kept in the notebooks, so that Linux finds it too.
- **Secure notebooks are encrypted** (XChaCha20-Poly1305, Argon2id) with a password that only
  you know. Without it nobody can open them, and neither can we.

Worth knowing: ordinary notebooks are **not** encrypted. Who can read the folder, or its
backups, can read them. Of a secure one the title, the folder and the cover stay visible, and
the copies from before it was made secure can remain in your backups.

## It works with what you use

| | iPad, iPhone | Mac | Linux |
| --- | :---: | :---: | :---: |
| Writing | Pencil on iPad, finger on iPhone | mouse | pen, finger, mouse |
| PDFs: import, write on them, export | ✓ | ✓ | ✓ |
| Tables with formulas | ✓ | ✓ | ✓ |
| Search in handwriting and scans | ✓ | ✓ | read by a Mac |
| Secure notebooks | ✓ | ✓ | ✓ |
| Siri, Spotlight and Shortcuts | ✓ | ✓ | |
| Previews in Files and Finder | ✓ | ✓ | |
| AI apps, through MCP | | ✓ | |
| Colors of the Omarchy theme | | | ✓ |

**Tables on the page.** Add a table beside your sketches and use formulas to keep
totals up to date. Here, `=SUM(C2:C5)` adds up the ascent over four hikes.

![Calamo Note on Mac with four selected cells and a total ascent of 1,250 meters](docs/images/tables.png)

**AI apps, if you want them.** The Mac app can be a server for the Model Context Protocol. It
is off until you turn it on, answers only to programs on the same Mac that have its key, and
can search, read and add, never change or delete. Secure notebooks are never shown to it. An
AI that runs on the internet receives what it reads.

![The Mac library in dark mode with colored folders and six recent notebook covers](docs/images/library.png)

## Installing

There is nothing to download yet: the apps are built on your computer.

| | What you need | How |
| --- | --- | --- |
| **Linux** | Rust 1.92, a C compiler | `desktop/install.sh` ([more](desktop/README.md#installing)) |
| **iPhone, iPad** | a Mac with Xcode, Rust, a free Apple account | [step by step](apple/README.md#on-your-iphone-or-ipad) |
| **Mac** | Apple silicon, Xcode, Rust | [build it](apple/README.md#mac) |

On Linux, `scripts/update.sh on` then [keeps it up to date](desktop/README.md#updates).

### Why it is not on the App Store

The App Store, TestFlight and apps for the Mac that open with a double click need the Apple
Developer Program, 99 dollars a year, that this project does not have.
If Calamo Note is useful to you, you can help pay for it: with the membership, people could
install it on iPhone, iPad and Mac without building it.

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/K8C82AR8S0)

## The code

| | |
| --- | --- |
| [`core/`](core) | ink, documents, file format and encryption, in Rust: the same for all |
| [`apple/`](apple/README.md) | iPad, iPhone and Mac: SwiftUI and Metal |
| [`desktop/`](desktop/README.md) | Linux: `winit`, `wgpu` and `egui` |
| [`docs/`](docs/file-format.md) | the format of the files |

## License

[Apache License 2.0](LICENSE).
