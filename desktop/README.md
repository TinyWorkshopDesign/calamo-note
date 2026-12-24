# Notation for Linux

The app for Wayland (and X11) desktops, on the same core as the Apple app: the ink,
the covers and the files are the same. Window and pen with `winit`, drawing with
`wgpu` (Vulkan, or OpenGL where there is none), interface with `egui`.

## Installing

    desktop/install.sh

It needs Rust (1.92 or later), and a C compiler for linking: on Arch Linux
`sudo pacman -S --needed rust base-devel`, and the Vulkan driver of the graphics card
(`vulkan-intel`, `vulkan-radeon`…). It installs for the user only, in `~/.local`.

## What it does

- Shows the notebooks of a folder, in folders and with their covers. The folder is
  chosen the first time, and can be the one other devices use, kept in sync by any
  service that syncs files, such as Syncthing. It is looked at every 2 seconds.
- Opens notebooks, draws paper, ink and text boxes; writes with the four pens, the
  pencil and the highlighter; erases parts of strokes or whole ones; undoes and redoes;
  adds, turns and deletes pages; makes notebooks and renames them.
- Not yet: imported documents (PDF), writing text boxes, the lasso, secure notebooks,
  search, moving and deleting notebooks, choosing covers and papers, photo covers.

| | |
| --- | --- |
| Pen | writes; its other end, or its point with a button held, erases |
| Mouse | writes; the middle button drags the page, the right one opens its menu |
| Fingers | one moves the page, two zoom. Ignored while the pen is near |
| Wheel, touchpad | scroll; with Ctrl, or two fingers apart, zoom |
| Held still at the end of a stroke | makes it a clean shape |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo |
| Ctrl +, Ctrl −, Ctrl 0 | zoom, whole width |
| P, B, H, E | pen, pencil, highlighter, eraser |
| Page Up, Page Down, Home, End, arrows | move |
| Ctrl+W | back to the list |

The tool in use shows its other options when it is chosen again.

Settings are in `~/.config/notation/settings.json`. `device` in it names the logs this
computer writes. On another computer, told by `/etc/machine-id`, copied settings get a new one.

## Code

| | |
| --- | --- |
| `window.rs` | the window, and pens, fingers and keys as the system tells them |
| `app.rs` | what is open and where pointers go: the page or the interface; each frame |
| `canvas.rs` | an open notebook: view, writing, erasing, saving, what to draw |
| `gfx.rs`, `ink.wgsl` | meshes of the core drawn with wgpu |
| `library.rs` | a thread that reads the folder and draws covers |
| `covers.rs` | covers in the list, with their titles |
| `ui.rs`, `icons.rs`, `fonts.rs` | the interface, with the fonts of the system |
| `lang.rs` | texts, from the catalog in `apple/Localization` |
| `picture.rs` | the app without a window, for tests |

`winit` is a beta because 0.31 is the first version that reads pens on Wayland.

### Trying it

    notation --pen

prints the graphics card in use, and everything the pen and the touch screen say.

    notation --config /tmp/settings --library /tmp/notebooks --picture out.png \
      --do "key Ctrl+N; pen 300,300,0.1 600,340,0.9; eraser 450,250 450,400"

draws the app in a file after doing that, without a window: see `picture.rs`. Use another
`--config` for tests, so that they do not touch the real settings. It works on a Mac
too, where the app also opens in a window for development.
