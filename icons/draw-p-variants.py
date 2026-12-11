#!/usr/bin/env python3
"""Draw the icons of p-variants/: states that icon set P has no icon for.

    python3 icons/draw-p-variants.py            # writes icons/p-variants/*.svg
    python3 icons/draw-p-variants.py --check    # writes nothing, fails if they would differ

Needs Python 3 and nothing else.

P (Lucide redrawn) has a battery, a wifi fan, signal bars, a speaker, but not
every state the desktop asks an icon for: a battery at 40 % that is charging,
wifi at two bars of four with no route. Those are drawn here, out of the parts
of P's own icon of the family and in its manner: a 24 grid, a stroke of 2,
round ends, square corners on boxes, a badge in the lower right corner with
the drawing cut away around it (as in P's wifi-lock).

The files are written like P's, so they could be added to P. Three things in
them P itself does not use, all plain SVG:
  opacity="0.35"       a dimmed part (the bars of a signal that are not lit)
  class="warning"      a part in the warning colour; also error and success
  fill="currentColor"  a solid part (the charge in a battery)
make-symbolic.py reads them when symbolic-map.toml names them.
"""

import argparse
import re
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent / "p-variants"
HEAD = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" '
    'stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">'
)
SQUARE = ' stroke-linejoin="miter" stroke-linecap="square"'  # how P draws its boxes
DIM = ' opacity="0.35"'


def num(value):
    """A coordinate as P writes them: at most 3 decimals, no trailing zeros."""
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def path(d, extra=""):
    return f'<path d="{d}"{extra}></path>'


def cls(name):
    return f' class="{name}"' if name else ""


# ------------------------------------------------------------------ battery
#
# P's battery: a box from 2,6 to 18,18 and a nub at 22. The charge is a solid
# bar inside it, from 6 to 14 at most. With a badge (charging, on the mains)
# the lower right corner of the box makes way for it and the bar is notched.

BATTERY_BOX = f'<rect x="2" y="6" width="16" height="12"{SQUARE}></rect>'
BATTERY_NUB = path("M22 14v-4")
# The box as P's battery-warning has it, open above and below for a sign inside.
BATTERY_OPEN = [
    path("M14 6L16 6L18 6L18 8L18 16L18 18L16 18L14 18", SQUARE),
    path("M6 18L4 18L2 18L2 16L2 8L2 6L4 6L6 6", SQUARE),
]
# With a badge the right end of the box makes way for it: the badge stands
# where the nub was, and the charge ends a little sooner.
BATTERY_CUT = path("M13.2 18L2 18L2 6L18 6L18 7.8", SQUARE)


def battery_bar(level, colour="", full=14.0):
    """The charge: nothing at 0, a sliver at 10, the whole inside at 100."""
    if level <= 0:
        return []
    right = 6 + (full - 6) * (level - 10) / 90
    if right <= 6:
        return [path("M6 10v4", SQUARE + cls(colour))]
    return [f'<rect x="6" y="10" width="{num(right - 6)}" height="4" fill="currentColor"{SQUARE}{cls(colour)}></rect>']


BOLT = path("m20.8 12-3.5 5h5l-3.5 5")
PLUG = [
    path("M17.4 12v2.5"),
    path("M21.6 12v2.5"),
    path("M17.4 15.5h4.2v1.4a2.1 2.1 0 0 1-4.2 0z", ' fill="currentColor"'),
    path("M19.5 19.5v2.5"),
]


def battery():
    icons = {}
    for level in range(10, 101, 10):
        colour = {10: "error", 20: "warning"}.get(level, "")
        icons[f"battery-level-{level}"] = [*battery_bar(level, colour), BATTERY_NUB, BATTERY_BOX]
    for level in range(0, 101, 10):
        bar = battery_bar(level, "success", full=13.1)
        icons[f"battery-charging-{level}"] = [*bar, BOLT, BATTERY_CUT]
        icons[f"battery-plugged-{level}"] = [*bar, *PLUG, BATTERY_CUT]
    icons["battery-charged"] = [*battery_bar(100, "", full=13.1), BOLT, BATTERY_CUT]
    dim_open = [part.replace("></path>", f"{DIM}></path>") for part in BATTERY_OPEN]
    icons["battery-question-mark"] = [
        path("M7 10a3 2.5 0 016 0c0 1.7-2 1.9-3 3"),
        path("M10 16.5h.01"),
        path("M22 14v-4", DIM),
        *dim_open,
    ]
    icons["battery-x"] = [path("m7.5 9.5 5 5"), path("m12.5 9.5-5 5"), BATTERY_NUB, *BATTERY_OPEN]
    return icons


# ------------------------------------------- what the families share
#
# A state that is not "on" dims the drawing and lays a sign over it, in the
# lower right corner where there is room: an x (not connected), a question
# mark (connected, but it leads nowhere), three dots (busy connecting), a bar
# straight across (switched off by a switch on the computer). "Off" by choice
# is P's own: the drawing as it is, struck through from corner to corner.


def clear(d, extra=""):
    """A sign laid over the drawing; the drawing is cut away around it."""
    return path(d, f'{extra} data-clear="true"')


def dim(parts):
    return [part.replace("></", f"{DIM}></", 1) for part in parts]


def sign_x(x=18.5, y=18.5):
    return [clear(f"M{num(x - 2.5)} {num(y - 2.5)}l5 5"), clear(f"M{num(x + 2.5)} {num(y - 2.5)}l-5 5")]


def sign_question(x=18.5, y=17.5):
    return [
        clear(f"M{num(x - 2.5)} {num(y - 2.5)}a2.5 2.1 0 0 1 5 0c0 1.6-1.7 1.6-2.5 2.9"),
        clear(f"M{num(x)} {num(y + 4)}h.01"),
    ]


def sign_dots(y=20, xs=(6, 12, 18)):
    return [clear(f"M{num(x)} {num(y)}h.01") for x in xs]


SIGN_BAR = [clear("M3 12h18")]
SLASH = [clear("m2 2 20 20")]


# --------------------------------------------------------------------- wifi
#
# P's wifi: a dot and three arcs. Four parts, so five strengths: none of
# them lit up to all of them. P's own wifi-low and wifi-high leave the unlit
# arcs out; here they stay, dimmed, so the icon keeps its size in the top bar.

WIFI = [
    path("M12 20h.01"),
    path("M8.5 16.429a5 5 0 0 1 7 0"),
    path("M5 12.859a10 10 0 0 1 14 0"),
    path("M2 8.82a15 15 0 0 1 20 0"),
]


def wifi():
    icons = {}
    for lit in range(4):
        icons[f"wifi-signal-{lit}"] = [*WIFI[:lit], *dim(WIFI[lit:])]
    # Busy connecting: the dots take the place of the dot and the first arc.
    icons["wifi-ellipsis"] = [*sign_dots(18.5, (6, 12, 18)), *dim(WIFI[2:])]
    icons["wifi-x"] = [*sign_x(), *dim(WIFI)]
    icons["wifi-question-mark"] = [*sign_question(), *dim(WIFI)]
    icons["wifi-switched-off"] = [*SIGN_BAR, *dim(WIFI)]
    return icons


# ------------------------------------------------------------------- signal
#
# P's signal: a dot and four bars. The signs go in the upper left corner,
# which the bars leave empty.

SIGNAL = [path("M2 20h.01"), path("M7 20v-4"), path("M12 20v-8"), path("M17 20V8"), path("M22 4v16")]
# The generation of the network, in letters of P's stroke: two of them 8 wide.
LETTERS = {
    "2": "M2 8a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H4a2 2 0 0 0-2 2v4h8",
    "3": "M2 6h6a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H5M8 12a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H2",
    "4": "M2 6v4a2 2 0 0 0 2 2h6M10 6v12",
    "5": "M10 6H2v6h6a2 2 0 0 1 2 2v2a2 2 0 0 1-2 2H2",
    "G": "M10 8a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-3H6.5",
    "E": "M10 6H2v12h8M2 12h6",
    "H": "M2 6v12M10 6v12M2 12h8",
}


def letter(char, dx):
    """A letter moved to the right: every absolute x in its path data."""
    moved = re.sub(r"([MHL])([\d.]+)", lambda m: m.group(1) + num(float(m.group(2)) + dx), LETTERS[char])
    return path(moved)


def signal():
    icons = {}
    for lit in range(4):
        icons[f"signal-level-{lit}"] = [*SIGNAL[: lit + 1 if lit else 0], *dim(SIGNAL[lit + 1 if lit else 0 :])]
    icons["signal-ellipsis"] = [*sign_dots(6, (3, 8, 13)), *dim(SIGNAL)]
    icons["signal-x"] = [*sign_x(5.5, 6.5), *dim(SIGNAL)]
    icons["signal-question-mark"] = [*sign_question(5.5, 7.5), *dim(SIGNAL)]
    icons["signal-switched-off"] = [*SIGN_BAR, *dim(SIGNAL)]
    icons["signal-off"] = [*SLASH, *SIGNAL]
    for name in ("2G", "3G", "4G", "5G"):
        icons[f"signal-{name.lower()}"] = [letter(name[0], 0), letter(name[1], 12)]
    for name in ("E", "G", "H"):
        icons[f"signal-{name.lower()}"] = [letter(name, 6)]
    return icons


# ------------------------------------------------------------ wired network

PORT = [
    path("M10 8v1"),
    path("M14 8v1"),
    path("M18 8v1"),
    path(
        "M19 17L17.8 17L17.235 18.059L16.765 18.941L16.2 20L15 20L9 20L7.8 20L7.235 18.941L6.765 18.059"
        "L6.2 17L5 17L4 17L2 17L2 15L2 6L2 4L4 4L20 4L22 4L22 6L22 15L22 17L20 17Z",
        SQUARE,
    ),
    path("M6 8v1"),
]


def wired():
    return {
        "ethernet-port-ellipsis": [*sign_dots(12, (7, 12, 17)), *dim(PORT[3:4])],
        "ethernet-port-x": [*sign_x(), *dim(PORT)],
        "ethernet-port-question-mark": [*sign_question(), *dim(PORT)],
    }


# ---------------------------------------------- traffic: the two arrows
#
# P's arrow-right-left: the upper arrow goes out, the lower one comes in.

ARROW_OUT = [path("m16 3 4 4-4 4"), path("M20 7H4")]
ARROW_IN = [path("m8 21-4-4 4-4"), path("M4 17h16")]


def arrows():
    return {
        "arrow-right-left-idle": dim([*ARROW_OUT, *ARROW_IN]),
        "arrow-right-left-out": [*ARROW_OUT, *dim(ARROW_IN)],
        "arrow-right-left-in": [*dim(ARROW_OUT), *ARROW_IN],
        "arrow-right-left-x": [*sign_x(), *dim([*ARROW_OUT, *ARROW_IN])],
        "arrow-right-left-question-mark": [*sign_question(), *dim([*ARROW_OUT, *ARROW_IN])],
        "arrow-right-left-alert": [
            clear("M18.5 14v3.5", cls("error")),
            clear("M18.5 21h.01", cls("error")),
            *dim([*ARROW_OUT, *ARROW_IN]),
        ],
    }


# ---------------------------------------------------------------- bluetooth

RUNE = [path("m7 7 10 10-5 5V2l5 5L7 17")]


def bluetooth():
    return {
        "bluetooth-x": [*sign_x(), *dim(RUNE)],
        "bluetooth-switched-off": [*SIGN_BAR, *dim(RUNE)],
    }


# ---------------------------------------------------------- sound and voice

SPEAKER = path(
    "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416"
    "a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"
)
MIC_STAND = [path("M12 19v3"), path("M19 10v2a7 7 0 0 1-14 0v-2")]
MIC = '<rect x="9" y="2" width="6" height="13" rx="2"{}></rect>'


def sound():
    icons = {
        # Louder than loud: P has two waves and no room for a third.
        "volume-3": [SPEAKER, path("M16 12h5"), path("m15.5 8.5 3.5-3.5"), path("m15.5 15.5 3.5 3.5")],
        "mic-switched-off": [*SIGN_BAR, *dim([*MIC_STAND, MIC.format("")])],
        # How much the microphone picks up: the head fills from below.
        "mic-level-3": [*MIC_STAND, MIC.format(' fill="currentColor"')],
    }
    for level, split in ((1, 12), (2, 8.5)):
        icons[f"mic-level-{level}"] = [
            *MIC_STAND,
            path(f"M9 {num(split)}V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v{num(split - 4)}z", f' fill="currentColor"{DIM}'),
            path(f"M15 {num(split)}V13a2 2 0 0 1-2 2h-2a2 2 0 0 1-2-2V{num(split)}z", ' fill="currentColor"'),
        ]
    return icons


# ------------------------------------------------------- the small families

PLANE = path(
    "M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 "
    ".3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z"
)
SUN_MOON = [
    path("M12 2v2"),
    path(
        "M14.837 16.385a6 6 0 1 1-7.223-7.222c.624-.147.97.66.715 1.248a4 4 0 0 0 5.26 5.259c.589-.255 1.396.09 "
        "1.248.715"
    ),
    path("M16 12a4 4 0 0 0-4-4"),
    path("m19 5-1.256 1.256"),
    path("M20 12h2"),
]


CAMERA = [
    path(
        "M13.997 4L15.19 4L15.757 5.05L16.243 5.95L16.81 7L18.003 7L20 7L22 7L22 9L22 18L22 20L20 20L4 20L2 20L2 18"
        "L2 9L2 7L4 7L5.997 7L7.189 7L7.756 5.952L8.245 5.048L8.812 4L10.004 4Z",
        SQUARE,
    ),
    '<circle cx="12" cy="13" r="3"></circle>',
]


def small():
    return {
        "camera-switched-off": [*SIGN_BAR, *dim(CAMERA)],
        "plane-off": [*SLASH, PLANE],
        "sun-moon-off": [*SLASH, *SUN_MOON],
        # The light under the keys: a row of keys and rays above it.
        "keyboard-light": [
            path("M12 9V6"),
            path("m7.5 10-2-2"),
            path("m16.5 10 2-2"),
            f'<rect x="4" y="14" width="16" height="6"{SQUARE}></rect>',
        ],
    }


FAMILIES = [battery, wifi, signal, wired, arrows, bluetooth, sound, small]


def main():
    parser = argparse.ArgumentParser(description="Draw the icons of p-variants/.")
    parser.add_argument("--check", action="store_true", help="write nothing; fail if the files would differ")
    args = parser.parse_args()
    wanted = {}
    for family in FAMILIES:
        for name, parts in family().items():
            if name in wanted:
                sys.exit(f"{name} is drawn twice")
            wanted[f"{name}.svg"] = HEAD + "".join(parts) + "</svg>"
    have = {p.name: p.read_text() for p in OUT.glob("*.svg")} if OUT.is_dir() else {}
    changed = sorted(name for name, text in wanted.items() if have.get(name) != text)
    stale = sorted(set(have) - set(wanted))
    if args.check:
        for name in changed:
            print(f"differs: {name}")
        for name in stale:
            print(f"not drawn here: {name}")
        sys.exit(1 if changed or stale else 0)
    OUT.mkdir(exist_ok=True)
    for name in stale:
        (OUT / name).unlink()
    for name in changed:
        (OUT / name).write_text(wanted[name])
    print(f"{len(wanted)} icons in p-variants; {len(changed)} written, {len(stale)} removed")


if __name__ == "__main__":
    main()
