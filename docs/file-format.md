# Notebook file format (version 1)

A notebook is a folder (a package) with the extension `.notation`. It is designed
for file-sync services (iCloud Drive today, anything that syncs files later):

- every file has exactly one writer, so sync never has to merge a file;
- the only file that ever changes is append-only (but for the lock of secure
  notebooks, see below);
- loading merges everything deterministically, so all devices converge on the
  same notebook once they have the same files, whatever order they arrived in.

The implementation is `core/notation-core/src/{store,ops,document}.rs`.

```
Physics.notation/                 any folder name; the app uses <uuid>.notation
├── manifest.json                 written once at creation, never modified
├── assets/                       imported documents (<uuid>.pdf) and cover
│                                 photos (<uuid>.jpg); each written once,
│                                 never modified
├── ops/
│   ├── 3f9c1a2b7d4e8f01.jsonl    append-only log of device 3f9c1a2b7d4e8f01
│   └── a07b55e1c2d39f6e.jsonl    append-only log of another device
└── recognized/
    └── 5be0c7719a3d2f46.jsonl    text a device read in handwriting and scans
```

## manifest.json

```json
{
  "format": "notation-notebook",
  "version": 1,
  "id": "6F1C9D2E-...",
  "created": 1765716000000
}
```

| Field | Meaning |
| --- | --- |
| `format` | always `notation-notebook` |
| `version` | format version: 1; 2 for secure notebooks, 3 for those [made secure without the password](#without-the-password); readers refuse a version newer than they know |
| `id` | notebook id chosen by the creating app (a UUID) |
| `created` | creation time, milliseconds since 1970 (informational) |
| `secure` | `true` for [secure notebooks](#secure-notebooks), else absent |
| `replaces` | in a notebook made of another, when it was made secure or not any more: `id` of the other, and `last`, the highest `lamport` in the log of each device then; else absent |

The manifest holds nothing that can change, so it never conflicts. The title is
an operation in the logs.

## Device logs: `ops/<device>.jsonl`

`<device>` is a random id generated once per app installation, and another for each
program that writes beside the app, such as a background service
(`[A-Za-z0-9_-]{1,64}`, the app uses 16 hex digits). A device only ever appends
to its own log. A log is UTF-8 JSON Lines: one operation per line, each line
ends with `\n`.

```json
{"lamport":12,"device":"3f9c1a2b7d4e8f01","time":1765716012345,"changes":[{"type":"addStroke","stroke":{...}}]}
```

| Field | Meaning |
| --- | --- |
| `lamport` | Lamport clock: 1 + the highest `lamport` this device had seen (in any log) when it wrote the operation |
| `device` | must equal the log's file name; operations that do not match are ignored |
| `time` | wall clock, milliseconds since 1970; informational only (e.g. "modified" in lists), never used for ordering |
| `changes` | list of changes applied together, atomically |
| `tables` | optional: changes to [tables](#changes-to-tables), applied with the others, after them |

### Operation order and merging

The operation id is `(lamport, device)`. Loading reads every log, sorts all
operations by `lamport`, then by `device` (byte order), and applies them in that
order to an empty document. Because the Lamport clock is advanced past every
operation a device has seen, an operation always sorts after everything its
author saw when it was made (causality), and concurrent operations get an
arbitrary but identical order on every device.

Every mutable property is a last-writer-wins register stamped with the id of the
operation that set it, so concurrent edits resolve the same way everywhere.

### Robustness

- A last line without a terminating `\n` (torn write, partially synced file) is
  ignored. Before appending, a writer that finds its log not ending in `\n`
  writes one first.
- A line that does not parse (for example a change type from a newer version) is
  skipped as a whole.
- A sync service that finds two versions of a log sets one aside. Syncthing calls it
  `<device>.sync-conflict-<date>-<time>-<machine>.jsonl`: it is read as part of the log
  of that device, which has precedence where both have a `lamport`. It is never written
  nor removed. Other files with names that are not a device's, such as those being
  received (`.syncthing.<name>.tmp`), are ignored.
- The files of a package can come in any order, also the manifest after the logs. Until
  it is there the package is not a notebook, but it has to be looked at again.
- Nothing is written to a package whose folder is gone.
- Entity ids are never reused; adding an entity that already exists is ignored.

### Entity ids

Pages, strokes, text boxes and tables are named after the operation that created them:
`<device>-<lamport>-<n>`, where `n` counts entities created by that operation
(0, 1, 2…). They are unique without coordination.

## Changes

`type` selects the change:

| `type` | Fields | Effect |
| --- | --- | --- |
| `setTitle` | `title` | sets the notebook title (register) |
| `setFolder` | `folder` | lists the notebook in a folder, `""` for none (register) |
| `setDeleted` | `deleted` | puts the notebook among the deleted ones since that time (milliseconds since 1970), or takes it back with 0 (register) |
| `setFavorite` | `favorite` | puts the notebook among the favorites, or takes it out (register) |
| `setCover` | `cover` | sets the cover shown in lists (register) |
| `addPage` | `page`, `template`, optional `position`, `paper`, `background`, `rotation` | creates a page, visible, with a template |
| `setPagePosition` | `page`, `position` | moves a page (register) |
| `setPagePaper` | `page`, `paper` | sets size, color and ruling spacing (register) |
| `setPageRotation` | `page`, `rotation` | shows the page turned clockwise by 0, 90, 180 or 270 degrees (register) |
| `setPageTemplate` | `page`, `template` | sets the page template (register) |
| `setPageVisible` | `page`, `visible` | hides (deletes) or restores a page (register). In total operation order, if a whole operation would hide the last visible page, that page stays visible |
| `addStroke` | `stroke` | creates a stroke, visible |
| `setStrokeVisible` | `stroke`, `visible` | hides (erases) or restores a stroke (register) |
| `addText` | `text` | creates a text box, visible |
| `setTextFrame` | `text` (its id), `frame` | moves, turns or resizes a text box (register) |
| `setTextContent` | `text` (its id), `content` | sets what is written in it and how it looks (register) |
| `setTextVisible` | `text`, `visible` | hides (deletes) or restores a text box (register) |

Folders are names, not directories: packages never move on disk, so filing a
notebook on one device can not clash with writing in it on another. A folder
exists as long as a notebook names it or the library lists it (see below).
`/` separates a folder from those inside it, as in `School/Physics`; the folders
a listed one is in exist too. Names have no spaces around them and are not empty.

A deleted notebook stays where it is, with everything in it, and is only shown
apart. It expires 30 days after `deleted`, or after the last change to its
content if that is later (another device may have written in it without knowing).
Then any device may remove the package, once it is sure to have read every log:
the app waits another day from when it first sees the notebook expired, and for
sync to have downloaded all of its logs.

Deleting a folder deletes the notebooks in it and stops listing it. They keep
their `folder`, so recovering one brings the folder back, with the color and the
symbol still in the library.

`cover` is `{"design": "seigaiha", "color": "#1f3f68", "label": "slip-round"}`:

- `design`: a design of `core/notation-core/src/cover.rs`, or `photo`; `""`
  shows the first page (the default). Readers also show the first page for a
  design they do not know.
  The motifs `rosette`, `waves`, `orbit` and `leaf` share six colors: `#135954`,
  `#b55334`, `#283f65`, `#766539`, `#62364c` and `#513120`. They write the title
  under the drawing (`plain`) unless another `label` is given.
- `color`, optional: one of the design's colors, by default its first.
- `automatic` is true only when the app chose the cover. Omit it for manual
  choices. When absent, keep the design even if the color is missing. A theme
  may substitute artwork for an automatic cover without changing the file.
  Older readers ignore this field and use the stored design and color.
- `label`, optional: how the title is shown: `label`, `plate`, `slip`, `band`,
  `plain` (on the cover itself) or `none`; the first three with rounded corners
  when `-round` is added. By default as the design prefers.
- `asset`, only for `photo`: a picture in the package, `assets/<id>.jpg`.

Covers are drawn, not stored: the notebook's `id` varies fibres, creases and
ink, so that every device draws the same paper for the same notebook.

`template` is one of `blank`, `lined`, `grid`, `dotted`, `genkoyoshi` (Japanese
manuscript paper) and `vertical` (lines for vertical writing).

`background` is `{"asset": "assets/<id>.pdf", "page": 0}`: a page of an
imported document drawn under the ink (page numbers start at 0).

`paper` is `{"width": 595, "height": 842, "color": "#ffffffff", "spacing": 0}`:
page size in points, paper color, and the spacing of the ruling in points
(0 = the template's default: 26 lined, 20 grid and dotted, 34 vertical; for
`genkoyoshi`, where it is the side of a square, whatever gives 20 squares a
column). Absent: A4 portrait, white.

`rotation` turns the page as a whole: imported document and ink. Nothing else
changes in the log: the paper size, and the coordinates of all strokes, also
those written later, are the ones of the page before turning. So a stroke
written on one device while another turns the page ends up where it was written.
On a page `w` × `h` turned by 90 degrees the stored point `(x, y)` is shown at
`(h − y, x)`, by 180 at `(w − x, h − y)`, by 270 at `(y, w − x)`; azimuths
grow by 1571, 3142 and 4712. Only the ruling is not turned: it is drawn
horizontally on the page as shown.

Pages are ordered by their position (a number; a page without one uses its
creation rank among all pages, which is how files from before page reordering
read), ties broken by the id of the creating operation. Moving or inserting a
page gives it a position between its new neighbours. Strokes on a
page are drawn in the order of the operations that created them (those of one
operation in its order), with all
highlighter strokes under all pen strokes.

Nothing is ever deleted from a log. Erasing hides a stroke. Erasing part of a
stroke hides it and adds the remaining pieces as new strokes in the same
operation. Undo and redo are ordinary operations that set registers back
(for example `setStrokeVisible` true/false), so they sync like any other edit.

### Stroke

```json
{
  "id": "3f9c1a2b7d4e8f01-12-0",
  "page": "3f9c1a2b7d4e8f01-1-0",
  "tool": "pen",
  "color": "#1c1c1eff",
  "width": 2.0,
  "points": [5012, 10233, 148, 1203, 785, 0,  5030, 10240, 152, 1201, 790, 4]
}
```

| Field | Meaning |
| --- | --- |
| `tool` | `pen` (felt-tip), `ballpoint`, `fountain`, `brush`, `pencil` or `highlighter`; readers that do not know a tool skip the operation |
| `color` | `#rrggbbaa` (highlighters use alpha < ff) |
| `width` | nominal width in points; for the pen the width at normal writing pressure |
| `dash` | optional: `dashed` or `dotted` (omitted when solid) |
| `pressure` | optional, highlighter only: `true` if the width follows pressure (omitted when false) |
| `nibTurned` | optional, fountain only: `true` if the nib is a quarter turn from its usual angle in stored coordinates, as when writing on a page turned by 90 or 270 degrees (omitted when false) |
| `points` | flat integer list, 6 integers per point (below) |

Coordinates are page points (1/72 inch), origin at the top-left corner of the
page before turning it (see `rotation`).

Point fields, in order:

| # | Field | Unit |
| --- | --- | --- |
| 0 | x | 1/100 point |
| 1 | y | 1/100 point |
| 2 | pressure | 1/1000 of the normalized force (0…1000) |
| 3 | altitude | milliradians (1571 = pencil perpendicular to the screen) |
| 4 | azimuth | milliradians |
| 5 | time | milliseconds since the first point of the stroke |

The stored points are the smoothed points (smoothing happens once, while
drawing), so rendering is a pure function of the stored data: the width at each
point comes from the tool, `width`, `pressure` and `altitude` (and, for
`fountain`, the stroke direction; for `brush`, the distance from the ends;
`pencil` opacity also follows pressure and tilt), and partial
erasing never changes the shape of what remains.

### Text box

```json
{
  "id": "3f9c1a2b7d4e8f01-14-0",
  "page": "3f9c1a2b7d4e8f01-1-0",
  "x": 6000, "y": 12000, "width": 23000, "height": 8400,
  "text": "Lens equation", "font": "serif", "size": 1400, "color": "#1c1c1eff"
}
```

Typed text. Text boxes are drawn over the paper, the
imported document and tables, under all ink, in the order they were created.

| Field | Meaning |
| --- | --- |
| `x`, `y` | where the text starts: the top-left corner of the box when `angle` is 0 |
| `width` | the text wraps at this width; the box is as high as the text needs |
| `height` | as laid out by the app that wrote it, for programs that do not lay it out |
| `angle` | optional: clockwise around `(x, y)`, in 1/100 degree, from 0 to 35999 |
| `text` | plain text, lines separated by `\n` |
| `font` | optional: `serif`, `rounded`, `monospaced` or the name of a font family; the system's interface font if absent or not installed |
| `size` | font size |
| `color` | `#rrggbbaa` |
| `align` | optional: `center` or `right`; by default the side where writing starts |
| `bold`, `italic`, `underline`, `strike` | optional: `true` |
| `spacing` | optional: height of the lines in percent of the font's own, by default 100 |
| `runs` | optional: parts of the text that look different (below) |
| `lists` | optional: for each line of `text`, in order, `bullet`, `number` or `""`; lines without one are not in a list |

A run is `{"length": 4, "bold": true}`: how many Unicode code points it covers,
and any of `font`, `size`, `color`, `bold`, `italic`, `underline` and `strike`
where they differ from those of the box (also `false`). Runs follow each other
from the start of the text, and what comes after the last one is as in the box.

The bullets and numbers of a list are not in the text: the app draws them, and
counts from 1 again after a line that is not numbered.

Lengths are in 1/100 point, coordinates in the page before turning it, like
those of strokes: a text box turns with its page, and one written upright on a
turned page has the opposite `angle`. `frame` of `setTextFrame` is made of `x`,
`y`, `width`, `height` and `angle`; `content` of `setTextContent` of the others.
So a text moved on one device and edited on another keeps both changes.

Text being typed is saved now and then, each time as a whole.

### Changes to tables

They are in `tables` of an operation, not in `changes`, because versions without tables skip an
operation with a change they do not know, but not one with a field they do not know. Here an
unknown change is skipped alone. The design is in [tables.md](tables.md).

| `type` | Fields | Effect |
| --- | --- | --- |
| `addTable` | `table` | creates a table, visible |
| `setTableFrame` | `table` (its id), `frame` | moves, turns or resizes it (register) |
| `setTableName` | `table`, `name` | names it (register) |
| `setTableSize` | `table`, `size` | size of its letters (register) |
| `setTableVisible` | `table`, `visible` | hides (deletes) or restores it (register) |
| `addLine` | `table`, `axis`, `line` | adds a row or a column (`axis` is `row` or `column`) |
| `setLinePosition` | `table`, `axis`, `line` (its id), `at` | moves it (register) |
| `setLineSize` | `table`, `axis`, `line`, `size` | its height or width (register) |
| `setLineRole` | `table`, `axis`, `line`, `role` | what it is for (register) |
| `setLineStyle` | `table`, `axis`, `line`, `style` | how the cells of a column look (register) |
| `setLineVisible` | `table`, `axis`, `line`, `visible` | hides (deletes) or restores it (register) |
| `setCell` | `table`, `row`, `column`, `content` | what is in a cell (register) |
| `setCellStyle` | `table`, `row`, `column`, `style` | how a cell looks; `null`: as its column (register) |

### Table

```json
{
  "id": "3f9c1a2b7d4e8f01-20-0",
  "page": "3f9c1a2b7d4e8f01-1-0",
  "x": 6000, "y": 12000, "name": "Costs", "size": 1200,
  "rows": [{"id": "0", "at": "000V", "size": 2400, "role": "header"}, {"id": "1", "at": "001V", "size": 2400}],
  "columns": [{"id": "0", "at": "000V", "size": 9000, "style": {"format": "currency"}}],
  "cells": [{"row": "1", "column": "0", "content": {"number": "12.50"}}]
}
```

| Field | Meaning |
| --- | --- |
| `x`, `y`, `angle`, `scale` | the frame: corner and optional angle as for text boxes, and optional thousandths by which all sizes are multiplied (1000) |
| `name` | what formulas call it. If two tables have the same, readers add ` (2)`, ` (3)`… to those created later |
| `size` | of the letters |
| `rows`, `columns` | lines: `id`, unique in the table among those of its kind, also deleted; `at`, compared byte by byte, then in order of creation; `size`; `role`, `header` or `footer`, if any; `style`, if any, for columns |
| `cells` | those with something in them when the table was made: `row`, `column`, `content`, `style` |

Headers are the first lines with that role, without others before; the footer goes from the first
visible line with that role after them to the end. The rest is the body.

Lines added later have ids like those of entities. `at` is made of the digits `0`-`9`, `A`-`Z`, `a`-`z`,
does not end with `0`, and can be as long as needed to fit between two others.

`content` is one of `"empty"`, `{"text": "…"}`, `{"number": "-1234.50"}` (as typed, with a point; also
`"22%"`), `{"date": "2026-12-28"}`, `{"formula": "…"}` and `{"draft": {"text": "=SOMMA(", "error": "syntax"}}`,
a formula that was not understood, as typed.

`style` has any of `format` (`number`, `currency` for euro, `percent`, `date`, `text`), `decimals`, `align`
(`left`, `center`, `right`) and `bold`.

A formula is in English, with a point for decimals and commas between arguments. A reference is
`[table|columns|rows]`: the table by id, empty if it is that of the formula; columns and rows as one id,
two (`a:b`), or `*` for the body. `$` before an id means that it stays the same when the formula is
filled into other cells: `SUM([|3|$1:4])*1.22`. Results are not in the file.

## Recognized text: `recognized/<device>.jsonl`

Not every device can recognize text. One that can leaves what it read in the notebook,
for the search of the others (`core/notation-core/src/recognized.rs`); on the Mac the
service does it. These logs are append-only with one writer each, like those in `ops/`,
but they are no part of the content: without them nothing is lost, and whoever does not
search does not read them. Secure notebooks have none.

```json
{"type":"line","key":9843120984312,"languages":["it-IT","en-US"],"readings":[{"text":"Lens equation","words":[0,4,600,1200,310,140,5,8,940,1195,620,150],"lines":[0]}]}
{"type":"scan","asset":"assets/<uuid>.pdf","page":0,"turns":1,"reading":{"text":"…","words":[],"lines":[]}}
```

| Field | Meaning |
| --- | --- |
| `key` | the line of handwriting: a number of 64 bits without sign made of the ids of its strokes and the turns of the page (`writing.rs`). Strokes never change, so a line written further, or partly erased, has another key |
| `languages` | those looked for; a device reads a line again if they change, and then its last text counts |
| `readings` | different guesses, the best first; none if nothing was recognized |
| `asset`, `page`, `turns` | a page of an imported document that has no text of its own, shown with that many clockwise quarter turns |
| `text` | what was read, its lines joined by spaces |
| `words` | six numbers per word: offset and length in `text`, in units of UTF-16, then x, y, width and height in tenths of a point from the top-left corner of the page as shown (for a scan, of the page of the document) |
| `lines` | offset in `text` of each line |

A device does not write what is there already, whoever read it. Lines that do not parse
are skipped, and files set aside by Syncthing are read, as for the other logs.

## Writing

The app appends its pending operations after each stroke or eraser gesture
(debounced), inside a coordinated write on its own log. Other devices' logs are
re-read when the file system reports a change in the package (file presenter),
and also when a notebook is opened.

## Joining two copies

The same notebook (same `id` in the manifest) can be in two places, after a copy or
when a sync service set a version of it aside. A copy is joined with the other by

- adding the files that are missing: assets are written once, so those present in
  both are the same;
- adding to each log, also those of recognized text, the lines it does not have.

A device has one log, so its two copies normally differ only in length. If they
have different operations with the same Lamport time, the device wrote to both
separately: they are not joined and both stay as they are.

A package on its way to a new place is written as `.<name>.partial` and renamed when
complete. Hidden files are not part of a notebook.

### Two folders kept the same

Devices reached by different sync services can share notebooks through one that sees the
folders of both (`core/notation-core/src/bridge.rs`). It joins each notebook in both
directions, as above, whenever a file changes. Every log keeps one writer: where it is
written, the other folder never has more of it.

One folder is the main one. A notebook that was in both and is missing from the main one
for an hour is taken out of the other, unless it was written in there meanwhile: then it
comes back. One missing from the other is put there again. Nothing is taken out while the
main folder has no notebooks at all.

Secure notebooks are brought as they are, encrypted: no key is needed. The notebook that
one was made of (`replaces` in its manifest) does not wait for an hour, and does not come
back: it is removed from the other folder as soon as both have the new one, with every
operation and document of the old. The bridge checks operation digests per device
and number and compares the decrypted document bytes. When locked, verification
and cleanup wait for unlock. A plaintext original may remain on disk until then. Made secure in the other
folder, the old one is taken out of the main one too. If something was written in the old
one since, with a number higher than in `last`, it is a notebook like any other. Those made
secure by versions that did not write `replaces` wait for the hour.

## Compatibility rules

- New change types may be added in a later minor revision; older readers skip
  operations they cannot parse.
- A change in the meaning of existing fields requires a new `version` in the
  manifest.

## Library: `library/<device>.jsonl`

What belongs to the whole collection is kept beside the notebooks, in the
directory `library`: one append-only log per device, written, merged and read
like those of a notebook (`core/notation-core/src/library.rs`). Without it
nothing is lost but empty folders, colors and symbols.

| `type` | Fields | Effect |
| --- | --- | --- |
| `setFolderListed` | `folder`, `listed` | lists a folder even when it is empty, or stops doing so (register) |
| `setFolderStyle` | `folder`, `color`, `symbol` | how the folder is shown (register) |

- `folder`: its path. Renaming a folder lists the new path, stops listing the old
  one and files its notebooks again; a notebook filed under the old name
  meanwhile on another device keeps that folder in existence.
- `color`: `#rrggbb`; `""` for the app's own.
- `symbol`: `book`, `school`, `science`, `math`, `language`, `history`, `music`,
  `art`, `work`, `home`, `travel`, `idea`, `heart`, `star`, `code`, `sport`,
  `health`, `food`, `money`, `archive`,
  `calendar`, `tasks`, `clock`, `flag`, `bookmark`, `camera`, `film`, `computer`, `mail`, `chat`,
  `mountains`, `sun`, `weather`, `nature`, `location`, `car`, `coffee`, `gift`, `tools`, `chart`, `motocross`,
  `homeAssistant`, `wifi`, `bolt`, `gear`, `key`,
  `shield`, `network`, `phone`, `headphones`, `games`,
  `people`, `pets`, `shopping`, `tag`, `documents`,
  `drawing`, `bell`, `moon`, `flame` or `bike`; `""` for none, as for unknown ones.

## Secure notebooks

A secure notebook is a package with `version` 2 or 3 and `secure` true in its
manifest. Its pages, texts, documents and photos are encrypted. What a list of
notebooks shows is also written in clear, for a locked notebook to stay in its place
with a padlock: the title, folder and cover, and whether it is a favorite or deleted.
Its id, its dates and the sizes and number of its operations and documents can be
seen too. It works without any service: the
password alone opens it, on any system. The implementation is
`core/notation-core/src/vault.rs`.

Binary values are in standard Base64 with padding. **Sealed** means encrypted
with XChaCha20-Poly1305: a random nonce of 24 bytes, then the ciphertext with its
tag. The additional data given for each is not stored, and binds it to its place.

### Keys

- A **vault** is made when a password is first chosen: a random id (16 hex
  digits) and a random key of 32 bytes. Its notebooks open with one password.
- Every notebook has its own random key of 32 bytes.

`lock.json`, beside the manifest, carries both, sealed:

```json
{
  "vault": "eb9123fbc3df3924",
  "revision": 1798040173409,
  "kdf": { "name": "argon2id", "memory": 65536, "passes": 3, "lanes": 1, "salt": "…" },
  "vaultKey": "…",
  "proof": "…",
  "notebookKey": "…"
}
```

| Field | Meaning |
| --- | --- |
| `revision` | when the password was set, milliseconds since 1970, always greater than the one before |
| `kdf` | Argon2id (version 0x13), `memory` in KiB; makes a key of 32 bytes of the password, in UTF-8 and Unicode normalization form C. Readers refuse more than 256 MiB, 8 passes or 8 lanes |
| `vaultKey` | key of the vault sealed with the key made of the password; additional data `notation-vault:<vault>` |
| `proof` | nothing, sealed with the key of the vault; additional data `notation-lock:<vault>:<revision>:<name>:<memory>:<passes>:<lanes>:<salt>:<vaultKey>` |
| `notebookKey` | key of the notebook sealed with that of the vault; additional data `notation-notebook:<id>` |

This is the one file that is written again. A new password seals the same vault
key again, with a higher `revision`; every notebook of the vault takes it, at once
or when it is next seen by a device where the vault is unlocked. Only a lock whose
`proof` is right is copied to others. Of two copies of a lock, for the same vault
and with the same `notebookKey`, the one with the higher `revision` is kept.
Whoever has an old copy of a notebook can still open that copy with the old
password. The password change does not revoke a previously copied vault key.
A saved lock and its old password can still give access to later edits encrypted
under the same keys.

### Offline key rotation

Use the `rotate` tool for an independent set of keys. Stop editing and syncing,
download all packages, and back up the library first. Use a new destination outside
both synced folders. Build from the repository root:

```sh
export CARGO_TARGET_DIR="$HOME/.cache/build/notation/cargo"
cargo build --locked --manifest-path core/Cargo.toml --example rotate
```

Pipe the current password and the new password from a password manager into
`"$CARGO_TARGET_DIR/debug/examples/rotate" OUTPUT_DIR BOOK1.notation BOOK2.notation`.
Supply each password as one NFC-normalized UTF-8 line. Never pass passwords
as command arguments. Include all the secure notebooks of one vault in a run.
The tool creates a new vault and new notebook IDs and keys. It checks each
copy and prints the file mapping. It leaves the source packages untouched.
If it stops early, keep the originals and retry with a new output directory.
Open the copies with the new password, check the contents, and move only the
verified copies into use on all devices. Edits to the originals still use the
old keys. Old backups retain their original protection.

### Without the password

A notebook can be made secure while its vault is locked: the password is needed only
to open it. For this a vault has a pair of X25519 keys. The secret one is
BLAKE2b-256 of `notation-vault-pair:` followed by the key of the vault. A device keeps
the public one in its own settings, once the vault was unlocked there; it is never
taken from a file, that others could have written.

Such a notebook has `version` 3, and its `lock.json` one more field, `sender`: a public
key made for this notebook alone, whose secret half is forgotten. `notebookKey` is then
sealed, with the same additional data, not with the key of the vault but with
BLAKE2b-256 of `notation-sender:`, the X25519 secret the two pairs share, `sender` and
the public key of the vault (32 bytes each). A shared secret of all zeros is refused.

### Contents

A line of a log is `{"lamport":12,"sealed":"…","listed":[…]}`, where the sealed text is
the line it would be in a notebook that is not secure, with additional data
`notation-op:<device>:<lamport>`. Copies can be joined without the key. `listed`, absent
if empty, repeats in clear those of its changes that are of type `setTitle`,
`setFolder`, `setCover`, `setFavorite` or `setDeleted`. With the key, only the sealed
text counts.

These can be changed while the notebook is locked: the line is then
`{"lamport":13,"time":1798040173409,"listed":[…]}`, not sealed. Changes of any other type
in `listed` are ignored, as are lines with neither field and sealed ones that do not
open. So whoever can write in the folder can rename, move or delete a secure notebook,
like any other file, but not change what is inside.

Older versions wrote no `listed`. When such a notebook is unlocked, an operation with
all five is added; its time is that of the last change, so its date stays the same.

A file in `assets/` is `NTSEAL1\n`, 16 random bytes, then the document in parts of
1 MiB (the last can be shorter), each followed by its tag of 16 bytes. The nonce
of a part is the 16 bytes, the number of the part (32 bits, big-endian, from 0),
three zeros, and 1 for the last part or else 0. The additional data is the path in
the package, such as `assets/<uuid>.pdf`.

A notebook becomes secure, or stops being so, as a new package with a new id; the
old one is removed once the new one has been read and compared. A package with a
`lock.json` whose manifest does not say `secure` is refused, not written in clear.


### Log size limit

Readers, appenders and log merges enforce a 128 MiB limit per device log.
If a log exceeds the limit, preserve the entire package for recovery.
The Linux bulk unlock tries up to eight notebook vaults per request plus
the saved lock. Select an individual notebook to open another vault.
