"""Writes the PatioCNC vector logos in assets/brand/ from one geometry.

Usage (needs `pip install fonttools` and the Manrope variable font, OFL, from
https://github.com/google/fonts/tree/main/ofl/manrope):

    python3 assets/brand/tools/gen_logos.py Manrope[wght].ttf assets/brand

The mark is a hand-measured, grid-aligned redraw of assets/brand/reference/logo-transparent.webp,
with routed fillets (one tool radius, TOOL_R) on its inside corners, as in reference/fillet-sketch.png.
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
# Routed-pocket fillets: every inside corner (the counter's corners and the corner where the stem meets
# the bowl) is rounded by one radius, the radius a router bit leaves; outside corners stay sharp.
TOOL_R=16
def filleted(points,radii):
    """Closed polygon path with a circular fillet of radii[i] at points[i] (0 = sharp)."""
    import math
    n=len(points); segs=[]
    for i,(px,py) in enumerate(points):
        ax,ay=points[i-1]; bx,by=points[(i+1)%n]; r=radii[i]
        if r==0:
            segs.append(((px,py),None)); continue
        ux,uy=ax-px,ay-py; lu=math.hypot(ux,uy); ux/=lu; uy/=lu
        vx,vy=bx-px,by-py; lv=math.hypot(vx,vy); vx/=lv; vy/=lv
        th=math.acos(max(-1,min(1,ux*vx+uy*vy)))
        d=r/math.tan(th/2)
        cross=(px-ax)*(by-py)-(py-ay)*(bx-px)
        segs.append(((px+ux*d,py+uy*d),((px+vx*d,py+vy*d),r,1 if cross>0 else 0)))
    f=lambda v:f"{v:.2f}".rstrip("0").rstrip(".")
    out=[]
    for k,(start,arc) in enumerate(segs):
        out.append(("M" if k==0 else "L")+f"{f(start[0])} {f(start[1])}")
        if arc:
            (ex,ey),r,sw=arc
            out.append(f"A{r} {r} 0 0 {sw} {f(ex)} {f(ey)}")
    return "".join(out)+"Z"
# body: sharp outside, one inside corner where the stem meets the bowl
BODY=filleted([(0,0),(238,0),(401,163),(401,255),(308,348),(128,348),(128,478),(0,478)],
              [0,0,0,0,0,TOOL_R,0,0])
# counter (the pocket): a rectangle with a 45-degree point to the right, every corner filleted
COUNTER=filleted([(105,127),(235,127),(286.5,178.5),(235,230),(105,230)],[TOOL_R]*5)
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
