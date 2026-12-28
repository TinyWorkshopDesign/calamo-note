"""What the notebooks of PencilInputTests were left with. The arguments are the caches folder of the app and the run."""
import glob
import json
import math
import sys


def visible(name):
    """Lengths of the strokes in view, in page points."""
    strokes, hidden = [], {}
    for path in glob.glob(f"{sys.argv[1]}/**/*{sys.argv[2]}-{name}/**/ops/*.jsonl", recursive=True):
        for line in open(path):
            for change in json.loads(line)["changes"]:
                if change["type"] == "addStroke":
                    strokes.append(change["stroke"])
                elif change["type"] == "setStrokeVisible":
                    hidden[change["stroke"]] = not change["visible"]
    lengths = []
    for s in strokes:
        if not hidden.get(s["id"]):
            p = [(x / 100, y / 100) for x, y in zip(s["points"][::6], s["points"][1::6])]
            lengths.append(round(sum(math.dist(a, b) for a, b in zip(p, p[1:])), 1))
    return lengths


found = {name: visible(name) for name in ["normal", "taken", "left", "lost", "ruler", "edge", "eraser", "undo", "finger"]}
for name, lengths in found.items():
    print(f"{name}: {lengths}")
whole = min(found["normal"], default=0)
failed = [what for ok, what in [
    (len(found["normal"]) == 2 and whole > 50, "normal: two whole lines"),
    (len(found["taken"]) == 2 and min(found["taken"]) > whole * 0.95, "taken from the view: the lines go on"),
    (len(found["undo"]) == 1 and found["undo"][0] > whole * 0.95, "undo takes back the last whole line"),
    (len(found["finger"]) == 2 and min(found["finger"]) > whole * 0.9, "fingers still draw"),
    (len(found["ruler"]) == 1 and found["ruler"][0] > whole * 0.95, "taken from the view on the ruler: the line goes on"),
    (0 < sum(found["eraser"]) < whole * 1.1, "taken from the view: the eraser goes on"),
    (len(found["left"]) == 2 and 0 < max(found["left"]) < whole * 0.7, "leaving the app: the lines end there, and are kept"),
    (len(found["lost"]) == 2 and 0 < max(found["lost"]) < whole * 0.7, "taken from the recognizer too: what came is kept"),
    (len(found["edge"]) == 1 and 0 < found["edge"][0] < whole * 0.4, "from the edge of the screen: the system gesture wins"),
] if not ok]
print("PencilInput:", "FAILED " + "; ".join(failed) if failed else "all checks passed")
sys.exit(bool(failed))
