# Calamo Note for Linux

The app for Wayland (and X11) desktops, on the same core as the Apple app: the ink,
the covers and the files are the same. Window and pen with `winit`, drawing with
`wgpu` (Vulkan, or OpenGL where there is none), interface with `egui`.

## Installing

    desktop/install.sh

It needs Rust (1.92 or later), and a C compiler for linking: on Arch Linux
`sudo pacman -S --needed rust base-devel`, and the Vulkan driver of the graphics card
(`vulkan-intel`, `vulkan-radeon`…). It installs for the user only, in `~/.local`.

## Updates

The app checks GitHub Releases once a day for a newer version (enabled by default; can be
turned off or triggered manually in Settings › Updates) and shows a dismissible banner in
the library when one is available. Only the version check uses the network; your notebooks
never leave your devices.

For automatic local rebuilds and installation:

    scripts/update.sh on

From then on a timer of systemd looks every three hours for a newer version, builds it
here and installs it as `install.sh` does; what is open goes on with the old one until it
is closed. `now` looks at once, `off` stops it, `status` says how it is.

Only tags signed with the release key are taken. `scripts/release.sh` makes the key, once,
and then publishes a version; the key is on the computer of who publishes, not on GitHub.
`scripts/test-update.sh` tries all this without installing anything.

## Search privacy

The library search keeps extracted PDF text in memory during the search.
Starting the app removes the JSON indexes written by earlier versions in
`$XDG_CACHE_HOME/notation/document-text-1` (normally under `~/.cache`).
Secure notebooks are searched by title only in the library.

## What it does

- Shows the notebooks of a folder, with their covers. The folder is chosen the first
  time, and can be the one other devices use, kept in sync by any service that syncs
  files, such as Syncthing. It is looked at every 2 seconds.
- The library begins with the page to go on writing on: that of the notebook last used, as
  it was left. Of a secure notebook only the cover is shown, with its padlock.
- The sidebar: all notebooks (with the folders last used), Search, Recents, Favorites, the
  folders (two levels, each with its color and symbol, closed or open), Secure Notes and
  Recently Deleted. On a narrow window the same places are in a menu.
- Notebooks: made with a title, a cover and a paper; renamed, given another cover, added
  to favorites, moved to a folder, made secure, deleted. Deleted ones stay 30 days in
  Recently Deleted, where they are recovered (with their folder) or removed for good.
  Their menu opens with the right button; Select chooses several at once.
- Folders: made, inside one another, renamed, colored, moved, deleted with what is in them.
- Sorting by last change, creation or title.
- Opens notebooks, draws paper, ink and text boxes; writes with the four pens, the
  pencil and the highlighter; erases parts of strokes or whole ones; undoes and redoes;
  adds, duplicates, turns and deletes pages.
- Text boxes (T): written where the page is touched, in a font, size, color, bold,
  italic, underlined, struck, aligned and spaced as chosen, for all of a box or the
  letters selected. Touched again, a box is edited.
- Tables (G): drawn on the page, or made with *New Table* by their size; the right button on
  one opens it with any tool. Typing takes the place of what is in a cell, Enter goes down,
  Tab to the right, Esc leaves it as it was. The bar over the pages has what is written:
  after `=` a formula, with 15 functions and cells taken with a click or a drag from any
  table of any page, each in its color. An error says where it comes from. Formats, bold,
  alignment, headers and totals are in the options with the tools; the rest is in the menus
  of the right button, of the letters and numbers around the table, and of its name.
  The round handle moves a table with what is drawn on it; clicked, it selects all of it, with
  dots to resize. *Add Row* and the plus add lines, more of them if dragged; letters and
  numbers are dragged to move lines, their borders to size them; the yellow dot goes on with
  what is selected. Tables under one that grows make room. Cells and tables are cut, copied and
  pasted also on another page, inside the app. Numbers and dates are written as the
  country of the system does (`LC_NUMERIC`, `LC_TIME`).
  Not there yet: cells do not go to the clipboard of the system, nor come from it, and what
  is written by hand does not become text in a cell. Tables were tried on Linux in a window
  of X11 with software drawing on ARM; not yet on Wayland, on x86_64, on a graphics card, or
  with a real pen and touch screen.
- The lasso (L): chooses ink and text boxes by drawing around them, or one by touching
  it; what is chosen is moved, scaled from a corner, turned, recolored, cut, copied,
  duplicated, pasted or deleted, from the bar over it or the right button.
- Beside the pages, the cover and then each page small: a click goes there, the right
  button has the rest. The button near Back, or F9, hides them. In a window narrower than
  720 points they open over the page.
- The cover, first of them, is changed there: title, color, motif and how the title is
  written. The same from the menu of a notebook in the list.
- The tools are on one of the four edges of the window. The six dots drag them to another;
  clicked, or with Tab and Enter, they ask for it, as ⋯ › Move Tools does. The edge is remembered.
- All Pages: the pages small, to go to one, add, duplicate, turn, move or delete it.
- Paper for each page (⋯ › Paper…): template, spacing, size, orientation and color,
  for that page or all of them.
- Documents (PDF): imported as new notebooks (⋯ › Import PDF…, in the list), or put after the page
  in sight (⋯ › Insert PDF…); their pages are drawn under the ink, as sharp as the zoom,
  and can be turned.
- Export (⋯): the notebook as a PDF, where imported pages stay as they were and text
  boxes and tables stay text, or the page in sight as a PNG.
- Search (Ctrl+F, the magnifier): in a notebook, its text boxes, tables, documents and
  handwriting, with the results marked on the pages and listed; in the list, titles and
  contents of all notebooks, with a picture of each page found, which opens it. Of secure
  ones only titles are searched, and only the cover is shown.
  Case and accents do not count.
  Handwriting and scans are read by a Mac, with Always Ready on in its settings, that has
  the same notebooks: the text comes with them. The bar says how many pages nobody has read yet.
- Settings (at the bottom of the sidebar, or Ctrl+,): the folder of the notebooks, which can be copied to
  another one; the password of secure notes, the time after which they lock once the
  window is left; the theme and the icon of the app; the fonts of the interface and
  of the folders.
- Themes: System, Apple Light and Dark, Gruvbox, Catppuccin, Nord, Tokyo Night, Everforest
  and Leonardo. System is as the desktop: with Omarchy, the colors are made of those of the
  theme in use, and change with it while the app is open; elsewhere it is light or dark as
  `gsettings` says. With Leonardo, titles have serifs and pen and pencil start from sepia.
  White paper looks warm on screen. Custom colors, documents, exports and existing
  strokes stay unchanged. Only covers marked `automatic: true` show the winch in this
  theme. The stored design and color stay the same. Older covers keep their original
  appearance even when the file omits the color.
- The icon: one of seven drawings, light, dark or in the colors of the theme.
- Fonts: about twenty, of different kinds, each written in itself. Those installed are
  listed if they can write the languages of the app, one of each design; some that have
  character come with the app (`fonts/`, Apache License 2.0). In a notebook, text in a
  font another device does not have is shown there in the font of its system.
- Secure notebooks: encrypted with that password, made so from their menu. They stay in
  their folders with a padlock, and the password is asked for only to open them or to
  take the protection away. Secure Notes lists them all: they stay unlocked while it is
  shown, and lock when it is left, or when one opened from another place is closed.
- The menu of a notebook (⋯): shape recognition, the tip under the pointer, writing with
  one finger (two then scroll and zoom, and a second one soon after the first takes back
  what that one did), back to the last pen after erasing.
- Narrow and short windows, as those side by side: colors and sizes go in the menu of the
  tool, what does not fit scrolls, and what has no button is in ⋯; the list has what is used less in one menu; menus and
  sheets scroll, with their buttons always in sight. When the window changes size the page
  stays where it was, and the cursor of a text being written stays in sight.
- Not yet: assistants, files
  dropped on the window, dragging notebooks onto folders, photo covers, lists in text
  boxes, the system clipboard.

| | |
| --- | --- |
| Pen | writes; its other end, or its point with a button held, erases |
| Mouse | writes; the middle button drags the page, the right one opens its menu |
| Fingers | one moves the page, two zoom. A tap of two undoes, of three redoes; with the text tool, a tap of one writes there. Ignored while the pen is near |
| Wheel, touchpad | scroll; with Ctrl, or two fingers apart, zoom |
| Held still at the end of a stroke | makes it a clean shape |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo |
| Ctrl +, Ctrl −, Ctrl 0 | zoom, whole width |
| P, B, H, E, L, T, G | pen, pencil, highlighter, eraser, lasso, text, tables |
| Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+D | copy, cut, paste (where the pointer is), duplicate what the lasso chose |
| Ctrl+A | choose all of the page |
| Delete, Backspace | delete what the lasso chose |
| Ctrl+B, Ctrl+I, Ctrl+U | bold, italic, underlined, while writing text |
| In a table: Enter, Tab, arrows | the cell below, to the right, beside; with Shift backwards, or more cells selected |
| In a table: F2, `=`, Esc | writes in what is there, writes a formula, leaves the cell as it was |
| In a table: Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Shift+V, Ctrl+A | copy, cut, paste cells, paste only values, the whole table |
| Ctrl+F, Ctrl+Shift+F | search, in the notebook or in the list; in all notebooks |
| Ctrl+Shift+arrows | the tools on that edge |
| F9 | shows or hides the cover and the pages |
| Enter, Shift+Enter, Ctrl+G | next or previous result |
| Page Up, Page Down, Home, End, arrows | move |
| Ctrl+N | new notebook, in the place shown |
| Escape | stops writing text, choosing with the lasso, searching, or choosing several in the list; then back to the list, and to the library |
| Ctrl+W | back to the list |
| Ctrl+, | settings |

The tool in use shows its other options when it is chosen again.

Settings are in `~/.config/notation/settings.json`. `device` in it names the logs this
computer writes. On another computer, told by `/etc/machine-id`, copied settings get a new one.

## Code

| | |
| --- | --- |
| `window.rs` | the window, and pens, fingers and keys as the system tells them |
| `app.rs` | what is open and where pointers go: the page or the interface; each frame |
| `canvas.rs` | an open notebook: view, writing, erasing, the lasso, saving, what to draw |
| `tables.rs`, `canvas/tables.rs`, `table_ui.rs` | tables: where their parts are and how they are drawn; the one in use, with keys and pointers; its bar, options and menus |
| `theme.rs` | the colors: of the theme chosen, or of that of the desktop |
| `app_icon.rs` | the icon among those of the other apps |
| `fonts.rs`, `fonts/` | the fonts to choose from, and those that come with the app |
| `texts.rs` | text boxes: letters with their looks, and laying them out |
| `page_ui.rs` | over the pages: text boxes, the bar of what is chosen, menus, All Pages, Paper |
| `pdf.rs` | imported documents: sizes, pictures of their pages, their text (`hayro`) |
| `export.rs`, `files.rs` | pages as PDF (`krilla`) or PNG; the dialogs of files |
| `search.rs`, `search_ui.rs` | searching a notebook, and its bar |
| `written.rs` | finding text in handwriting and scans, as another device read them |
| `library_search.rs` | searching all notebooks, apart from the window |
| `gfx.rs`, `ink.wgsl` | meshes of the core and pictures of pages drawn with wgpu |
| `library.rs` | a thread that reads the folder and draws covers; copying it elsewhere |
| `folders.rs` | folders: names, levels, and what changing or deleting one does |
| `actions.rs` | what is done to notebooks and folders from the list, recents |
| `library_ui.rs` | the list: sidebar, places, cards, their menus, choosing several |
| `dialogs.rs` | sheets over the list: new notebook, cover, folder, questions |
| `secure.rs` | the password of secure notes, unlocking and locking |
| `settings.rs` | the window of the settings, and the questions it asks |
| `updates.rs` | in-app update check against GitHub Releases |
| `covers.rs` | covers in the list, with their titles, and pages for the search and to go on |
| `cover_art.rs` | covers with a motif when small, and the winch of the theme Leonardo |
| `home.rs` | the page to go on with, and the search of all notebooks |
| `desk.rs` | around an open notebook: header, pages at the side, tools, keys |
| `thumbs.rs` | the pages of the open notebook, small |
| `ui.rs`, `icons.rs` | the interface; the icons are in `assets/calamo-v2`, shared with the Apple app |
| `lang.rs` | texts, from the catalog in `apple/Localization` |
| `picture.rs` | the app without a window, for tests |

`winit` is a beta because 0.31 is the first version that reads pens on Wayland.

### Trying it

    notation --pen

prints the graphics card in use, and everything the pen and the touch screen say.

    notation --config /tmp/settings --library /tmp/notebooks --picture out.png \
      --do "key Ctrl+N; key Enter; pen 300,300,0.1 600,340,0.9; eraser 450,250 450,400"

draws the app in a file after doing that, without a window: see `picture.rs`. Use another
`--config` for tests, so that they do not touch the real settings. It works on a Mac
too, where the app also opens in a window for development.
