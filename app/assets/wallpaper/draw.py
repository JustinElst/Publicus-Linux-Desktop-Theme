#!/usr/bin/env python3
"""Draws the two Publicus wallpapers next to this file: python3 draw.py

Flat bands and hairlines only, as the design system asks (no gradients): a
horizon, and lines below it that open up towards the viewer like water by
night (Noordzee) and furrows by day (Polderlicht). One green light on the
horizon. Colours are design-system tokens (slate, sand and green steps).
"""
from pathlib import Path

W, H = 3840, 2160
HORIZON = 1296  # 60 % down


def lines(far, near, count=18):
    out = []
    y, gap = HORIZON, 10.0
    for i in range(count):
        y += gap
        gap *= 1.28
        if y > H + 40:
            break
        t = i / (count - 1)
        colour = far if i < 6 else near
        opacity = 1 if i < 6 else 0.55 + 0.45 * (1 - t)
        out.append(
            f'<rect x="0" y="{y:.0f}" width="{W}" height="{2 + 5 * t:.0f}" fill="{colour}" opacity="{opacity:.2f}"/>'
        )
    return "\n  ".join(out)


def svg(name, sky, ground, horizon, far, near, light, glow):
    x = W * 0.618 - 60
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" preserveAspectRatio="xMidYMid slice">
  <title>Publicus {name}</title>
  <rect width="{W}" height="{H}" fill="{sky}"/>
  <rect y="{HORIZON}" width="{W}" height="{H - HORIZON}" fill="{ground}"/>
  <rect y="{HORIZON - 2}" width="{W}" height="4" fill="{horizon}"/>
  {lines(far, near)}
  <rect x="{x:.0f}" y="{HORIZON - 5}" width="120" height="10" fill="{light}"/>
  <rect x="{x:.0f}" y="{HORIZON + 26}" width="120" height="4" fill="{glow}"/>
</svg>
"""


here = Path(__file__).parent
(here / "publicus-noordzee.svg").write_text(
    svg("Noordzee", "#0A0F13", "#0C1217", "#2E3A46", "#2E3A46", "#222D37", "#3DCB7A", "#0E7A3E")
)
(here / "publicus-polderlicht.svg").write_text(
    svg("Polderlicht", "#F3F4EF", "#E9EBE4", "#C9CDC3", "#DCDFD6", "#FAFBF8", "#1F9451", "#9DE1B3")
)
