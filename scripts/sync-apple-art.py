#!/usr/bin/env python3
"""Copies the shared drawings of assets/calamo-v2 into the asset catalog of the Apple app:
the template icons as they are, and the Nib app icon with its previews. Run it after they change."""
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ART = ROOT / "assets/calamo-v2"
CATALOG = ROOT / "apple/Notation/Assets.xcassets"

# Asset name in the app: file of the shared icons.
GLYPHS = {
    "Pen": "pen", "Pencil": "pencil", "Highlighter": "highlighter", "Eraser": "eraser", "Lasso": "lasso", "Text": "text",
    "Select": "select", "Ruler": "ruler", "Undo": "undo", "Redo": "redo", "Search": "search", "Pages": "sidebar",
    "Grid": "thumbnails", "AddPage": "add-page", "Back": "back", "Customize": "customize", "Grip": "grip", "Cover": "cover",
    "Folder": "folder", "FolderOpen": "folder-open", "FolderSelected": "folder-selected", "FolderFull": "folder-full",
}

for name, file in GLYPHS.items():
    out = CATALOG / f"Glyph{name}.imageset"
    out.mkdir(exist_ok=True)
    shutil.copyfile(ART / f"icons/{file}.svg", out / f"Glyph{name}.svg")
    contents = {
        "images": [{"filename": f"Glyph{name}.svg", "idiom": "universal"}],
        "info": {"author": "xcode", "version": 1},
        "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template"},
    }
    (out / "Contents.json").write_text(json.dumps(contents, indent=2) + "\n")

for name, file in {"light": "apple", "dark": "apple-dark", "tinted": "apple-tinted"}.items():
    shutil.copyfile(ART / f"app/{file}.png", CATALOG / f"AppIcon.appiconset/{name}.png")
    if name != "tinted":
        subprocess.run(["sips", "-Z", "256", ART / f"app/{file}.png", "--out", CATALOG / f"AppIconPreview.imageset/{name}.png"],
                       check=True, stdout=subprocess.DEVNULL)
