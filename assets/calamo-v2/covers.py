"""Generate cover references at core scale. No font or runtime dependencies."""
from pathlib import Path
from html import escape

ROOT = Path(__file__).parent / "covers"
COLORS = dict(petrol="#135954", earth="#b55334", navy="#283f65",
              olive="#766539", plum="#62364c", walnut="#513120")
MOTIFS = ("rosette", "waves", "orbit", "leaf")


def motif(name, mini):
    paths = []
    for j in range(0, 15, 3 if mini else 1):
        y = 65 + j * 7
        paths.append({
            "rosette": f'<ellipse cx="88" cy="114" rx="60" ry="25" transform="rotate({12*j} 88 114)"/>',
            "waves": f'<path d="M25 {y}q35 -62 62 -8t68 -10"/>',
            "orbit": f'<rect x="45" y="71" width="87" height="87" transform="rotate({4*j} 89 114)"/>',
            "leaf": f'<path d="M89 184Q{15+10*j} 120 90 40Q{170-9*j} 100 89 184"/>',
        }[name])
    return '\n'.join(paths)


def wheel(x, y, radius, count, mini):
    teeth = ''.join(f'<path transform="rotate({360*i/count:g})" d="M-5 -96L-4 -108H4L5 -96Z"/>'
                    for i in range(count))
    spokes = ''.join(f'<path transform="rotate({45*i})" d="M-8 -14L-5 -77H5L8 -14Z"/>'
                     for i in range(8))
    hatching = '' if mini else ''.join(
        f'<path transform="rotate({4*i})" d="M0 -82l4 -8"/>' for i in range(90))
    return f'''<g transform="translate({x} {y}) scale({radius/100:g})" fill="#c4984d" stroke="#573419" stroke-width="{5 if mini else 2}">
{teeth}<circle r="98"/><circle r="76" fill="#f3e2be"/>{hatching}{spokes}
<circle r="19"/><circle r="7" fill="#573419"/></g>'''


def engraving(mini):
    guides = '' if mini else '''<path stroke="#854f27" stroke-width=".8" d="M24 128H152M24 69H152M65 38V186M125 38V186M32 149L151 47"/>
<path stroke="#573419" d="M39 170L62 127L85 170M110 170L125 69L141 170M29 170H151V176H29Z"/>'''
    return guides + wheel(65, 128, 40, 12 if mini else 24, mini) + wheel(125, 69, 23, 8 if mini else 14, mini)


def cover(name, color, title="", mini=False, key="calamo"):
    leonardo = name == "leonardo"
    ground = "#f3e2be" if leonardo else COLORS[color]
    ink = "#573419" if leonardo else "#fff4d7"
    design = engraving(mini) if leonardo else motif(name, mini)
    cloth = '' if mini else f'''<rect width="540" height="750" fill="url(#{key}-cloth)"/>
<path d="M27 5V750" stroke="#19130f" stroke-opacity=".35" stroke-width="3" stroke-dasharray="6 5"/>
<path d="M27 5V750" stroke="#ffffff" stroke-opacity=".5" stroke-width="1.5" stroke-dasharray="6 5"/>'''
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="540" height="750" viewBox="0 0 540 750">
<defs>
<linearGradient id="{key}-fold">
<stop stop-opacity=".27"/><stop offset=".04" stop-opacity="0"/>
<stop offset=".07" stop-opacity=".2"/><stop offset=".08" stop-color="white" stop-opacity=".13"/>
<stop offset=".11" stop-color="white" stop-opacity="0"/></linearGradient>
<pattern id="{key}-cloth" width="7" height="7" patternUnits="userSpaceOnUse">
<path d="M0 1H7" stroke="#fff" stroke-opacity=".08"/><path d="M2 0V7" stroke="#000" stroke-opacity=".09"/></pattern>
</defs>
<rect width="540" height="750" fill="{ground}"/>
<rect width="540" height="750" fill="url(#{key}-fold)"/>
{cloth}
<g transform="translate(0 30) scale(3)" fill="none" stroke="#fff1ce" stroke-width="{2.8 if mini else .85}" stroke-linejoin="round" opacity=".96">
{design}
</g>
<rect x="461" width="33" height="750" opacity=".12"/>
<rect x="464" width="27" height="750" fill="{'#916629' if leonardo else '#141718'}" opacity="{.95 if leonardo else .36}"/>
<text id="{key}-title" x="264" y="707" text-anchor="middle" fill="{ink}" font-family="serif" font-size="37" font-weight="bold">{escape(title) if not mini else ''}</text>
</svg>'''


if __name__ == "__main__":
    for i, name in enumerate((*MOTIFS, "leonardo")):
        for mini in (False, True):
            path = ROOT / (name + ("-mini" if mini else "") + ".svg")
            path.write_text(cover(name, list(COLORS)[i], mini=mini) + "\n")
