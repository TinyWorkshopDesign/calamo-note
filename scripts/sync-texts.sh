#!/bin/sh
# Brings the texts found by the compiler into the catalogs of apple/Localization, and lists
# those that are not translated yet.
#   scripts/sync-texts.sh <derived data folder>...
# Give it the builds for all the systems, just made: a text used by none of them is marked stale.
set -eu
[ $# -gt 0 ] || { sed -n '4p' "$0"; exit 1; }
catalogs="$(cd "$(dirname "$0")/../apple/Localization" && pwd)"
list="$(mktemp)"
trap 'rm -f "$list"' EXIT
for folder in "$@"; do
    find "$folder/Build/Intermediates.noindex" -name '*.stringsdata' -path '*/Debug-*' >> "$list"
done
[ -s "$list" ] || { echo "No texts there: build first."; exit 1; }
tr '\n' '\0' < "$list" | xargs -0 xcrun xcstringstool sync "$catalogs"/*.xcstrings --stringsdata
python3 - "$catalogs" <<'PY'
import glob, json, sys
for path in sorted(glob.glob(sys.argv[1] + "/*.xcstrings")):
    name = path.rsplit("/", 1)[1]
    texts = json.load(open(path, encoding="utf-8"))["strings"]
    languages = {l for t in texts.values() for l in t.get("localizations", {})} - {"en"}
    for key, text in texts.items():
        if text.get("extractionState") == "stale":
            print(f"{name}: no longer used: {key!r}")
        elif text.get("shouldTranslate", True):
            for language in sorted(languages - set(text.get("localizations", {}))):
                print(f"{name}: not in {language}: {key!r}")
PY
