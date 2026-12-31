"""Regenerate the original Calamo Note vector assets with Python 3."""
from math import cos, sin, pi, ceil
from pathlib import Path

ROOT = Path(__file__).parent
ART = {}


def line(*values):
    return list(zip(values[::2], values[1::2]))


def loop(*values):
    pts = line(*values)
    return pts + pts[:1]


def arc(x, y, radius, start=0, end=360):
    steps = ceil(abs(end - start) / 10)
    angles = [(start + (end - start) * i / steps) * pi / 180 for i in range(steps + 1)]
    return [(x + radius * cos(a), y + radius * sin(a)) for a in angles]


def box(x, y, w, h, r=1.5):
    return (arc(x+r, y+r, r, 180, 270) + arc(x+w-r, y+r, r, 270, 360)
            + arc(x+w-r, y+h-r, r, 0, 90) + arc(x+r, y+h-r, r, 90, 180)
            + [(x, y+r)])


def put(names, *paths):
    for name in names.split():
        ART[name] = paths


put("pen", loop(3,21,6,10,15,5,19,9,14,18), line(3,21,10,14), arc(11.5,12,1.5), line(16,2,22,8))
def along(*parts):
    """Drawn lying down with the tip at the left, then turned to write from the lower left."""
    k = 2 ** -.5
    return [[(12 + (x + y) * k, 12 + (y - x) * k) for x, y in part] for part in parts]


# A wide barrel, a collar and a round nib of felt, the only filled part of the icons.
felt = along(box(-3,-4.7,14.6,9.4,1.6), line(-3,-3.4,-7,-2.5,-7,2.5,-3,3.4), loop(*sum(arc(-9.6,0,1.7,270,90), ()), -7.6,1.7,-7.6,-1.7))
FILLED = {"felt": [2]}
put("felt", *felt)
put("pencil", loop(3,21,5,15,17,3,21,7,9,19), line(5,15,9,19), line(14,6,18,10))
put("highlighter", loop(4,15,15,4,21,10,10,21), line(7,12,13,18), line(6,17,2,21,9,21))
put("eraser", loop(3,14,14,3,21,10,10,21,9,21), line(8,9,15,16), line(10,21,22,21))
put("undo", line(9,5,3,11,9,17), line(3,11,14,11)+arc(14,18,7,280,360))
put("redo", *[[(24-x,y) for x,y in path] for path in ART["undo"]])
put("sidebar library", box(3,4,18,16), line(10,4,10,20), line(6,8,7,8), line(6,12,7,12))
put("books", box(3,4,4,16,.6), box(8,4,4,16,.6), loop(14,5,18,4,22,19,18,20))
put("search", arc(10,10,7), line(15,15,21,21))
put("customize",line(3,7,7,7),arc(10,7,3),line(13,7,21,7),line(3,17,11,17),arc(14,17,3),line(17,17,21,17))
put("grip", *[line(x,y,x+.38,y) for x in [9,15] for y in [5,12,19]])
put("back", line(15,5,8,12,15,19))
put("chevron", line(9,5,16,12,9,19))
put("up", line(5,15,12,8,19,15))
put("down", line(5,9,12,16,19,9))
put("plus", line(4,12,20,12), line(12,4,12,20))
put("minus", line(4,12,20,12))
put("close", line(5,5,19,19), line(5,19,19,5))
put("check", line(4,12,10,18,21,6))
put("star favorite", loop(12,2,15,8.5,22,9.5,17,14.5,18.3,21.5,12,18,5.7,21.5,7,14.5,2,9.5,9,8.5))
put("clock", arc(12,12,9), line(12,6,12,12,16,14))
for name, end in [("lock",360),("lock-open",312)]:
    put(name, box(5,10,14,11,2), [(8,10)]+arc(12,7,4,180,end)+([(16,10)] if end==360 else []), line(12,14,12,16))
put("trash", line(4,6,20,6), line(9,6,9,3,15,3,15,6), line(6,6,7,21,17,21,18,6), line(10,10,10.4,17), line(14,10,13.6,17))
put("gear settings", [(12+r*cos(i*pi/16),12+r*sin(i*pi/16)) for i in range(33) for r in [10 if i%4 in [0,1] else 7.8]], arc(12,12,3))
put("ellipsis", *[line(x,12,x+.5,12) for x in [5,12,19]])
put("lasso", [(12+9*cos(i*pi/24),9+6*sin(i*pi/24)) for i in range(49)], arc(8,15,2), arc(13,16,5,170,45))
put("text", line(4,8,4,5,20,5,20,8), line(12,5,12,20), line(8,20,16,20))
put("select", loop(4,3,20,12,13,13,17,20,14,22,10,15,6,20))
put("pages thumbnails", *[box(x,y,7,7,1) for x in [3,14] for y in [3,14]])
put("cover", box(4,3,16,18), line(8,3,8,21), line(11,8,17,8), line(11,11,15,11))
put("add-page", loop(5,2.5,14,2.5,19,7.5,19,21.5,5,21.5), line(14,3,14,8,19,8),line(9,14,15,14), line(12,11,12,17))
put("scissors", arc(6,6,3),arc(6,18,3),line(8,8,20,20),line(8,16,20,4))
put("copy",box(8,8,13,13),line(5,16,3,16,3,3,16,3,16,5))
put("duplicate",*ART["copy"],line(11.5,14.5,17.5,14.5),line(14.5,11.5,14.5,17.5))
for name, offset in [("align-left",0),("align-center",4),("align-right",8)]:
    put(name,*[line(3+(i%2)*offset,y,21-(i%2)*(8-offset),y) for i,y in enumerate([5,10,15,20])])
put("sort",line(7,20,7,4),line(3,8,7,4,11,8),line(17,4,17,20),line(13,16,17,20,21,16))
put("ruler",loop(2,16,16,2,22,8,8,22),*[line(x,18-x,x+2,20-x) for x in [5,9,13]])
put("share",line(8,9,4,9,4,21,20,21,20,9,16,9),line(12,14,12,2),line(7,7,12,2,17,7))
# Smart home: a circuit rising through a roof.
put("home-assistant",line(2,11,12,2,22,11),line(4,10,4,21,20,21,20,10),
    line(12,21,12,10),line(8,13,12,17,16,13),arc(12,10,1),arc(8,13,1),arc(16,13,1))
XML = '<svg xmlns="http://www.w3.org/2000/svg"'

# A tab, two staggered sheets and a pocket. The open pocket leans to the right.
back = (arc(4,5.5,2,180,270) + line(8.5,3.5,9.1,3.6,9.6,3.9,11.4,5.6,11.9,5.9,12.5,6)
        + arc(20,8,2,270,360) + arc(19.5,18,2.5,0,90) + arc(4.5,18,2.5,90,180) + [(2,5.5)])
front = box(2,8,20,12.5,2.5)
opened = [(x + (20.5-y)*0.32, y) for x,y in box(2,10,18.5,10.5,2)]
rear = [(x,y - (x-4)*0.15) for x,y in box(4,5.9,15,10,1)]
paper = box(3.5,6.1,17,10,1)
check = line(8.5,14.2,11,16.6,15.7,11.8)
put("folder",back,front)
put("folder-open",back,opened)
put("folder-selected",back,front,check)
put("folder-full",back,rear,paper,front)

# Individual template masks for tinting the layers in SwiftUI.
for name, layer in [('back',back), ('rear',rear), ('paper',paper), ('front',front), ('lip',opened)]:
    coords = ' '.join(f'{x:.2f},{y:.2f}' for x,y in layer)
    (ROOT/'icons'/f'folder-{name}.svg').write_text(
        XML + ' width="24" height="24" viewBox="0 0 24 24">\n'
        + f'  <path d="M{coords}Z" fill="#000000"/>\n</svg>\n')

NOTICE = '// Generated by assets/calamo-v2/generate.py. Coordinates increase right and down.\n'
rust = NOTICE + "pub fn paths(name: &str) -> &'static [&'static [(f32, f32)]] {\n    match name {\n"
for name, paths in ART.items():
    markup = XML + ' width="24" height="24" viewBox="0 0 24 24">\n'
    rust += f'        "{name}" => &[\n'
    for i, path in enumerate(paths):
        pts = [(round(float(x), 2), round(float(y), 2)) for x,y in path]
        assert all(0 <= x <= 24 and 0 <= y <= 24 for x,y in pts)
        coords = ' '.join(f'{x:g},{y:g}' for x,y in pts)
        fill = "#000000" if i in FILLED.get(name, []) else "none"
        if name.startswith("folder") and path != check:
            fill = "#054139" if path == back else "#d7c6a5" if path == rear else "#fffaf0" if path == paper else "#08776a"
            markup += f'  <path d="M{coords}Z" fill="{fill}"/>\n'
        else:
            stroke = "#ffffff" if name == "folder-selected" else "#000000"
            markup += f'  <path d="M{coords}" fill="{fill}" stroke="{stroke}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>\n'
        rust += '            &[' + ', '.join(f'({x}, {y})' for x,y in pts) + '],\n'
    (ROOT/'icons'/f'{name}.svg').write_text(markup + '</svg>\n')
    rust += '        ],\n'
rust += '''        _ => &[],
    }
}

/// Which of the paths are painted inside too, with the color of the lines.
pub fn filled(name: &str) -> &'static [usize] {
    match name {
'''
for name, solid in FILLED.items():
    rust += f'        "{name}" => &{solid},\n'
(ROOT/'native/calamo_paths.rs').write_text(rust + '        _ => &[],\n    }\n}\n')

for name, ground, tint, radius in [
    ('apple','#07594f','#fbe8b6',0), ('linux','#07594f','#fbe8b6',23),
    ('dark','#063c37','#fbe8b6',0), ('tinted','#202020','#f3f3f3',0)
]:
    (ROOT/'app'/f'{name}.svg').write_text(f'''{XML} viewBox="0 0 100 100" width="1024" height="1024">
  <rect width="100" height="100" rx="{radius}" fill="{ground}"/>
  <path fill="{tint}" d="M17 81L27 40L62 22L78 38L60 73Z"/>
  <path d="M65 16L84 35" stroke="{tint}" stroke-width="8"/>
  <circle cx="47" cy="51" r="7" fill="{ground}"/>
  <path d="M15 83L47 51" stroke="{ground}" stroke-width="5"/>
</svg>
''')
