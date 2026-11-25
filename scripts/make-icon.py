#!/usr/bin/env python3
"""Generate assets/seconddisplay.ico - the tray / application icon.

One source of truth for every host implementation (C#, Rust, native Rust, asm,
HolyC, Zig): the .ico file is copied next to the host executable by the
installer and loaded at runtime with LoadImageW. If the file is missing the
hosts fall back to the system application icon.

Run:  python scripts\make-icon.py
"""

import os
import struct
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "seconddisplay.ico")

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]

# Palette: deep slate bezel with a bright blue screen - readable on both
# light and dark taskbars at 16 px.
BEZEL = (32, 38, 48, 255)
BEZEL_EDGE = (16, 20, 26, 255)
SCREEN_TOP = (56, 148, 255, 255)
SCREEN_BOTTOM = (24, 92, 190, 255)
GLINT = (255, 255, 255, 90)
STAND = (86, 96, 112, 255)
TABLET = (238, 242, 248, 255)
TABLET_SCREEN = (36, 120, 220, 255)


def rounded_rect(draw, box, radius, fill, outline=None, width=1):
    draw.rounded_rectangle(box, radius=radius, fill=fill, outline=outline, width=width)


def render(size):
    """Draw the icon at `size` pixels square (supersampled 4x for smooth edges)."""
    ss = 4
    s = size * ss
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    u = s / 64.0  # layout unit: the icon is designed on a 64x64 grid

    # --- main monitor (the extended desktop) -------------------------------
    mon = (6 * u, 8 * u, 44 * u, 44 * u)
    rounded_rect(d, mon, 5 * u, BEZEL, BEZEL_EDGE, max(1, int(1.2 * u)))

    inner = (9 * u, 11 * u, 41 * u, 41 * u)
    rounded_rect(d, inner, 3 * u, SCREEN_TOP)
    # vertical gradient on the screen
    for i in range(int(inner[3] - inner[1])):
        t = i / max(1.0, inner[3] - inner[1])
        y = int(inner[1] + i)
        col = tuple(
            int(SCREEN_TOP[k] * (1 - t) + SCREEN_BOTTOM[k] * t) for k in range(3)
        ) + (255,)
        d.line([(inner[0], y), (inner[2], y)], fill=col)
    # diagonal glint
    d.polygon(
        [
            (inner[0], inner[3]),
            (inner[0] + (inner[2] - inner[0]) * 0.55, inner[1]),
            (inner[0] + (inner[2] - inner[0]) * 0.85, inner[1]),
            (inner[0] + (inner[2] - inner[0]) * 0.30, inner[3]),
        ],
        fill=GLINT,
    )

    # --- stand ------------------------------------------------------------
    d.rectangle([(22 * u, 44 * u), (28 * u, 50 * u)], fill=STAND)
    d.rectangle([(15 * u, 50 * u), (35 * u, 53 * u)], fill=STAND)

    # --- tablet (the physical client) --------------------------------------
    tab = (38 * u, 30 * u, 60 * u, 58 * u)
    rounded_rect(d, tab, 4 * u, TABLET)
    rounded_rect(d, (41 * u, 34 * u, 57 * u, 54 * u), 2 * u, TABLET_SCREEN)
    d.ellipse(
        [((41 + 57) / 2 * u - 1.4 * u, 55.4 * u), ((41 + 57) / 2 * u + 1.4 * u, 58.2 * u)],
        fill=TABLET,
    )

    return img.resize((size, size), Image.LANCZOS)


def main():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    frames = [render(sz) for sz in SIZES]
    frames[-1].save(OUT, format="ICO", sizes=[(sz, sz) for sz in SIZES])
    print("wrote %s (%d bytes)" % (OUT, os.path.getsize(OUT)))


if __name__ == "__main__":
    main()
