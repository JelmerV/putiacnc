"""Writes the PatioCNC vector logos in assets/brand/ from one geometry.

Usage (needs `pip install fonttools` and the Manrope variable font, OFL, from
https://github.com/google/fonts/tree/main/ofl/manrope):

    python3 assets/brand/tools/gen_logos.py Manrope[wght].ttf assets/brand

The mark is a hand-measured, grid-aligned redraw of assets/brand/reference/logo-transparent.webp.
The wordmark and tagline are Manrope ExtraBold (800) and Medium (500), turned into outlines so the
SVGs need no font. Colours are the canonical palette of assets/brand/README.md.
"""
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
SRC=sys.argv[1]; OUT=sys.argv[2]
def inst(w):
    f=TTFont(SRC); return instantiateVariableFont(f,{"wght":w})
def text_path(font,text,size,x0,base,track=0.0):
    gs=font.getGlyphSet(); cmap=font.getBestCmap(); upm=font['head'].unitsPerEm
    s=size/upm; pen=SVGPathPen(gs); x=x0
    for ch in text:
        g=cmap[ord(ch)]
        tp=TransformPen(pen,(s,0,0,-s,x,base))
        gs[g].draw(tp)
        x+=gs[g].width*s+track*size
    return pen.getCommands(), x
# palette (sheet 2, canonical)
DEEP="#163F35"; PETROL="#1F5A4E"; JADE="#58B79B"; WARM="#F4F2EC"; SLATE="#6E7875"
# mark geometry, unit grid: body 401 x 478, origin top-left
BODY="M0 0H238L401 163V255L308 348H128V478H0Z"
# counter: rounded rect with 45-degree point on the right
COUNTER="M115 127H235L283 175Q287 179 283 183L239 227Q236 230 232 230H115Q105 230 105 220V137Q105 127 115 127Z"
TRI="M286 0H401V115Z"
def mark(fill,accent,tx=0,ty=0,sc=1.0):
    return (f'<g transform="translate({tx} {ty}) scale({sc})">'
            f'<path fill="{fill}" fill-rule="evenodd" d="{BODY}{COUNTER}"/>'
            f'<path fill="{accent}" d="{TRI}"/></g>')
def w(name,body,vb):
    open(f"{OUT}/{name}","w").write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb}">\n{body}\n</svg>\n')
# 1. mark alone (light backgrounds) and reversed (dark backgrounds)
w("patiocnc-mark.svg",mark(DEEP,JADE),"0 0 401 478")
w("patiocnc-mark-reversed.svg",mark(WARM,JADE),"0 0 401 478")
# 2. app icon: rounded tile, mark centred optically
tile=f'<rect width="512" height="512" rx="112" fill="{DEEP}"/>'
sc=300/478; mw=401*sc
w("patiocnc-icon.svg",tile+mark(WARM,JADE,(512-mw)/2+6,(512-300)/2,sc),"0 0 512 512")
# 3. horizontal logo: mark + wordmark + tagline
bold=inst(800); med=inst(500)
wm,wx=text_path(bold,"PatioCNC",310,470,300,-0.02)
tg,tx=text_path(med,"From design to machining",118,478,440)
W=int(max(wx,tx))+10
for name,fg,ac,tag in [("patiocnc-logo.svg",DEEP,JADE,JADE),("patiocnc-logo-reversed.svg",WARM,JADE,JADE)]:
    w(name,mark(fg,ac)+f'<path fill="{fg}" d="{wm}"/><path fill="{tag}" d="{tg}"/>',f"0 0 {W} 478")
# 4. wordmark only lockup without tagline
wm2,wx2=text_path(bold,"PatioCNC",310,470,370,-0.02)
W2=int(wx2)+10
w("patiocnc-logo-compact.svg",mark(DEEP,JADE)+f'<path fill="{DEEP}" d="{wm2}"/>',f"0 0 {W2} 478")
print(W,W2)
