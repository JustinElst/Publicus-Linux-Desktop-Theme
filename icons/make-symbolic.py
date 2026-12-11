#!/usr/bin/env python3
"""Make the Publicus symbolic icons from icon set P.

Run:

    python3 icons/make-symbolic.py /path/to/svg/p            # writes icons/symbolic/
    python3 icons/make-symbolic.py /path/to/svg/p --check    # writes nothing, fails if the output would differ

Needs Python 3.11 or newer and skia-pathops (`pip install skia-pathops`), which
turns strokes into outlines and merges them. Nothing else. The same input gives
the same files, byte for byte, with the same skia-pathops (the icons here were
made with 0.9.2); another version may round a curve differently.

What it reads:  icons/symbolic-map.toml, one line per icon: the name GTK asks
                for on the left, the icon it is drawn from on the right. That
                icon comes from set P, or from icons/p-variants/ when P does
                not have it (draw-p-variants.py draws those, in P's manner).
What it writes: icons/symbolic/<context>/<name>.svg, and it removes the icons
                there that the map no longer names.

Set P is drawn on a 24 grid with a stroke of 2. GTK 3, GNOME Shell and GTK 4
before 4.20 colour a symbolic icon by forcing the *fill* of its shapes, so every
icon leaves here as filled <path>s on a 16 by 16 canvas, written the way
Adwaita writes its own: no stroke, no style, no group, no editor data.

Nearly every icon is one path. An icon gets more, as Adwaita's do, when part
of it is dimmed or stands in a state colour:
  <path fill="#2e3436" d=.../>                        the text colour
  <path fill="#2e3436" fill-opacity="0.35" d=.../>    dimmed: the unlit bars of a signal
  <path fill="#33d17a" d=... class="success"/>        the success colour of the theme,
                                                      likewise warning and error
A source icon asks for these with opacity="0.35" or class="..." on a shape,
the map with `class` for a whole icon. Two more marks in a source icon:
fill="currentColor" makes a shape solid (the charge in a battery), and
data-clear="true" marks a sign laid over the drawing (an x, a slash): the
rest is cut away for CLEAR px around it, so the sign stays readable.

How an icon is made:
 1. Read the shapes of the P icon as centre lines, each with its own line cap
    and join (P mixes round and square).
 2. Scale 24 -> 16 and fit to the pixel grid: the straight horizontal and
    vertical lines, and the outer edges of round shapes, are moved (by less
    than a pixel) so that an edge of their stroke falls on a whole pixel at
    16 px. Everything between is moved along in proportion. See `fit_axis`.
 3. Stroke with STROKE px, merge all outlines into one shape, check that the
    shape is the strokes together and nothing else, and write it with the
    winding fixed so the default fill rule paints it right.

After a change, `python3 icons/check-symbolic.py` checks the result; it can also
draw the icons with GTK next to Adwaita's.
"""

import argparse
import math
import re
import sys
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path

try:
    import pathops
except ImportError:
    sys.exit("make-symbolic.py needs skia-pathops: pip install skia-pathops")

HERE = Path(__file__).resolve().parent
MAP = HERE / "symbolic-map.toml"
OUT = HERE / "symbolic"
VARIANTS = HERE / "p-variants"  # icons drawn for this theme in the manner of P

GRID = 24.0  # the canvas of set P
SIZE = 16.0  # the canvas of a symbolic icon
STROKE = 1.75  # stroke in px at 16 px (P: 2 on 24, which would be 1.33; Adwaita: 2)
FILL = "#2e3436"  # what Adwaita writes; GTK replaces it by the text colour
# How a path of each layer is written, again as Adwaita does. The colour of a
# class is only what a program shows that knows no classes.
PATHS = {
    "": f'<path fill="{FILL}" d="{{d}}"/>',
    "dim": f'<path fill="{FILL}" fill-opacity="0.35" d="{{d}}"/>',
    "success": '<path fill="#33d17a" d="{d}" class="success"/>',
    "warning": '<path fill="#ff7800" d="{d}" class="warning"/>',
    "error": '<path fill="#e01b24" d="{d}" class="error"/>',
}
# Outlines are worked out at this many units per pixel: Skia strokes and merges
# with tolerances meant for device pixels.
UNITS = 64.0
CONIC_TOLERANCE = 0.25  # in those units: 1/256 px
CLEAR = 1.0  # px that a drawing keeps away from a badge laid over it
SVG_NS = "{http://www.w3.org/2000/svg}"


# ---------------------------------------------------------------- reading P

NUMBER = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")
ARGS = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}


def arc_to_cubics(p0, rx, ry, rotation, large, sweep, p1):
    """An SVG arc from p0 to p1 as cubic Béziers (list of (c1, c2, end))."""
    (x0, y0), (x1, y1) = p0, p1
    if (x0, y0) == (x1, y1):
        return []
    if rx == 0 or ry == 0:
        return [(p0, p1, p1)]
    rx, ry = abs(rx), abs(ry)
    phi = math.radians(rotation)
    cosp, sinp = math.cos(phi), math.sin(phi)
    dx, dy = (x0 - x1) / 2, (y0 - y1) / 2
    xp, yp = cosp * dx + sinp * dy, -sinp * dx + cosp * dy
    lam = (xp / rx) ** 2 + (yp / ry) ** 2
    if lam > 1:
        rx, ry = rx * math.sqrt(lam), ry * math.sqrt(lam)
    num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp
    den = rx * rx * yp * yp + ry * ry * xp * xp
    coef = math.sqrt(max(0.0, num / den)) * (-1 if large == sweep else 1)
    cxp, cyp = coef * rx * yp / ry, -coef * ry * xp / rx
    cx = cosp * cxp - sinp * cyp + (x0 + x1) / 2
    cy = sinp * cxp + cosp * cyp + (y0 + y1) / 2
    start = math.atan2((yp - cyp) / ry, (xp - cxp) / rx)
    end = math.atan2((-yp - cyp) / ry, (-xp - cxp) / rx)
    delta = end - start
    if sweep and delta < 0:
        delta += 2 * math.pi
    elif not sweep and delta > 0:
        delta -= 2 * math.pi
    pieces = max(1, math.ceil(abs(delta) / (math.pi / 2) - 1e-9))
    step = delta / pieces
    k = 4 / 3 * math.tan(step / 4)

    def at(angle):
        ca, sa = math.cos(angle), math.sin(angle)
        return (cx + cosp * rx * ca - sinp * ry * sa, cy + sinp * rx * ca + cosp * ry * sa)

    def tangent(angle):
        ca, sa = math.cos(angle), math.sin(angle)
        return (-cosp * rx * sa - sinp * ry * ca, -sinp * rx * sa + cosp * ry * ca)

    out = []
    for i in range(pieces):
        a0, a1 = start + i * step, start + (i + 1) * step
        (sx, sy), (ex, ey) = at(a0), at(a1)
        (t0x, t0y), (t1x, t1y) = tangent(a0), tangent(a1)
        last = (x1, y1) if i == pieces - 1 else (ex, ey)
        out.append(((sx + k * t0x, sy + k * t0y), (ex - k * t1x, ey - k * t1y), last))
    return out


def parse_path(d):
    """SVG path data -> list of subpaths; a subpath is (segments, closed) and a
    segment is ('M'|'L', p) or ('C', c1, c2, p) or ('Q', c, p), all absolute."""
    subpaths, segs = [], []
    pos = start = (0.0, 0.0)
    last_ctrl, last_cmd = None, ""
    i, n = 0, len(d)

    def number():
        nonlocal i
        while i < n and d[i] in " ,\t\r\n":
            i += 1
        m = NUMBER.match(d, i)
        if not m:
            raise ValueError(f"bad path data at {i}: {d[i:i + 12]!r}")
        i = m.end()
        return float(m.group())

    def flag():
        nonlocal i
        while i < n and d[i] in " ,\t\r\n":
            i += 1
        i += 1
        return d[i - 1] == "1"

    def flush(closed):
        nonlocal segs
        if segs:
            subpaths.append((segs, closed))
        segs = []

    cmd = ""
    while True:
        while i < n and d[i] in " ,\t\r\n":
            i += 1
        if i >= n:
            break
        if d[i].isalpha():
            cmd = d[i]
            i += 1
        elif cmd in "Mm":  # further pairs after a moveto are linetos
            cmd = "L" if cmd == "M" else "l"
        elif cmd in "Zz" or not cmd:
            raise ValueError(f"bad path data at {i}")
        up, rel = cmd.upper(), cmd.islower()
        ox, oy = pos if rel else (0.0, 0.0)
        if up == "Z":
            flush(True)
            pos = start
            last_ctrl = None
        elif up == "M":
            flush(False)
            pos = start = (ox + number(), oy + number())
            segs = [("M", pos)]
        else:
            if not segs:
                segs = [("M", pos)]
            if up == "L":
                pos = (ox + number(), oy + number())
                segs.append(("L", pos))
            elif up == "H":
                pos = (ox + number(), pos[1])
                segs.append(("L", pos))
            elif up == "V":
                pos = (pos[0], oy + number())
                segs.append(("L", pos))
            elif up in "CS":
                if up == "C":
                    c1 = (ox + number(), oy + number())
                elif last_cmd in "CS" and last_ctrl:
                    c1 = (2 * pos[0] - last_ctrl[0], 2 * pos[1] - last_ctrl[1])
                else:
                    c1 = pos
                c2 = (ox + number(), oy + number())
                pos = (ox + number(), oy + number())
                segs.append(("C", c1, c2, pos))
                last_ctrl = c2
            elif up in "QT":
                if up == "Q":
                    c = (ox + number(), oy + number())
                elif last_cmd in "QT" and last_ctrl:
                    c = (2 * pos[0] - last_ctrl[0], 2 * pos[1] - last_ctrl[1])
                else:
                    c = pos
                pos = (ox + number(), oy + number())
                segs.append(("Q", c, pos))
                last_ctrl = c
            elif up == "A":
                rx, ry, rot = number(), number(), number()
                large, sweep = flag(), flag()
                end = (ox + number(), oy + number())
                for c1, c2, p in arc_to_cubics(pos, rx, ry, rot, large, sweep, end):
                    segs.append(("C", c1, c2, p))
                pos = end
            else:
                raise ValueError(f"path command {cmd!r} is not handled")
        last_cmd = up
    flush(False)
    return subpaths


def ellipse(cx, cy, rx, ry):
    return parse_path(
        f"M{cx + rx} {cy}A{rx} {ry} 0 0 1 {cx} {cy + ry}A{rx} {ry} 0 0 1 {cx - rx} {cy}"
        f"A{rx} {ry} 0 0 1 {cx} {cy - ry}A{rx} {ry} 0 0 1 {cx + rx} {cy}Z"
    )


def rect(x, y, w, h, rx, ry):
    rx, ry = min(rx, w / 2), min(ry, h / 2)
    if rx <= 0 or ry <= 0:
        return parse_path(f"M{x} {y}H{x + w}V{y + h}H{x}Z")
    return parse_path(
        f"M{x + rx} {y}H{x + w - rx}A{rx} {ry} 0 0 1 {x + w} {y + ry}V{y + h - ry}"
        f"A{rx} {ry} 0 0 1 {x + w - rx} {y + h}H{x + rx}A{rx} {ry} 0 0 1 {x} {y + h - ry}"
        f"V{y + ry}A{rx} {ry} 0 0 1 {x + rx} {y}Z"
    )


LAYERS = ("", "dim", "success", "warning", "error")
DIM = "0.35"  # the opacity of a dimmed part, in a source and in the result


def read_icon(path):
    """A P icon as a list of shapes: (subpaths, cap, join, look).

    `look` is (layer, solid, clear). P itself has none of the three: every
    part is a stroke in the one colour. The icons of p-variants/ may mark a
    part, in plain SVG that a browser draws the same way:
      opacity="0.35"        dimmed: the unlit bars of a signal ("dim")
      class="warning"       painted in the warning colour of the theme, when
                            there is one; also "error" and "success"
      fill="currentColor"   solid: the level in a battery
    and with one thing a browser does not act on:
      data-clear="true"     a badge or a slash laid over the drawing: the
                            other parts are cut away a pixel around it, as P
                            cuts them by hand in wifi-off or wifi-lock"""
    root = ET.parse(path).getroot()
    if root.get("viewBox") != "0 0 24 24":
        raise ValueError(f"{path.name}: expected a 24 by 24 viewBox")
    if root.get("fill") != "none" or root.get("stroke-width") != "2":
        raise ValueError(f"{path.name}: expected an unfilled icon with a stroke of 2")
    cap0, join0 = root.get("stroke-linecap", "butt"), root.get("stroke-linejoin", "miter")
    shapes = []
    for el in root:
        tag = el.tag.removeprefix(SVG_NS)
        for attr in ("transform", "stroke", "stroke-width", "style"):
            if el.get(attr) is not None:
                raise ValueError(f"{path.name}: <{tag} {attr}=...> is not handled")
        layer = el.get("class", "")
        if el.get("opacity") is not None:
            if el.get("opacity") != DIM or layer:
                raise ValueError(f"{path.name}: <{tag}> can be dimmed with opacity=\"{DIM}\" and nothing else")
            layer = "dim"
        if layer not in LAYERS or el.get("fill") not in (None, "currentColor"):
            raise ValueError(f"{path.name}: <{tag}> has a class or a fill that is not handled")
        if el.get("data-clear") not in (None, "true"):
            raise ValueError(f"{path.name}: <{tag} data-clear=...> can only be \"true\"")
        look = (layer, el.get("fill") == "currentColor", el.get("data-clear") == "true")
        num = lambda key: float(el.get(key, "0"))  # noqa: E731
        if tag == "path":
            subpaths = parse_path(el.get("d"))
        elif tag == "circle":
            subpaths = ellipse(num("cx"), num("cy"), num("r"), num("r"))
        elif tag == "ellipse":
            subpaths = ellipse(num("cx"), num("cy"), num("rx"), num("ry"))
        elif tag == "rect":
            rx = el.get("rx", el.get("ry", "0"))
            ry = el.get("ry", rx)
            subpaths = rect(num("x"), num("y"), num("width"), num("height"), float(rx), float(ry))
        elif tag == "line":
            subpaths = parse_path(f"M{num('x1')} {num('y1')}L{num('x2')} {num('y2')}")
        elif tag in ("polyline", "polygon"):
            subpaths = parse_path("M" + el.get("points") + ("Z" if tag == "polygon" else ""))
        else:
            raise ValueError(f"{path.name}: <{tag}> is not handled")
        shapes.append((subpaths, el.get("stroke-linecap", cap0), el.get("stroke-linejoin", join0), look))
    return shapes


# ------------------------------------------------------- fitting to pixels


def map_points(shapes, fn):
    return [
        (
            [([(seg[0], *[fn(p) for p in seg[1:]]) for seg in segs], closed) for segs, closed in subpaths],
            cap,
            join,
            look,
        )
        for subpaths, cap, join, look in shapes
    ]


def cubic_extrema(p0, p1, p2, p3):
    """Parameters in (0, 1) where one coordinate of a cubic turns around."""
    a = -p0 + 3 * p1 - 3 * p2 + p3
    b = 2 * (p0 - 2 * p1 + p2)
    c = p1 - p0
    if abs(a) < 1e-12:
        roots = [-c / b] if abs(b) > 1e-12 else []
    else:
        disc = b * b - 4 * a * c
        if disc < 0:
            roots = []
        else:
            root = math.sqrt(disc)
            roots = [(-b + root) / (2 * a), (-b - root) / (2 * a)]
    return [t for t in roots if 1e-6 < t < 1 - 1e-6]


def cubic_at(p0, p1, p2, p3, t):
    u = 1 - t
    return u * u * u * p0 + 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t * p3


def dot(segs, size):
    """The centre of a subpath that is no larger than a dot (the points of
    an ellipsis, the dot of an i), or None. `size` is how wide the stroke of
    P is at the scale of the icon: P draws a dot as a circle that wide. Dots
    are moved, never reshaped, and they are solid."""
    xs = [p[0] for seg in segs for p in seg[1:]]
    ys = [p[1] for seg in segs for p in seg[1:]]
    if max(xs) - min(xs) > size + 0.01 or max(ys) - min(ys) > size + 0.01:
        return None
    return ((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2)


def stems(shapes, axis, dot_size, level=None):
    """The places along one axis (0: x, 1: y) that should sit on the pixel
    grid: {coordinate: weight}. A stroke running straight across the other
    axis counts for its length; the turning point of a curve, the end of an
    open line and a corner that sticks out count for little, so a straight
    line nearby wins."""
    found = {}

    def add(value, weight):
        key = round(value, 4)
        found[key] = found.get(key, 0.0) + weight

    other = 1 - axis
    for subpaths, _cap, _join, (_layer, solid, _clear) in shapes:
        if solid and level == "xy"[axis]:
            # This solid part shows an amount along this axis (the charge of
            # a battery): where it ends is not for the grid to decide. It
            # moves along with the strokes around it.
            continue
        for segs, closed in subpaths:
            centre = dot(segs, dot_size)
            if centre:
                add(centre[axis], 0.3)
                continue
            points = [seg[-1] for seg in segs]
            pairs = [(segs[i - 1][-1], segs[i]) for i in range(1, len(segs))]
            if closed and points[-1] != points[0]:
                pairs.append((points[-1], ("L", points[0])))
            if not closed:
                add(points[0][axis], 0.4)
                add(points[-1][axis], 0.4)
            # Corners between two straight lines that turn back on this axis.
            ring = points[:-1] if closed and points[-1] == points[0] and len(points) > 1 else points
            straight = all(seg[0] in "ML" for seg in segs)
            if straight and len(ring) > 2:
                for i, point in enumerate(ring):
                    if not closed and i in (0, len(ring) - 1):
                        continue
                    before = ring[i - 1][axis] - point[axis]
                    after = ring[(i + 1) % len(ring)][axis] - point[axis]
                    if before * after > 1e-9:
                        add(point[axis], 0.4)
            for p0, seg in pairs:
                if seg[0] == "L":
                    p1 = seg[1]
                    length = abs(p1[other] - p0[other])
                    if abs(p1[axis] - p0[axis]) < 1e-6 and length > 0.02:
                        add(p0[axis], max(length, 0.5))
                else:
                    if seg[0] == "Q":
                        c, p3 = seg[1], seg[2]
                        c1 = tuple(p0[i] + 2 / 3 * (c[i] - p0[i]) for i in (0, 1))
                        c2 = tuple(p3[i] + 2 / 3 * (c[i] - p3[i]) for i in (0, 1))
                    else:
                        c1, c2, p3 = seg[1], seg[2], seg[3]
                    for t in cubic_extrema(p0[axis], c1[axis], c2[axis], p3[axis]):
                        add(cubic_at(p0[axis], c1[axis], c2[axis], p3[axis], t), 1.0)
                    # A curve that starts or ends running straight along the
                    # other axis (the quarter turns of circles and corners).
                    if abs(c1[axis] - p0[axis]) < 1e-6 and abs(c1[other] - p0[other]) > 1e-6:
                        add(p0[axis], 0.5)
                    if abs(c2[axis] - p3[axis]) < 1e-6 and abs(c2[other] - p3[other]) > 1e-6:
                        add(p3[axis], 0.5)
    return found


NOMINAL = 2.0 * SIZE / GRID  # the stroke of P at this size, before it is made heavier
REACH = 0.8  # how far a stem may be moved, in px


def fit_axis(found, stroke):
    """Choose where the stems of one axis go: a rising list of (from, to) in
    pixels.

    A stem may go where an edge of its stroke falls on a whole pixel. The
    choice is the one that moves the stems least (heavy stems count more),
    under these rules: stems keep their order; two strokes that had air
    between them keep a whole pixel of it; the distance between neighbours
    changes little. A set of stems that is its own mirror image is solved
    for one half and mirrored, so a symmetric icon stays symmetric."""
    if not found:
        return []
    # Stems closer than a third of a pixel are one feature: the heaviest
    # speaks for all of them.
    values = []
    for value in sorted(found):
        if values and value - values[-1] < 0.34:
            if found[value] > found[values[-1]]:
                values[-1] = value
        else:
            values.append(value)
    weight = {v: found[v] for v in values}
    half = stroke / 2
    lo, hi = values[0], values[-1]
    middle = (lo + hi) / 2

    def candidates(value, centre):
        """(place, cost) for one stem."""
        out = []
        if centre is not None and abs(value - centre) < 1e-6:
            return [(centre, 0.0)]
        base = math.floor(value)
        places = set()
        for k in range(base - 2, base + 3):
            places.add(round(k + half, 6))  # left or top edge on a whole pixel
            places.add(round(k - half, 6))  # right or bottom edge on one
        for place in places:
            move = place - value
            if abs(move) > REACH:
                continue
            cost = weight[value] * move * move
            # Prefer the outer edge of the icon to be the sharp one.
            left_sharp = abs((place - half) - round(place - half)) < 1e-6
            right_sharp = abs((place + half) - round(place + half)) < 1e-6
            outer_sharp = left_sharp if value < middle else right_sharp
            if not outer_sharp:
                cost += 0.02 * weight[value] + 0.01
            out.append((place, cost))
        return out or [(value, 0.0)]

    def pair_cost(gap, new_gap):
        """What it costs to turn a distance between neighbours into another."""
        if new_gap < 0.25:
            return 1e6
        cost = 0.6 * (new_gap - gap) ** 2
        air, new_air = gap - NOMINAL, new_gap - stroke
        if air >= 0.6 and new_air < 1.0 - 1e-6:
            cost += 50 + 100 * (1.0 - new_air)
        if abs(new_gap - gap) > 0.8:
            cost += 5 + 10 * (abs(new_gap - gap) - 0.8)
        return cost

    def solve(stems_, centre, mirror_at):
        """Cheapest places for a rising list of stems. `centre` pins a stem
        that lies on the mirror line; `mirror_at` is that line, when the last
        stem has its mirror image as right neighbour."""
        best = [{} for _ in stems_]
        for i, value in enumerate(stems_):
            for place, cost in candidates(value, centre):
                if i == 0:
                    best[i][place] = (cost, None)
                    continue
                gap = value - stems_[i - 1]
                options = [
                    (prev_cost + pair_cost(gap, place - prev) + cost, prev)
                    for prev, (prev_cost, _) in best[i - 1].items()
                ]
                best[i][place] = min(options, key=lambda o: (o[0], o[1]))
        last = best[-1]
        if mirror_at is not None and abs(stems_[-1] - mirror_at) > 1e-6:
            gap = 2 * (mirror_at - stems_[-1])
            last = {
                place: (cost + pair_cost(gap, 2 * (mirror_at - place)) / 2, prev)
                for place, (cost, prev) in last.items()
            }
        place = min(last, key=lambda p: (last[p][0], p))
        places = [place]
        for i in range(len(stems_) - 1, 0, -1):
            place = best[i][place][1]
            places.append(place)
        return list(zip(stems_, reversed(places)))

    mirrored = all(
        any(abs(lo + hi - v - u) < 1e-3 and abs(weight[v] - weight[u]) < 1e-3 for u in values) for v in values
    )
    if mirrored and len(values) > 1:
        # The mirror line goes to the nearest half pixel (it is 8 for most of P).
        line = round(middle * 2) / 2
        shift = line - middle
        left = [v + shift for v in values if v <= middle + 1e-6]
        weight = {**weight, **{v + shift: weight[v] for v in values}}
        lo, hi, middle = lo + shift, hi + shift, line
        placed = solve(left, line, line)
        full = [(v - shift, t) for v, t in placed]
        full += [(lo + hi - v - shift, 2 * line - t) for v, t in reversed(placed) if abs(v - line) > 1e-6]
        return full
    return solve(values, None, None)


def warp(placed):
    """The piecewise-linear map through the placed stems."""
    if not placed:
        return lambda v: v
    srcs = [s for s, _ in placed]
    dsts = [d for _, d in placed]

    def fn(v):
        if v <= srcs[0]:
            return v + dsts[0] - srcs[0]
        if v >= srcs[-1]:
            return v + dsts[-1] - srcs[-1]
        for i in range(1, len(srcs)):
            if v <= srcs[i]:
                t = (v - srcs[i - 1]) / (srcs[i] - srcs[i - 1])
                return dsts[i - 1] + t * (dsts[i] - dsts[i - 1])
        return v

    return fn


def fit(shapes, stroke, dot_size=NOMINAL, level=None):
    """The shapes (in px) fitted to the pixel grid for this stroke. `level`
    ("x" or "y") is the axis along which solid parts show an amount."""
    fx = warp(fit_axis(stems(shapes, 0, dot_size, level), stroke))
    fy = warp(fit_axis(stems(shapes, 1, dot_size, level), stroke))
    out = []
    for subpaths, cap, join, look in shapes:
        moved = []
        for segs, closed in subpaths:
            centre = dot(segs, dot_size)
            if centre:
                dx, dy = fx(centre[0]) - centre[0], fy(centre[1]) - centre[1]
                fn = lambda p, dx=dx, dy=dy: (p[0] + dx, p[1] + dy)  # noqa: E731
            else:
                fn = lambda p: (fx(p[0]), fy(p[1]))  # noqa: E731
            moved.append(([(seg[0], *[fn(p) for p in seg[1:]]) for seg in segs], closed))
        out.append((moved, cap, join, look))
    return out


# ---------------------------------------------------------------- outlines

CAPS = {
    "butt": pathops.LineCap.BUTT_CAP,
    "round": pathops.LineCap.ROUND_CAP,
    "square": pathops.LineCap.SQUARE_CAP,
}
JOINS = {
    "miter": pathops.LineJoin.MITER_JOIN,
    "round": pathops.LineJoin.ROUND_JOIN,
    "bevel": pathops.LineJoin.BEVEL_JOIN,
}


def parts(shapes, stroke, fill, dot_size, uneven=0.0):
    """The outlines to merge, one Skia path each (UNITS per pixel): every
    shape stroked on its own, the inside of dots and of solid shapes and,
    with `fill`, the inside of all closed shapes.
    `uneven` makes each next stroke that fraction wider than the one before,
    so that no two outlines lie exactly on each other."""
    out = []
    for number, (subpaths, cap, join, (_layer, solid, _clear)) in enumerate(shapes):
        line = pathops.Path()
        for segs, closed in subpaths:
            one = pathops.Path()
            for seg in segs:
                pts = [(x * UNITS, y * UNITS) for x, y in seg[1:]]
                if seg[0] == "M":
                    one.moveTo(*pts[0])
                elif seg[0] == "L":
                    one.lineTo(*pts[0])
                elif seg[0] == "Q":
                    one.quadTo(*pts[0], *pts[1])
                else:
                    one.cubicTo(*pts[0], *pts[1], *pts[2])
            if closed:
                one.close()
                # A dot is solid in P (a circle as wide as its stroke). At
                # another stroke its outline alone would be a ring.
                if fill or solid or dot(segs, dot_size):
                    inside = pathops.Path()
                    inside.addPath(one)
                    inside.fillType = pathops.FillType.WINDING
                    out.append(inside)
            line.addPath(one)
        line.stroke(stroke * (1 + uneven * number) * UNITS, CAPS[cap], JOINS[join], 4.0)
        line.fillType = pathops.FillType.WINDING
        out.append(line)
    return out


def clean(piece, conics):
    """One piece as a plain shape: no overlaps (a stroke around a tight
    corner folds over itself), winding right, and its arcs as quadratic
    curves unless `conics` keeps them exact."""
    piece = pathops.Path(piece)
    if not conics:
        piece.convertConicsToQuads(CONIC_TOLERANCE)
    piece.simplify(fix_winding=not conics, keep_starting_points=False)
    if conics:
        # The winding can only be fixed once the conics are gone.
        flat = pathops.Path(piece)
        flat.convertConicsToQuads(CONIC_TOLERANCE)
        flat.simplify(fix_winding=True, keep_starting_points=False)
        return flat
    return piece


def merge(pieces, builder, order):
    """One way of merging clean pieces into a single shape whose winding is
    right for the default fill rule. Skia's path operations now and then
    lose a piece when curves lie exactly on each other (an arrow's shaft
    ending in the tip of its head), so there is more than one way."""
    pieces = pieces[::order]
    if builder:
        op = pathops.OpBuilder(fix_winding=True, keep_starting_points=False)
        for piece in pieces:
            op.add(piece, pathops.PathOp.UNION)
        return op.resolve()
    # All pieces wind the same way, so together and filled by winding they
    # are their union.
    merged = pathops.Path()
    for piece in pieces:
        merged.addPath(piece)
    merged.fillType = pathops.FillType.WINDING
    merged.simplify(fix_winding=True, keep_starting_points=False)
    return merged


def covers(merged, pieces):
    """Whether the merged shape is the pieces together, no more and no less:
    nothing of a piece lies outside it, and nothing of it outside the pieces."""
    limit = (0.1 * UNITS) ** 2  # a hundredth of a square pixel
    rest = merged
    for piece in pieces:
        lost = pathops.op(piece, merged, pathops.PathOp.DIFFERENCE, fix_winding=True, keep_starting_points=False)
        if abs(lost.area) > limit:
            return False
        rest = pathops.op(rest, piece, pathops.PathOp.DIFFERENCE, fix_winding=True, keep_starting_points=False)
    return abs(rest.area) <= limit


def outline(shapes, stroke, fill=False, dot_size=NOMINAL):
    """Stroke every shape and merge the lot. Points are in pixels; the result
    is a Skia path in UNITS per pixel. With `fill`, closed shapes are solid.

    Every result is checked against its pieces, and the first way of merging
    that passes is taken. When none does with the strokes as they are (two
    round ends on the very same spot can do that), the strokes are made a
    hair uneven, at most a hundredth of a pixel, which keeps their outlines
    from touching. ValueError if nothing passes."""
    for uneven in (0.0, 0.002, -0.002, 0.005):
        raw = parts(shapes, stroke, fill, dot_size, uneven)
        for conics in (False, True):
            try:
                pieces = [clean(piece, conics) for piece in raw]
            except pathops.PathOpsError:
                continue
            for builder in (True, False):
                for order in (1, -1):
                    try:
                        merged = merge(pieces, builder, order)
                        if covers(merged, pieces):
                            return merged
                    except pathops.PathOpsError:
                        continue
    raise ValueError("Skia could not merge the outlines of this icon")


def cut(shape, hole):
    """The shape without what lies in the hole, checked: what is left and
    what was taken must add up to the shape."""
    kwargs = {"fix_winding": True, "keep_starting_points": False}
    left = pathops.op(shape, hole, pathops.PathOp.DIFFERENCE, **kwargs)
    taken = pathops.op(shape, hole, pathops.PathOp.INTERSECTION, **kwargs)
    if abs(abs(left.area) + abs(taken.area) - abs(shape.area)) > (0.1 * UNITS) ** 2:
        raise ValueError("Skia could not cut the drawing away around its badge")
    return left


def fmt(value):
    """A coordinate the short way Adwaita writes them: 3 decimals, no '0.'."""
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    if text in ("-0", ""):
        return "0"
    if text.startswith("0."):
        return text[1:]
    if text.startswith("-0."):
        return "-" + text[2:]
    return text


def path_data(path, mirror=False):
    """Skia path -> SVG path data in pixels, absolute commands."""
    out = []
    letters = {
        pathops.PathVerb.MOVE: "M",
        pathops.PathVerb.LINE: "L",
        pathops.PathVerb.QUAD: "Q",
        pathops.PathVerb.CUBIC: "C",
    }
    last = None
    for verb, pts in path:
        if verb == pathops.PathVerb.CLOSE:
            out.append("Z")
            last = None
            continue
        letter = letters[verb]
        coords = []
        for x, y in pts:
            x = x / UNITS
            coords.append(f"{fmt(SIZE - x if mirror else x)} {fmt(y / UNITS)}")
        text = " ".join(coords)
        if letter == "L" and last == text:
            continue
        out.append(letter + text)
        last = text
    return "".join(out)


def make(
    shapes,
    stroke=STROKE,
    fit_to_grid=True,
    mirror=False,
    scale=1.0,
    shift=(0.0, 0.0),
    rotate=0,
    fill=False,
    layer="",
    level=None,
):
    """One icon: P shapes on the 24 grid -> the text of the svg file.

    rotate: quarter turns clockwise (0-3), before anything else.
    scale:  size of the drawing against plain 24 -> 16; the stroke stays.
    shift:  (x, y) in px, before fitting to the grid.
    mirror: flip left to right, for right-to-left variants.
    fill:   closed shapes become solid (a filled star, a solid play button).
    layer:  "warning", "error", "success" or "dim" for every part of the
            icon that is not marked itself.
    level:  "x" or "y": the solid parts show an amount along that axis, and
            their ends there are not fitted to the grid (see `stems`)."""
    if layer:
        shapes = [(sub, cap, join, (look[0] or layer, *look[1:])) for sub, cap, join, look in shapes]
    k = SIZE / GRID * scale
    mid = GRID / 2
    for _ in range(rotate % 4):
        shapes = map_points(shapes, lambda p: (GRID - p[1], p[0]))

    def place(p):
        return ((p[0] - mid) * k + SIZE / 2 + shift[0], (p[1] - mid) * k + SIZE / 2 + shift[1])

    shapes = map_points(shapes, place)
    if fit_to_grid:
        shapes = fit(shapes, stroke, NOMINAL * scale, level)
    # One path for each layer there is, the plain one first, as Adwaita
    # writes its icons that have a dimmed or a coloured part.
    dot_size = NOMINAL * scale
    badges = [shape for shape in shapes if shape[3][2]]
    hole = outline(badges, stroke + 2 * CLEAR, fill, dot_size) if badges else None
    paths = []
    for layer in LAYERS:
        plain = [shape for shape in shapes if shape[3][0] == layer and not shape[3][2]]
        badge = [shape for shape in shapes if shape[3][0] == layer and shape[3][2]]
        merged = pathops.Path()
        if plain:
            merged = outline(plain, stroke, fill, dot_size)
            if hole is not None:
                merged = cut(merged, hole)
        if badge:
            merged.addPath(outline(badge, stroke, fill, dot_size))  # it lies in the hole: nothing to merge
        d = path_data(merged, mirror)
        if d:
            paths.append(PATHS[layer].format(d=d))
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="16px" height="16px" viewBox="0 0 16 16">'
        + "".join(paths)
        + "</svg>\n"
    )


# --------------------------------------------------------------------- map


OPTIONS = {"mirror", "scale", "shift", "fit", "stroke", "rotate", "fill", "class", "level"}


def read_map(path=MAP):
    """The map as a list of (context, name, source icon, options). Keys at
    the top of the file that are not tables (the lists for the installer)
    are not icons and are skipped here."""
    with open(path, "rb") as fh:
        data = tomllib.load(fh)
    entries, seen = [], {}
    for context, icons in data.items():
        if not isinstance(icons, dict):
            continue
        for name, value in icons.items():
            options = {"from": value} if isinstance(value, str) else dict(value)
            source = options.pop("from", None)
            if not source or set(options) - OPTIONS:
                raise ValueError(f"{path.name}: [{context}] {name}: bad entry {value!r}")
            if "-symbolic" not in name:
                raise ValueError(f"{path.name}: [{context}] {name}: not a symbolic icon name")
            if name in seen:
                raise ValueError(f"{path.name}: {name} is in [{seen[name]}] and in [{context}]")
            seen[name] = context
            entries.append((context, name, source, options))
    return entries


def find_source(p_dir, source):
    """The file of a source icon: in set P, else in p-variants/. None if in neither."""
    for folder in (p_dir, VARIANTS):
        if (folder / f"{source}.svg").is_file():
            return folder / f"{source}.svg"
    return None


def settings(options, stroke=STROKE, fit=True):
    """The arguments of `make` for one line of the map."""
    return {
        "stroke": options.get("stroke", stroke),
        "fit_to_grid": options.get("fit", fit),
        "mirror": options.get("mirror", False),
        "scale": options.get("scale", 1.0),
        "shift": tuple(options.get("shift", (0.0, 0.0))),
        "rotate": options.get("rotate", 0),
        "fill": options.get("fill", False),
        "layer": options.get("class", ""),
        "level": options.get("level"),
    }


def main():
    parser = argparse.ArgumentParser(description="Make the Publicus symbolic icons from icon set P.")
    parser.add_argument("p", type=Path, help="folder of icon set P (the one with folder.svg in it)")
    parser.add_argument("--out", type=Path, default=OUT, help="where to write (default: icons/symbolic)")
    parser.add_argument("--map", type=Path, default=MAP, help="the map to read (default: icons/symbolic-map.toml)")
    parser.add_argument("--stroke", type=float, default=STROKE, help=f"stroke in px at 16 px (default {STROKE})")
    parser.add_argument("--no-fit", action="store_true", help="do not fit to the pixel grid")
    parser.add_argument("--check", action="store_true", help="write nothing; fail if the output would differ")
    args = parser.parse_args()

    if not (args.p / "folder.svg").is_file():
        sys.exit(f"{args.p} does not look like icon set P: no folder.svg in it")
    entries = read_map(args.map)
    missing = sorted({source for _, _, source, _ in entries if not find_source(args.p, source)})
    if missing:
        sys.exit("not in icon set P nor in p-variants: " + ", ".join(missing))
    both = sorted(v.stem for v in VARIANTS.glob("*.svg") if (args.p / v.name).is_file())
    if both:
        sys.exit("in p-variants under a name that icon set P has too: " + ", ".join(both))

    wanted, cache = {}, {}
    for context, name, source, options in entries:
        if source not in cache:
            cache[source] = read_icon(find_source(args.p, source))
        try:
            svg = make(cache[source], **settings(options, args.stroke, not args.no_fit))
        except ValueError as err:
            sys.exit(f"{name} (from {source}): {err}")
        wanted[Path(context) / f"{name}.svg"] = svg

    existing = {p.relative_to(args.out) for p in args.out.glob("*/*.svg")} if args.out.is_dir() else set()
    stale = sorted(existing - set(wanted))
    changed = [
        rel
        for rel, svg in sorted(wanted.items())
        if not (args.out / rel).is_file() or (args.out / rel).read_text() != svg
    ]
    if args.check:
        for rel in changed:
            print(f"differs: {rel}")
        for rel in stale:
            print(f"not in the map: {rel}")
        sys.exit(1 if changed or stale else 0)
    for rel in stale:
        (args.out / rel).unlink()
    for rel in changed:
        (args.out / rel).parent.mkdir(parents=True, exist_ok=True)
        (args.out / rel).write_text(wanted[rel])
    for folder in sorted(args.out.glob("*"), reverse=True) if args.out.is_dir() else []:
        if folder.is_dir() and not any(folder.iterdir()):
            folder.rmdir()
    contexts = {}
    for rel in wanted:
        contexts[rel.parts[0]] = contexts.get(rel.parts[0], 0) + 1
    summary = ", ".join(f"{count} {context}" for context, count in sorted(contexts.items()))
    print(f"{len(wanted)} icons ({summary}); {len(changed)} written, {len(stale)} removed")


if __name__ == "__main__":
    main()
