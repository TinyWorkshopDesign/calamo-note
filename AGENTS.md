# Calamo Note — guide for agents

The app was called Notation until December 2026. What people read says Calamo Note; identifiers,
code, folders, the `.notation` files and the repository keep the first name: notebooks,
settings and keys are found through them.

Handwriting notes app (pen-first) for iPad, iPhone, Mac (`apple/`) and Linux (`desktop/`), on one core in Rust (`core/`).

- Repository is English only: code, comments, docs, commit messages.
  Translations of the interface are only in `apple/Localization`.
- Clean-room project: implement from behaviour described in our own specs only. Never decompile, copy assets or text from other apps, and never name other note apps in code, docs or commits.
- The project is under the Apache License 2.0 (`LICENSE`).
- Dependencies must be permissively licensed (MIT, Apache-2.0, BSD, zlib). No GPL/LGPL/AGPL.
- Commit as `TinyWorkshopDesign <23453441+TinyWorkshopDesign@users.noreply.github.com>`. No personal names or emails anywhere.
- Build output goes outside the repo (e.g. `~/.cache/build/notation`, Xcode `-derivedDataPath`).
