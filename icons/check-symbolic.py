#!/usr/bin/env python3
"""Check the Publicus symbolic icons, and have real GTK look them up and draw them.

    python3 icons/check-symbolic.py                # the files, the names, and what must come along from Adwaita
    python3 icons/check-symbolic.py --write        # write icons/from-adwaita.toml again
    python3 icons/check-symbolic.py --p DIR        # also: every icon against the strokes of icon set P drawn by cairo
    python3 icons/check-symbolic.py --sheets DIR   # also: a throwaway icon theme in DIR, looked up and drawn
                                                   # by GTK 3 and GTK 4, as contact sheets next to Adwaita's icons

Needs Python 3.11 and the Adwaita icon theme. --p also needs pycairo, PyGObject
with Rsvg, and skia-pathops (it loads make-symbolic.py). --sheets needs
PyGObject, pycairo, GTK 3 and GTK 4 with their `broadwayd` and
`gtk4-broadwayd`: the windows are drawn on a private display of its own, so
nothing shows on the screen and no setting of the desktop is read or changed.

What is checked. The files are written as make-symbolic.py writes them; every
name is Adwaita's and sits in Adwaita's folder; a name has all the
right-to-left variants Adwaita has; a family named under `families` in the map
is covered whole (an icon of the top bar must not change its hand from one
state to the next). With --p: each icon is its source drawn with strokes,
dimmed parts and cut-away signs included. With --sheets: GTK finds each name
in our theme, in the text colour, drawn as the file says; a dimmed part and a
part in a state colour come out as they do in Adwaita's icon of the same name.

Why icons/from-adwaita.toml exists. GTK (3 and 4) and GNOME Shell look an icon
up theme by theme, and in each theme they try every name of the request before
they go on to the next theme. The Publicus theme comes before Adwaita, so:

 1. A request with fallbacks, `printer-error-symbolic` then `printer-symbolic`
    (GNOME Shell asks for every icon this way), finds our `printer-symbolic`
    and never reaches Adwaita's `printer-error-symbolic`.
 2. A request for a coloured icon also lists the symbolic name, `computer`
    then `computer-symbolic` (file managers ask this way), and finds our
    `computer-symbolic` before Adwaita's coloured `computer`.

Both are cured by copying those few Adwaita icons into the Publicus theme, and
from-adwaita.toml is the list. This check fails when the list is out of date.

The lookup order above, and checking icons by rendering them, are described in
the tools of m3e-gnome (https://github.com/maximeallanic/m3e-gnome, MIT, see
LICENSE-m3e-gnome), which meets the same two problems with Material Symbols.
"""

import argparse
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import time
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
MAP = HERE / "symbolic-map.toml"
OURS = HERE / "symbolic"
FROM_ADWAITA = HERE / "from-adwaita.toml"
MOREWAITA = HERE.parent / "sources" / "morewaita"

# What a file may be: the plain path, then a dimmed one, then the coloured
# ones, each at most once and at least one of them. No stroke anywhere: GTK 3
# and GNOME Shell colour an icon by its fill.
D = r'd="[MLQCZ0-9. -]+"'
SVG = re.compile(
    r'<svg xmlns="http://www\.w3\.org/2000/svg" width="16px" height="16px" viewBox="0 0 16 16">'
    rf'(?=<path)(<path fill="#2e3436" {D}/>)?(<path fill="#2e3436" fill-opacity="0\.35" {D}/>)?'
    rf'(<path fill="#33d17a" {D} class="success"/>)?(<path fill="#ff7800" {D} class="warning"/>)?'
    rf'(<path fill="#e01b24" {D} class="error"/>)?</svg>\n'
)
# Adwaita's own sections, for the folders MoreWaita's index does not have.
CONTEXTS = {
    "actions": "Actions",
    "apps": "Applications",
    "categories": "Categories",
    "devices": "Devices",
    "emblems": "Emblems",
    "emotes": "Emotes",
    "legacy": "Legacy",
    "mimetypes": "MimeTypes",
    "places": "Places",
    "status": "Status",
    "ui": "UI",
}
SIZES = (16, 24, 32)


# ------------------------------------------------------------ what is there


def adwaita_dir():
    dirs = os.environ.get("XDG_DATA_DIRS", "").split(":") + ["/usr/share", "/usr/local/share"]
    for base in dirs:
        theme = Path(base) / "icons" / "Adwaita"
        if (theme / "symbolic" / "places" / "folder-symbolic.svg").is_file():
            return theme
    sys.exit("the Adwaita icon theme was not found on this computer")


def read_map():
    with open(MAP, "rb") as fh:
        data = tomllib.load(fh)
    icons = {}
    for context, table in data.items():
        if isinstance(table, dict):
            for name, value in table.items():
                options = {"from": value} if isinstance(value, str) else dict(value)
                icons[name] = (context, options)
    return icons


def names_in(theme, symbolic):
    """{icon name: [relative path of each file]} of a theme folder, either
    its symbolic icons or all the others."""
    found = {}
    if not theme.is_dir():
        return found
    for top in sorted(theme.iterdir()):
        if not top.is_dir() or (top.name == "symbolic") != symbolic:
            continue
        for path in sorted(top.glob("*/*")):
            if path.suffix in (".svg", ".png"):
                found.setdefault(path.stem, []).append(str(path.relative_to(theme)))
    return found


def plain(name):
    """`go-next-symbolic-rtl` and `edit-clear-rtl-symbolic` without the rtl."""
    return name.replace("-symbolic-rtl", "-symbolic").replace("-rtl-symbolic", "-symbolic")


def fallbacks(name):
    """The names GLib tries after `name` when it is asked for fallbacks:
    a-b-c-symbolic, a-b-symbolic, a-symbolic."""
    base = name.removesuffix("-symbolic")
    out = []
    while "-" in base:
        base = base.rsplit("-", 1)[0]
        out.append(base + "-symbolic")
    return out


def needed_from_adwaita(icons, adwaita, morewaita):
    """(symbolic, colour): the Adwaita files to copy into the theme, each a
    list of (relative path, reason)."""
    adw_symbolic = names_in(adwaita, True)
    adw_colour = names_in(adwaita, False)
    mw_symbolic = names_in(morewaita, True)
    mw_colour = names_in(morewaita, False)
    in_theme = set(icons) | set(mw_symbolic)
    symbolic = []
    for name in sorted(adw_symbolic):
        if name in in_theme or not name.endswith("-symbolic"):
            continue
        hit = next((f for f in fallbacks(name) if f in in_theme), None)
        if hit:
            whose = "" if hit in icons else "MoreWaita's "
            symbolic.append((adw_symbolic[name][0], f"hidden by {whose}{hit}"))
    colour = []
    for base in sorted({plain(name).removesuffix("-symbolic") for name in icons}):
        if base in adw_colour and base not in mw_colour:
            scalable = [p for p in adw_colour[base] if p.startswith("scalable/")]
            colour.append(((scalable or adw_colour[base])[0], f"hidden by {base}-symbolic"))
    return symbolic, colour


def from_adwaita_text(symbolic, colour, adwaita):
    version = ""
    try:
        out = subprocess.run(
            ["rpm", "-q", "--qf", "%{VERSION}", "adwaita-icon-theme"], capture_output=True, text=True, check=True
        ).stdout.strip()
        version = f" {out}"
    except (OSError, subprocess.CalledProcessError):
        pass
    lines = [
        "# What the installer copies from the Adwaita icon theme of the computer into",
        "# the Publicus icon theme, to the same place (symbolic/status/x.svg stays",
        "# symbolic/status/x.svg), unless the theme already has that file.",
        "#",
        "# GTK and GNOME Shell try every name of a request in one theme before they go",
        "# on to the next, and the Publicus theme comes before Adwaita. Without these",
        "# copies our icons would stand in for Adwaita icons they were not drawn for:",
        "#",
        "#   symbolic: a more exact symbolic icon of Adwaita that a request with",
        "#             fallbacks would no longer reach (printer-error-symbolic falls",
        "#             back to printer-symbolic, which is ours).",
        "#   colour:   the coloured icon of the same name, which a file manager asks",
        "#             for together with the symbolic one (computer, then",
        "#             computer-symbolic). Folders are in the list too: the installer",
        "#             already takes those from Adwaita to paint them green.",
        "#",
        "# The rule, for an installer that would rather work it out than read a list:",
        "# for every x-symbolic in the theme, take Adwaita's coloured x if the theme",
        "# has none; and take every symbolic icon of Adwaita that the theme lacks but",
        "# whose shorter names (a-b-c-symbolic: a-b-symbolic, a-symbolic) it has.",
        "#",
        f"# Written by `python3 icons/check-symbolic.py --write` against Adwaita{version}",
        "# and the MoreWaita in sources/. The same script fails when it is out of date.",
        "",
        "symbolic = [",
    ]
    lines += [f'    "{path}",  # {why}' for path, why in symbolic]
    lines += ["]", "", "colour = ["]
    lines += [f'    "{path}",' for path, _why in colour]
    lines += ["]", ""]
    return "\n".join(lines)


def static_checks(icons, adwaita, morewaita, write):
    problems = []
    files = {p.stem: p for p in OURS.glob("*/*.svg")}
    for name, (context, _options) in icons.items():
        path = OURS / context / f"{name}.svg"
        if not path.is_file():
            problems.append(f"{name}: in the map but not made (run make-symbolic.py)")
        elif not SVG.fullmatch(path.read_text()):
            problems.append(f"{name}: not filled paths on a 16 px canvas, written as make-symbolic.py writes them")
    for name, path in files.items():
        if name not in icons or icons[name][0] != path.parent.name:
            problems.append(f"{path.relative_to(HERE)}: not in the map (run make-symbolic.py)")

    adw = names_in(adwaita, True)
    for name, (context, _options) in icons.items():
        if name not in adw:
            problems.append(f"{name}: Adwaita has no icon of this name")
        elif f"symbolic/{context}/{name}.svg" not in adw[name]:
            problems.append(f"{name}: Adwaita keeps it in {adw[name][0]}, the map says {context}")
    for name in sorted(adw):
        if name not in icons and plain(name) != name and plain(name) in icons:
            problems.append(f"{name}: Adwaita has this right-to-left variant of {plain(name)}, the map does not")

    with open(MAP, "rb") as fh:
        families = tomllib.load(fh).get("families", [])
    for family in families:
        members = {n for n in adw if n.startswith(family + "-")}
        missing = sorted(members - set(icons))
        if missing and len(missing) < len(members):
            problems.append(f"the {family} family is covered in part: Adwaita also has " + ", ".join(missing))
        if not members:
            problems.append(f"families: Adwaita has no {family} icons")

    symbolic, colour = needed_from_adwaita(icons, adwaita, morewaita)
    text = from_adwaita_text(symbolic, colour, adwaita)
    if write:
        FROM_ADWAITA.write_text(text)
        print(f"wrote {FROM_ADWAITA.relative_to(HERE.parent)}")
    else:
        listed = tomllib.loads(FROM_ADWAITA.read_text()) if FROM_ADWAITA.is_file() else {}
        if listed.get("symbolic") != [p for p, _ in symbolic] or listed.get("colour") != [p for p, _ in colour]:
            problems.append("from-adwaita.toml is out of date (run check-symbolic.py --write)")
    return problems, symbolic, colour


# --------------------------------------------- against the strokes of set P


def load_generator():
    sys.dont_write_bytecode = True  # no __pycache__ next to the icons
    spec = importlib.util.spec_from_file_location("make_symbolic", HERE / "make-symbolic.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def compare_with_p(icons, p_dir):
    """Draw the fitted centre lines of each icon with cairo's own stroking and
    compare with the icon file drawn by librsvg, at 192 px. Cairo shares no
    code with Skia, which made the outlines."""
    import cairo
    import gi

    gi.require_version("Rsvg", "2.0")
    from gi.repository import Rsvg

    ms = load_generator()
    size = 192
    zoom = size / ms.SIZE
    caps = {"round": cairo.LINE_CAP_ROUND, "square": cairo.LINE_CAP_SQUARE, "butt": cairo.LINE_CAP_BUTT}
    joins = {"round": cairo.LINE_JOIN_ROUND, "miter": cairo.LINE_JOIN_MITER, "bevel": cairo.LINE_JOIN_BEVEL}
    problems = []
    worst = 0
    for name, (context, options) in icons.items():
        o = ms.settings({k: v for k, v in options.items() if k != "from"})
        shapes = ms.read_icon(ms.find_source(p_dir, options["from"]))
        if o["layer"]:
            shapes = [(sub, cap, join, (look[0] or o["layer"], *look[1:])) for sub, cap, join, look in shapes]
        for _ in range(o["rotate"] % 4):
            shapes = ms.map_points(shapes, lambda p: (ms.GRID - p[1], p[0]))
        k = ms.SIZE / ms.GRID * o["scale"]
        dx, dy = o["shift"]
        shapes = ms.map_points(
            shapes, lambda p: ((p[0] - 12) * k + 8 + dx, (p[1] - 12) * k + 8 + dy)  # noqa: B023
        )
        if o["fit_to_grid"]:
            shapes = ms.fit(shapes, o["stroke"], ms.NOMINAL * o["scale"], o["level"])
        def draw(layer_shapes, wider=0.0):
            """Those shapes, stroked by cairo, as a mask of their own."""
            mask = cairo.ImageSurface(cairo.FORMAT_A8, size, size)
            cr = cairo.Context(mask)
            cr.scale(zoom, zoom)
            if o["mirror"]:
                cr.translate(ms.SIZE, 0)
                cr.scale(-1, 1)
            cr.set_line_width(o["stroke"] + wider)
            cr.set_miter_limit(4)
            for subpaths, cap, join, (_layer, solid, _clear) in layer_shapes:
                cr.set_line_cap(caps[cap])
                cr.set_line_join(joins[join])
                for segs, closed in subpaths:
                    for seg in segs:
                        if seg[0] == "M":
                            cr.move_to(*seg[1])
                        elif seg[0] == "L":
                            cr.line_to(*seg[1])
                        elif seg[0] == "C":
                            cr.curve_to(*seg[1], *seg[2], *seg[3])
                        else:
                            x0, y0 = cr.get_current_point()
                            (cx, cy), (x, y) = seg[1], seg[2]
                            cr.curve_to(
                                x0 + 2 / 3 * (cx - x0),
                                y0 + 2 / 3 * (cy - y0),
                                x + 2 / 3 * (cx - x),
                                y + 2 / 3 * (cy - y),
                                x,
                                y,
                            )
                    if closed:
                        cr.close_path()
                        if o["fill"] or solid or ms.dot(segs, ms.NOMINAL * o["scale"]):
                            cr.fill_preserve()
                    cr.stroke()
            return mask

        # Each part in the colour the file gives it: a dimmed part at its
        # opacity, a part in a state colour in the stand-in for that colour.
        # Around a badge the rest is cut away.
        badges = [shape for shape in shapes if shape[3][2]]
        want = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
        cr = cairo.Context(want)
        for kind in ms.LAYERS:
            mine = [shape for shape in shapes if shape[3][0] == kind]
            if not mine:
                continue
            layer = cairo.ImageSurface(cairo.FORMAT_A8, size, size)
            lc = cairo.Context(layer)
            lc.mask_surface(draw([shape for shape in mine if not shape[3][2]]), 0, 0)
            if badges:
                lc.set_operator(cairo.OPERATOR_DEST_OUT)
                lc.mask_surface(draw(badges, 2 * ms.CLEAR), 0, 0)
                lc.set_operator(cairo.OPERATOR_OVER)
                lc.mask_surface(draw([shape for shape in mine if shape[3][2]]), 0, 0)
            red, green, blue = rgb(re.search(r'fill="(#\w+)"', ms.PATHS[kind]).group(1))
            cr.set_source_rgba(red / 255, green / 255, blue / 255, float(ms.DIM) if kind == "dim" else 1.0)
            cr.mask_surface(layer, 0, 0)
        got = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
        rect = Rsvg.Rectangle()
        rect.x, rect.y, rect.width, rect.height = 0, 0, size, size
        Rsvg.Handle.new_from_file(str(OURS / context / f"{name}.svg")).render_document(cairo.Context(got), rect)
        a, b = bytes(want.get_data()), bytes(got.get_data())
        off = sum(
            1
            for i in range(0, len(a), 4)
            if a[i : i + 4] != b[i : i + 4]
            and max(abs(a[i + c] - b[i + c]) for c in range(4)) > 40  # a dimmed part is 89 of 255
        )
        worst = max(worst, off)
        if off > 48:  # of 36,864 pixels; the two differ a little along curves and at joins
            problems.append(f"{name}: differs from the strokes of {options['from']} in {off} pixels at {size} px")
    print(f"compared with the strokes of the sources (most pixels off in one icon: {worst} of {size * size})")
    return problems


# ------------------------------------------------------- the throwaway theme


def link_files(source, target):
    target.mkdir(parents=True, exist_ok=True)
    for path in source.iterdir():
        if path.suffix in (".svg", ".png") and not (target / path.name).is_symlink():
            (target / path.name).symlink_to(path.absolute())


def build_theme(root, icons, adwaita, morewaita, symbolic, colour):
    """An icon theme `Publicus` as the installer makes it: MoreWaita, our
    icons over it, and the Adwaita icons of from-adwaita.toml. Links instead
    of copies wherever the files are not ours."""
    theme = root / "data" / "icons" / "Publicus"
    if theme.exists():
        shutil.rmtree(theme)
    theme.mkdir(parents=True)
    (root / "config").mkdir(exist_ok=True)
    sections = {}
    if (morewaita / "index.theme").is_file():
        index = (morewaita / "index.theme").read_text()
        head, *rest = re.split(r"^(?=\[(?!Icon Theme\]))", index, flags=re.M)
        for block in rest:
            sections[block[1 : block.index("]")]] = block.strip()
        head = re.sub(r"^Name=.*$", "Name=Publicus", head, flags=re.M)
        for folder in list(sections):
            source = morewaita / folder
            if source.is_dir():
                link_files(source, theme / folder)
    else:
        head = "[Icon Theme]\nName=Publicus\nComment=test\nInherits=Adwaita,AdwaitaLegacy,hicolor\nDirectories=\n"
    for name, (context, _options) in icons.items():
        target = theme / "symbolic" / context / f"{name}.svg"
        target.parent.mkdir(parents=True, exist_ok=True)
        if target.is_symlink() or target.exists():
            target.unlink()
        shutil.copy(OURS / context / f"{name}.svg", target)
        sections.setdefault(
            f"symbolic/{context}",
            f"[symbolic/{context}]\nContext={CONTEXTS[context]}\nSize=16\nMinSize=8\nMaxSize=512\nType=Scalable",
        )
    for path, _why in symbolic + colour:
        target = theme / path
        target.parent.mkdir(parents=True, exist_ok=True)
        if not target.exists():
            target.symlink_to(adwaita / path)
        folder = str(Path(path).parent)
        top, context = folder.split("/")
        if top == "symbolic":
            section = f"[{folder}]\nContext={CONTEXTS[context]}\nSize=16\nMinSize=8\nMaxSize=512\nType=Scalable"
        else:  # what the installer writes for scalable/status
            section = f"[{folder}]\nSize=96\nContext={CONTEXTS[context]}\nMinSize=16\nMaxSize=512\nType=Scalable"
        sections.setdefault(folder, section)
    head = re.sub(r"^Directories=.*$", "Directories=" + ",".join(sections), head.strip(), flags=re.M)
    (theme / "index.theme").write_text(head + "\n\n" + "\n\n".join(sections.values()) + "\n")
    tool = shutil.which("gtk-update-icon-cache") or shutil.which("gtk4-update-icon-cache")
    if tool:  # the installer makes the cache too
        subprocess.run([tool, "-q", "-f", "-t", str(theme)], check=False)
    return theme


def layers_of(svg):
    """Which kinds of path an icon file has: plain, dim, success, warning, error."""
    found = []
    for tag in re.findall(r"<path [^>]*>", svg):
        kind = re.search(r'class="(\w+)"', tag)
        found.append(kind.group(1) if kind else "dim" if "fill-opacity" in tag else "plain")
    return found


def sheets(root, icons, adwaita, morewaita, symbolic, colour):
    root.mkdir(parents=True, exist_ok=True)
    theme = build_theme(root, icons, adwaita, morewaita, symbolic, colour)
    adw = names_in(adwaita, True)
    items = []
    for name, (context, _options) in icons.items():
        rtl = name.endswith("-symbolic-rtl")
        items.append(
            {
                "name": name,
                "ask": name.removesuffix("-rtl") if rtl else name,
                "rtl": rtl,
                "file": str(theme / "symbolic" / context / f"{name}.svg"),
                "adwaita": str(adwaita / adw[name][0]) if name in adw else None,
                "layers": layers_of((OURS / context / f"{name}.svg").read_text()),
            }
        )
    job = {
        "theme": str(theme),
        "out": str(root),
        "items": items,
        "symbolic": [Path(p).stem for p, _ in symbolic],
        "colour": [Path(p).stem for p, _ in colour],
    }
    (root / "job.json").write_text(json.dumps(job))
    env = {k: v for k, v in os.environ.items() if k not in ("GTK_THEME", "WAYLAND_DISPLAY", "DISPLAY", "GTK_MODULES")}
    env.update(
        XDG_DATA_HOME=str(root / "data"),
        XDG_CONFIG_HOME=str(root / "config"),
        GDK_BACKEND="broadway",
        GSETTINGS_BACKEND="memory",
        GTK_A11Y="none",
        NO_AT_BRIDGE="1",
    )
    problems = []
    for version, daemon, display in (("4", "gtk4-broadwayd", 93), ("3", "broadwayd", 94)):
        if not shutil.which(daemon):
            problems.append(f"GTK {version}: {daemon} is not installed, no sheets")
            continue
        server = subprocess.Popen(
            [daemon, "--address", "127.0.0.1", "--port", str(18000 + display), f":{display}"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            time.sleep(0.8)
            done = subprocess.run(
                [sys.executable, str(Path(__file__).resolve()), "--render", version, str(root / "job.json")],
                env={**env, "BROADWAY_DISPLAY": f":{display}"},
                capture_output=True,
                text=True,
                timeout=300,
            )
        finally:
            server.terminate()
            server.wait()
        try:
            result = json.loads(done.stdout.strip().splitlines()[-1])
        except (IndexError, ValueError):
            problems.append(f"GTK {version}: the renderer failed: {done.stderr.strip()[-600:]}")
            continue
        print(
            f"GTK {result['gtk']}: {result['looked_up']} lookups; {result['drawn']} icons drawn, their colour read "
            f"and their shape compared with the file (most pixels off in one icon: {result['worst']})"
        )
        for sheet in result["sheets"]:
            print(f"  {sheet}")
        problems += [f"GTK {version}: {p}" for p in result["problems"]]
    return problems


# --------------------------------------- inside GTK (run by `sheets` above)

SCHEMES = {
    # name: (background, text colour); the text colours are Adwaita's.
    "dark": ("#242428", "#ffffff"),
    "light": ("#fafafb", "#323238"),
}
STATES = {"warning": "#e5a50a", "error": "#e01b24", "success": "#2ec27e"}
PROBE = "#c800c8"  # a colour no icon file has, to prove the recolouring
CSS = (
    "".join(f".{n} {{ background: {bg}; color: {fg}; }}" for n, (bg, fg) in SCHEMES.items())
    + "".join(f".{n} {{ color: {c}; }}" for n, c in STATES.items())
    + f".probe {{ color: {PROBE}; }} .name {{ font-size: 11px; }} .title {{ font-size: 13px; font-weight: bold; }}"
)
# Icons of ours with a part that Adwaita's icon of the same name has too.
PARTS = [
    ("network-wireless-signal-none-symbolic", "dim"),
    ("network-idle-symbolic", "dim"),
    ("network-cellular-signal-none-symbolic", "dim"),
    ("battery-level-50-charging-symbolic", "success"),
    ("battery-level-20-symbolic", "warning"),
    ("battery-level-0-symbolic", "error"),
    ("network-error-symbolic", "error"),
]
ROWS = 56  # per column of a sheet
COLUMNS = 3


def rgb(colour):
    return tuple(int(colour[i : i + 2], 16) for i in (1, 3, 5))


def render(version, job):
    """Look every icon up and draw the sheets with GTK `version`. Prints one
    line of JSON. The toolkit differences are in the small classes below."""
    import cairo
    import gi

    gi.require_version("Gtk", f"{version}.0")
    from gi.repository import Gio, GLib, Gtk

    problems = []

    if version == "4":
        gi.require_version("Gdk", "4.0")
        from gi.repository import Gdk

        Gtk.init()
        display = Gdk.Display.get_default()
        settings = Gtk.Settings.get_for_display(display)
        icon_theme = Gtk.IconTheme.get_for_display(display)
        provider = Gtk.CssProvider()
        provider.load_from_string(CSS)
        Gtk.StyleContext.add_provider_for_display(display, provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)
        RTL, LTR = Gtk.TextDirection.RTL, Gtk.TextDirection.LTR

        def found(name=None, gicon=None, size=16, rtl=False):
            direction = RTL if rtl else LTR
            if gicon is not None:
                paintable = icon_theme.lookup_by_gicon(gicon, size, 1, direction, 0)
            else:
                paintable = icon_theme.lookup_icon(name, None, size, 1, direction, 0)
            file = paintable.get_file()
            return file.get_path() if file else None

        def image(px, name=None, path=None, rtl=False, css=()):
            if path:
                widget = Gtk.Image.new_from_gicon(Gio.FileIcon.new(Gio.File.new_for_path(path)))
            else:
                widget = Gtk.Image.new_from_icon_name(name)
            widget.set_pixel_size(px)
            widget.set_halign(Gtk.Align.CENTER)
            widget.set_valign(Gtk.Align.CENTER)
            if rtl:
                widget.set_direction(RTL)
            for cls in css:
                widget.add_css_class(cls)
            return widget

        def label(text, cls):
            widget = Gtk.Label(label=text, xalign=0)
            widget.add_css_class(cls)
            return widget

        def classed(widget, cls):
            widget.add_css_class(cls)

        def draw(root):
            """The widget tree as a cairo surface, and a function giving the
            rectangle of a widget in it."""
            window = Gtk.Window()
            window.set_child(root)
            window.present()
            loop = GLib.MainLoop()
            state = {}

            def grab():
                width, height = root.get_width(), root.get_height()
                snapshot = Gtk.Snapshot()
                Gtk.WidgetPaintable.new(root).snapshot(snapshot, width, height)
                node = snapshot.to_node()
                if node is None:
                    return True
                surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
                node.draw(cairo.Context(surface))
                state["surface"] = surface
                loop.quit()
                return False

            GLib.timeout_add(250, grab)
            GLib.timeout_add_seconds(60, loop.quit)
            loop.run()

            def where(widget):
                ok, rect = widget.compute_bounds(root)
                return (int(rect.get_x()), int(rect.get_y()), int(rect.get_width()), int(rect.get_height()))

            return state.get("surface"), where, window.destroy

    else:
        settings = Gtk.Settings.get_default()
        icon_theme = Gtk.IconTheme.get_default()
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode())
        from gi.repository import Gdk

        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)
        RTL = Gtk.TextDirection.RTL

        def found(name=None, gicon=None, size=16, rtl=False):
            flags = Gtk.IconLookupFlags.DIR_RTL if rtl else Gtk.IconLookupFlags.DIR_LTR
            if gicon is not None:
                info = icon_theme.lookup_by_gicon(gicon, size, flags)
            else:
                info = icon_theme.lookup_icon(name, size, flags)
            return info.get_filename() if info else None

        def image(px, name=None, path=None, rtl=False, css=()):
            if path:
                widget = Gtk.Image.new_from_gicon(Gio.FileIcon.new(Gio.File.new_for_path(path)), Gtk.IconSize.MENU)
            else:
                widget = Gtk.Image.new_from_icon_name(name, Gtk.IconSize.MENU)
            widget.set_pixel_size(px)
            widget.set_halign(Gtk.Align.CENTER)
            widget.set_valign(Gtk.Align.CENTER)
            if rtl:
                widget.set_direction(RTL)
            for cls in css:
                widget.get_style_context().add_class(cls)
            return widget

        def label(text, cls):
            widget = Gtk.Label(label=text, xalign=0)
            widget.get_style_context().add_class(cls)
            return widget

        def classed(widget, cls):
            widget.get_style_context().add_class(cls)

        def draw(root):
            window = Gtk.OffscreenWindow()
            window.add(root)
            window.show_all()
            GLib.timeout_add(400, Gtk.main_quit)
            Gtk.main()
            surface = window.get_surface()
            image_surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, root.get_allocated_width(), root.get_allocated_height())
            cr = cairo.Context(image_surface)
            cr.set_source_surface(surface, 0, 0)
            cr.paint()

            def where(widget):
                x, y = widget.translate_coordinates(root, 0, 0)
                return (x, y, widget.get_allocated_width(), widget.get_allocated_height())

            return image_surface, where, window.destroy

    settings.set_property("gtk-icon-theme-name", "Publicus")
    gtk = f"{Gtk.get_major_version()}.{Gtk.get_minor_version()}.{Gtk.get_micro_version()}"

    # 1. Lookups: every name, at the sizes GTK and the Shell use, must come
    #    from our file; the icons of from-adwaita.toml must be reached.
    looked_up = 0
    for item in job["items"]:
        for size in (8, 12, 16, 24, 32, 48, 64, 96):
            looked_up += 1
            got = found(item["ask"], size=size, rtl=item["rtl"])
            if got is None or os.path.realpath(got) != os.path.realpath(item["file"]):
                problems.append(f"{item['name']} at {size} px comes from {got}")
                break
    for name in job["symbolic"]:
        looked_up += 1
        got = found(gicon=Gio.ThemedIcon.new_with_default_fallbacks(name))
        if got is None or Path(got).stem != name:
            problems.append(f"{name} asked with fallbacks comes from {got}")
    for name in job["colour"]:
        looked_up += 1
        got = found(gicon=Gio.ThemedIcon.new(name), size=48)
        if got is None or "-symbolic" in Path(got).name:
            problems.append(f"the coloured {name} comes from {got}")

    # 2. Sheets.
    def ink(surface, rect, background):
        """The colour in a rectangle that is furthest from the background,
        and how far the darkest pixel lies below a dark background."""
        data, stride = surface.get_data(), surface.get_stride()
        x0, y0, w, h = rect
        best, far = background, 0
        for y in range(y0, y0 + h):
            for x in range(x0, x0 + w):
                b, g, r = data[y * stride + 4 * x], data[y * stride + 4 * x + 1], data[y * stride + 4 * x + 2]
                d = abs(r - background[0]) + abs(g - background[1]) + abs(b - background[2])
                if d > far:
                    best, far = (r, g, b), d
        return best

    def close(a, b, tolerance):
        return all(abs(x - y) <= tolerance for x, y in zip(a, b))

    gi.require_version("Rsvg", "2.0")
    from gi.repository import Rsvg

    def misdrawn(surface, rect, background, colour, file):
        """How many pixels GTK drew differently from the file as librsvg
        draws it. GTK colours a symbolic icon by forcing the fill of its
        shapes: an icon that still had a stroke comes out as solid blobs, in
        the right colour. This is the check that sees that. It also sees a
        dimmed part drawn at full strength, or not at all."""
        x0, y0, w, h = rect
        plain_svg = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
        box = Rsvg.Rectangle()
        box.x, box.y, box.width, box.height = 0, 0, w, h
        Rsvg.Handle.new_from_file(file).render_document(cairo.Context(plain_svg), box)
        want, want_stride = plain_svg.get_data(), plain_svg.get_stride()
        data, stride = surface.get_data(), surface.get_stride()
        span = max(abs(c - b) for c, b in zip(colour, background))
        off = 0
        for y in range(h):
            for x in range(w):
                at = (y0 + y) * stride + 4 * (x0 + x)
                got = max(abs(data[at + 2 - i] - background[i]) for i in range(3)) / span
                b, g, r, alpha = want[y * want_stride + 4 * x : y * want_stride + 4 * x + 4]
                if alpha and (max(b, g, r) - min(b, g, r)) * 255 / alpha > 60:
                    # A part in a state colour: GTK paints it in the colour
                    # of the theme, so only that it is there can be told.
                    off += alpha > 128 and got < 0.15
                elif abs(got - alpha / 255) > 0.5:
                    off += 1
        return off

    def towards(got, background, colour, low=0.55, high=1.0):
        """Whether an ink colour is the text colour laid over the background.
        A slanted stroke has no fully covered pixel at 16 px, so more than
        half way counts. On the dark sheets this tells a recoloured icon from
        one left in the dark grey of its file. For an icon that is dimmed
        all over, `low` and `high` say how far towards the text colour."""
        for g, bg, fg in zip(got, background, colour):
            if not min(bg, fg) - 12 <= g <= max(bg, fg) + 12:
                return False
            if abs(fg - bg) > 40 and not low <= (g - bg) / (fg - bg) <= high + 0.05:
                return False
        return True

    def vivid(surface, rect):
        """The most colourful pixel in a rectangle: the state colour of an
        icon that has a part in one."""
        data, stride = surface.get_data(), surface.get_stride()
        x0, y0, w, h = rect
        best, most = (0, 0, 0), -1
        for y in range(y0, y0 + h):
            for x in range(x0, x0 + w):
                b, g, r = data[y * stride + 4 * x], data[y * stride + 4 * x + 1], data[y * stride + 4 * x + 2]
                if max(r, g, b) - min(r, g, b) > most:
                    best, most = (r, g, b), max(r, g, b) - min(r, g, b)
        return best

    sheets_written = []
    drawn = 0
    worst = [0]  # the most pixels any icon was off from its file

    def grid_page(title, scheme, chunk):
        nonlocal drawn
        background, colour = (rgb(c) for c in SCHEMES[scheme])
        outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
        classed(outer, scheme)
        head = label(f"  {title}   (each row: name, Adwaita at 16 24 32 px, Publicus at 16 24 32 px)", "title")
        columns = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=28)
        pack = (lambda box, child: box.append(child)) if version == "4" else (lambda box, child: box.pack_start(child, False, False, 0))
        pack(outer, head)
        pack(outer, columns)
        cells = []
        for start in range(0, len(chunk), ROWS):
            grid = Gtk.Grid(column_spacing=7, row_spacing=3)
            for row, item in enumerate(chunk[start : start + ROWS]):
                text = label(item["name"].replace("-symbolic", "~"), "name")
                text.set_size_request(230, -1)
                grid.attach(text, 0, row, 1, 1)
                for i, px in enumerate(SIZES):
                    if item["adwaita"]:
                        grid.attach(image(px, path=item["adwaita"]), 1 + i, row, 1, 1)
                    ours = image(px, name=item["ask"], rtl=item["rtl"])
                    grid.attach(ours, 4 + i, row, 1, 1)
                    cells.append((item["name"], px, ours, item["file"], item["layers"]))
                gap = Gtk.Box()
                gap.set_size_request(8, -1)
                grid.attach(gap, 7, row, 1, 1)
            pack(columns, grid)
        surface, where, close_window = draw(outer)
        if surface is None:
            problems.append(f"{title}: GTK drew nothing")
            return
        for name, px, widget, file, layers in cells:
            drawn += 1
            got = ink(surface, where(widget), background)
            if set(layers) - {"plain", "dim"}:
                pass  # a part in a state colour: the last sheet is about those
            elif layers == ["dim"] and not towards(got, background, colour, 0.2, 0.5):
                problems.append(f"{name} at {px} px on {scheme}: drawn in {got}, not dimmed from {colour}")
            elif "plain" in layers and not towards(got, background, colour):
                problems.append(f"{name} at {px} px on {scheme}: drawn in {got}, text colour is {colour}")
            off = misdrawn(surface, where(widget), background, colour, file)
            worst[0] = max(worst[0], off)
            if off > px * px // 50:
                problems.append(f"{name} at {px} px on {scheme}: {off} pixels are not as the file draws them")
        path = os.path.join(job["out"], f"gtk{version}-{scheme}-{title.split()[-1]}.png")
        surface.write_to_png(path)
        sheets_written.append(path)
        close_window()

    def colour_page():
        """The icons a dialog colours (warning, error, success), and a probe
        in a colour no file contains: ours must take the colour of the text
        exactly as Adwaita's do."""
        nonlocal drawn
        names = [i for i in job["items"] if i["name"].startswith("dialog-") or i["name"] in ("folder-symbolic", "edit-copy-symbolic")]
        by_name = {i["name"]: i for i in job["items"]}
        parts = []
        outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        pack = (lambda box, child: box.append(child)) if version == "4" else (lambda box, child: box.pack_start(child, False, False, 0))
        cells = []
        for scheme in SCHEMES:
            block = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6)
            classed(block, scheme)
            pack(block, label("  text colour, .warning, .error, .success, probe: Adwaita then Publicus, at 16 and 32 px", "title"))
            grid = Gtk.Grid(column_spacing=7, row_spacing=3)
            for row, item in enumerate(names):
                text = label(item["name"].replace("-symbolic", "~"), "name")
                text.set_size_request(230, -1)
                grid.attach(text, 0, row, 1, 1)
                column = 1
                for state in (None, *STATES, "probe"):
                    css = (state,) if state else ()
                    for px in (16, 32):
                        theirs = image(px, path=item["adwaita"], css=css)
                        ours = image(px, name=item["ask"], css=css)
                        grid.attach(theirs, column, row, 1, 1)
                        grid.attach(ours, column + 2, row, 1, 1)
                        cells.append((item["name"], scheme, state, px, theirs, ours))
                        column += 1
                    column += 2
                    gap = Gtk.Box()
                    gap.set_size_request(10, -1)
                    grid.attach(gap, column, row, 1, 1)
                    column += 1
            pack(block, grid)
            # Icons that have a dimmed part or a part in a state colour of
            # their own, next to Adwaita's icon of the same name that has it too.
            pack(block, label("  dimmed and coloured parts: Adwaita then Publicus, at 16 and 32 px", "title"))
            row_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
            for name, kind in PARTS:
                item = by_name.get(name)
                if not item or not item["adwaita"]:
                    problems.append(f"{name}: not there to compare its {kind} part with Adwaita's")
                    continue
                if kind not in item["layers"]:
                    problems.append(f"{name}: has no {kind} part")
                for px in (16, 32):
                    theirs, ours = image(px, path=item["adwaita"]), image(px, name=item["ask"])
                    pack(row_box, theirs)
                    pack(row_box, ours)
                    parts.append((name, scheme, kind, px, theirs, ours))
            pack(block, row_box)
            pack(outer, block)
        surface, where, close_window = draw(outer)
        if surface is None:
            problems.append("colours: GTK drew nothing")
            return
        for name, scheme, kind, px, theirs, ours in parts:
            drawn += 1
            pick = (lambda w: ink(surface, where(w), rgb(SCHEMES[scheme][0]))) if kind == "dim" else (lambda w: vivid(surface, where(w)))
            a, b = pick(theirs), pick(ours)
            if not close(a, b, 45):
                problems.append(f"{name} at {px} px on {scheme}: the {kind} part is {b}, Adwaita's is {a}")
        for name, scheme, state, px, theirs, ours in cells:
            drawn += 1
            background = rgb(SCHEMES[scheme][0])
            want = rgb(PROBE if state == "probe" else STATES[state] if state else SCHEMES[scheme][1])
            a, b = ink(surface, where(theirs), background), ink(surface, where(ours), background)
            if not close(b, want, 40):
                problems.append(f"{name} {state or 'plain'} at {px} px on {scheme}: drawn in {b}, wanted {want}")
            elif not close(a, b, 60):
                problems.append(f"{name} {state or 'plain'} at {px} px on {scheme}: Adwaita's is {a}, ours {b}")
        path = os.path.join(job["out"], f"gtk{version}-colours.png")
        surface.write_to_png(path)
        sheets_written.append(path)
        close_window()

    per_page = ROWS * COLUMNS
    for scheme in SCHEMES:
        for page, start in enumerate(range(0, len(job["items"]), per_page), 1):
            grid_page(f"GTK {gtk}, {scheme}, sheet {page}", scheme, job["items"][start : start + per_page])
    colour_page()
    print(
        json.dumps(
            {
                "gtk": gtk,
                "looked_up": looked_up,
                "drawn": drawn,
                "worst": worst[0],
                "sheets": sheets_written,
                "problems": problems,
            }
        )
    )


# -------------------------------------------------------------------- main


def main():
    parser = argparse.ArgumentParser(description="Check the Publicus symbolic icons.")
    parser.add_argument("--write", action="store_true", help="write icons/from-adwaita.toml again")
    parser.add_argument("--p", type=Path, metavar="DIR", help="icon set P: compare every icon with its strokes")
    parser.add_argument("--sheets", type=Path, metavar="DIR", help="throwaway folder for a test theme and GTK contact sheets")
    parser.add_argument("--morewaita", type=Path, default=MOREWAITA, help="MoreWaita (default: sources/morewaita)")
    parser.add_argument("--render", nargs=2, metavar=("GTK", "JOB"), help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.render:
        render(args.render[0], json.loads(Path(args.render[1]).read_text()))
        return

    adwaita = adwaita_dir()
    icons = read_map()
    problems, symbolic, colour = static_checks(icons, adwaita, args.morewaita, args.write)
    contexts = sorted({context for context, _ in icons.values()})
    print(f"{len(icons)} icons in {len(contexts)} folders: {', '.join(contexts)}")
    print(f"from Adwaita ({adwaita}): {len(symbolic)} symbolic and {len(colour)} coloured icons to copy")
    if args.p:
        problems += compare_with_p(icons, args.p)
    if args.sheets:
        problems += sheets(args.sheets.resolve(), icons, adwaita, args.morewaita, symbolic, colour)
    for problem in problems:
        print(f"PROBLEM  {problem}")
    print("all good" if not problems else f"{len(problems)} problems")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
