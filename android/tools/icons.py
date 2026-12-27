#!/usr/bin/env python3
"""Draws the app's icons as Android vector files: Phosphor shapes (the same set the desktop
Finch uses) and the Finch bird from the desktop app's finch.svg. Needs fontTools."""
import glob, os, re
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../app/src/main/res/drawable")
KIT = sorted(glob.glob(os.path.expanduser("~/.cargo/registry/src/*/egui-phosphor-0.15.0")))[-1]

REGULAR = """HEADPHONES SQUARES_FOUR MAGNIFYING_GLASS RADIO GEAR_SIX PLAY PAUSE STOP X CARET_DOWN CARET_RIGHT
ARROW_LEFT ARROW_CLOCKWISE ARROW_COUNTER_CLOCKWISE DOTS_THREE_VERTICAL PLUS CHECK CHECK_CIRCLE DOWNLOAD_SIMPLE TRASH
HEART MOON LIST_PLUS QUEUE SKIP_FORWARD SKIP_BACK DOTS_SIX_VERTICAL GLOBE_SIMPLE SHARE_NETWORK ARROW_SQUARE_OUT
WARNING_CIRCLE ARROWS_CLOCKWISE FILE_ARROW_DOWN FILE_ARROW_UP PALETTE CAR WIFI_SLASH ARROW_LINE_UP GAUGE NOTE
CIRCLE_NOTCH LINK_SIMPLE INFO PLAYLIST PENCIL_SIMPLE SORT_ASCENDING SORT_DESCENDING PLUS_CIRCLE EYE_SLASH""".split()
FILL = "HEADPHONES SQUARES_FOUR MAGNIFYING_GLASS RADIO PLAY PAUSE STOP HEART MOON CHECK_CIRCLE SKIP_FORWARD SKIP_BACK DOWNLOAD_SIMPLE PLAYLIST".split()

VECTOR = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="{size}dp" android:height="{size}dp" android:viewportWidth="{box}" android:viewportHeight="{box}">
{body}
</vector>
"""

def save(name, size, box, body):
    with open(os.path.join(OUT, name + ".xml"), "w") as f:
        f.write(VECTOR.format(size=size, box=box, body=body))

def path(d, color, indent="    "):
    return f'{indent}<path android:fillColor="{color}" android:pathData="{d}" />'

codes = dict(re.findall(r'pub const (\w+): &str = "\\u\{(\w+)\}"', open(KIT + "/src/variants/codepoints.rs").read()))
os.makedirs(OUT, exist_ok=True)
for font, names, tail in [("Phosphor.ttf", REGULAR, ""), ("Phosphor-Fill.ttf", FILL, "_fill")]:
    t = TTFont(f"{KIT}/res/{font}")
    glyphs, cmap, top = t.getGlyphSet(), t.getBestCmap(), t["hhea"].ascent
    for n in names:
        g = cmap[int(codes[n], 16)]
        pen = SVGPathPen(glyphs, ntos=lambda v: f"{v:.0f}")
        # Fonts measure up from the baseline, screens down from the top.
        glyphs[g].draw(TransformPen(pen, (1, 0, 0, -1, (1024 - glyphs[g].width) / 2, top)))
        save("ph_" + n.lower() + tail, 24, 1024, path(pen.getCommands(), "#FFFFFFFF"))

svg = open(os.path.join(HERE, "../../app/assets/finch.svg")).read()
plate, arcs, bird = [re.sub(r"\d+\.\d+", lambda m: f"{float(m[0]):.1f}".removesuffix(".0"), d) for d in re.findall(r'<path d="([^"]+)"', svg)]
CX, CY = 501, 513  # the middle of the drawing

def group(scale, middle, body):
    return (f'    <group android:scaleX="{scale}" android:scaleY="{scale}" android:translateX="{middle - CX * scale:.3f}" '
            f'android:translateY="{middle - CY * scale:.3f}">\n{body}\n    </group>')

two = lambda a, b: path(arcs, a, " " * 8) + "\n" + path(bird, b, " " * 8)
save("ic_launcher_foreground", 108, 108, group(0.078, 54, two("#E0B86A", "#F8F9F5")))
save("ic_launcher_mono", 108, 108, group(0.078, 54, two("#FFFFFFFF", "#FFFFFFFF")))
save("ic_finch", 24, 24, group(0.0325, 12, two("#FFFFFFFF", "#FFFFFFFF")))
with open(os.path.join(OUT, "ic_launcher_background.xml"), "w") as f:
    f.write("""<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android">
    <gradient android:angle="270" android:startColor="@color/icon_top" android:endColor="@color/icon_bottom" />
</shape>
""")
print(len(os.listdir(OUT)), "drawables")
