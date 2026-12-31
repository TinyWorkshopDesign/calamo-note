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
    "Pen": "pen", "Felt": "felt", "Pencil": "pencil", "Highlighter": "highlighter", "Eraser": "eraser", "Lasso": "lasso", "Text": "text", "Table": "table",
    "Select": "select", "Ruler": "ruler", "Undo": "undo", "Redo": "redo", "Search": "search", "Pages": "sidebar",
    "Grid": "thumbnails", "AddPage": "add-page", "Back": "back", "Customize": "customize", "Grip": "grip", "Cover": "cover",
    "HomeAssistant": "home-assistant",
    "FolderBack": "folder-back", "FolderRear": "folder-rear", "FolderPaper": "folder-paper",
    "FolderFront": "folder-front", "FolderLip": "folder-lip",
}

def write_set(out, file, template):
    out.mkdir(exist_ok=True)
    shutil.copyfile(file, out / f"{out.stem}.svg")
    contents = {
        "images": [{"filename": f"{out.stem}.svg", "idiom": "universal"}],
        "info": {"author": "xcode", "version": 1},
        "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template" if template else "original"},
    }
    (out / "Contents.json").write_text(json.dumps(contents, indent=2) + "\n")


for name, file in GLYPHS.items():
    write_set(CATALOG / f"Glyph{name}.imageset", ART / f"icons/{file}.svg", template=True)

# Artwork of the Leonardo theme.
write_set(CATALOG / "LeonardoCover.imageset", ART / "covers/leonardo.svg", template=False)
write_set(CATALOG / "LeonardoCoverMini.imageset", ART / "covers/leonardo-mini.svg", template=False)

for name, file in {"light": "apple", "dark": "apple-dark", "tinted": "apple-tinted"}.items():
    shutil.copyfile(ART / f"app/{file}.png", CATALOG / f"AppIcon.appiconset/{name}.png")
    if name != "tinted":
        subprocess.run(["sips", "-Z", "256", ART / f"app/{file}.png", "--out", CATALOG / f"AppIconPreview.imageset/{name}.png"],
                       check=True, stdout=subprocess.DEVNULL)
