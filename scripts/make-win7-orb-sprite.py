#!/usr/bin/env python3
"""Generate the clean-room Windows 7 Start orb sprite used by the topbar.

The runtime atlas is a vertical 54x162 RGBA strip: three 54x54 frames for the
rest, hover and pressed states.  The PNG is the inspectable source/preview;
the raw RGBA file is embedded by the Rust painter, matching the repository's
other generated alpha-mask atlas convention.

Run: python scripts/make-win7-orb-sprite.py
"""

from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT_DIR = ROOT / "plugins" / "topbar" / "assets"
PNG_PATH = OUT_DIR / "win7-orb.png"
RGBA_PATH = OUT_DIR / "win7-orb.rgba"

FRAME = 54
FRAMES = 3
SUPERSAMPLE = 8
S = FRAME * SUPERSAMPLE

# The three states follow the classic custom-orb strip order: rest, hover,
# pressed.  Glow is baked into each frame so GDI+ only has to crop/scale.
STATES = [
    {
        "glow_alpha": 74,
        "glow_radius": 23.0,
        "glow_color": (74, 218, 255),
        "inner": (35, 125, 190),
        "mid": (16, 82, 148),
        "edge": (5, 24, 52),
        "pool_alpha": 150,
        "gloss_alpha": 38,
        "flag_scale": 1.00,
        "brightness": 1.00,
    },
    {
        "glow_alpha": 158,
        "glow_radius": 25.0,
        "glow_color": (93, 196, 240),
        "inner": (52, 148, 214),
        "mid": (24, 101, 174),
        "edge": (7, 31, 66),
        "pool_alpha": 205,
        "gloss_alpha": 56,
        "flag_scale": 1.06,
        "brightness": 1.08,
    },
    {
        "glow_alpha": 96,
        "glow_radius": 22.0,
        "glow_color": (62, 190, 232),
        "inner": (22, 91, 151),
        "mid": (10, 58, 112),
        "edge": (3, 15, 36),
        "pool_alpha": 118,
        "gloss_alpha": 22,
        "flag_scale": 0.92,
        "brightness": 0.82,
    },
]

FLAG_COLORS = [
    (242, 80, 34, 255),    # red
    (127, 186, 0, 255),    # green
    (0, 164, 239, 255),    # blue
    (255, 185, 0, 255),    # yellow
]
FLAG_OUTLINE = (3, 13, 30, 245)


def s(v: float) -> float:
    return v * SUPERSAMPLE


def radial_sphere(cfg: dict) -> Image.Image:
    """Deep-blue Aero dome with a lower cyan depth pool."""
    y, x = np.mgrid[0:S, 0:S].astype(np.float32)
    cx, cy = s(27.0), s(27.5)
    radius = s(20.0)
    dx = (x - cx) / radius
    dy = (y - cy) / radius
    dist = np.sqrt(dx * dx + dy * dy)

    stops = np.array([0.0, 0.42, 0.76, 1.0], dtype=np.float32)
    colors = np.array([cfg["inner"], cfg["mid"], cfg["edge"], cfg["edge"]], dtype=np.float32)
    rgb = np.empty((S, S, 3), dtype=np.float32)
    for channel in range(3):
        rgb[:, :, channel] = np.interp(dist, stops, colors[:, channel])

    # Cyan light pooled near the lower inside edge of the glass.
    pool_dx = (x - cx) / s(16.5)
    pool_dy = (y - (cy + s(8.0))) / s(10.5)
    pool_d = np.sqrt(pool_dx * pool_dx + pool_dy * pool_dy)
    pool = np.clip(1.0 - pool_d, 0.0, 1.0) ** 1.45
    pool *= cfg["pool_alpha"] / 255.0
    cyan = np.array((112, 234, 255), dtype=np.float32)
    rgb = rgb * (1.0 - pool[:, :, None]) + cyan * pool[:, :, None]

    # A small upper-left lift keeps the radial dome readable at 54 px.
    lift = np.clip(1.0 - np.sqrt(((x - s(21.0)) / s(18.0)) ** 2 + ((y - s(18.0)) / s(15.0)) ** 2), 0, 1)
    rgb += lift[:, :, None] * 10.0

    coverage = np.clip(radius - np.sqrt((x - cx) ** 2 + (y - cy) ** 2) + 0.5, 0.0, 1.0)
    alpha = (coverage * 255.0).astype(np.uint8)
    rgb = np.clip(rgb * cfg["brightness"], 0, 255).astype(np.uint8)
    return Image.fromarray(np.dstack((rgb, alpha)), "RGBA")


def add_glow(frame: Image.Image, cfg: dict) -> None:
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(glow)
    r = s(cfg["glow_radius"])
    cx = cy = s(27.0)
    color = (*cfg["glow_color"], cfg["glow_alpha"])
    d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=color)
    glow = glow.filter(ImageFilter.GaussianBlur(s(2.4)))
    frame.alpha_composite(glow)


def add_gloss(frame: Image.Image, sphere_alpha: Image.Image, cfg: dict) -> None:
    mask = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(mask)
    d.ellipse((s(12.0), s(6.0), s(42.0), s(22.0)), fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(s(0.35)))

    yy = np.arange(S, dtype=np.float32)[:, None] / S
    vertical = np.clip((0.36 - yy) / 0.20, 0.0, 1.0)
    mask_arr = np.asarray(mask, dtype=np.float32) / 255.0 * vertical
    sphere = np.asarray(sphere_alpha, dtype=np.float32) / 255.0
    mask_arr *= sphere
    gloss_alpha = (mask_arr * cfg["gloss_alpha"]).astype(np.uint8)
    gloss = Image.new("RGBA", (S, S), (255, 255, 255, 0))
    gloss.putalpha(Image.fromarray(gloss_alpha, "L"))
    frame.alpha_composite(gloss)


def wave_y(x: float, side: float, cx: float, cy: float) -> float:
    u = (x - (cx - side / 2.0)) / side
    return cy - math.sin(u * math.tau) * side * 0.14


def flag_pane(points_x: tuple[float, float], y_top, y_bottom, side: float, cx: float, cy: float):
    xa, xb = points_x
    xa += cx
    xb += cx
    xs = [xa + (xb - xa) * i / 28 for i in range(29)]
    top = [(x, y_top(x)) for x in xs]
    bottom = [(x, y_bottom(x)) for x in reversed(xs)]
    return top + bottom


def add_flag(frame: Image.Image, cfg: dict) -> None:
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    cx, cy = s(27.0), s(27.2)
    side = s(19.2 * cfg["flag_scale"])
    gap = side * 0.10
    half_h = side * 0.44

    def top_edge(x: float) -> float:
        return wave_y(x, side, cx, cy) - half_h

    def mid_top(x: float) -> float:
        return wave_y(x, side, cx, cy) - gap / 2.0

    def mid_bottom(x: float) -> float:
        return wave_y(x, side, cx, cy) + gap / 2.0

    def bottom_edge(x: float) -> float:
        return wave_y(x, side, cx, cy) + half_h

    left = (-side / 2.0, -gap / 2.0)
    right = (gap / 2.0, side / 2.0)
    panes = [
        (left, top_edge, mid_top, FLAG_COLORS[0]),
        (right, top_edge, mid_top, FLAG_COLORS[1]),
        (left, mid_bottom, bottom_edge, FLAG_COLORS[2]),
        (right, mid_bottom, bottom_edge, FLAG_COLORS[3]),
    ]
    outline_w = max(2, int(round(s(0.95))))
    for xs, yt, yb, color in panes:
        poly = flag_pane(xs, yt, yb, side, cx, cy)
        d.polygon(poly, fill=color, outline=FLAG_OUTLINE)
        # PIL's polygon outline is one pixel at supersample scale; widen it by
        # stroking the same path so the downsampled flag keeps a crisp rim.
        d.line(poly + [poly[0]], fill=FLAG_OUTLINE, width=outline_w, joint="curve")
        d.polygon(poly, fill=color)
    frame.alpha_composite(layer)


def add_rim(frame: Image.Image) -> None:
    d = ImageDraw.Draw(frame)
    box = (s(7.0), s(7.0), s(47.0), s(47.0))
    d.ellipse(box, outline=(164, 194, 222, 232), width=max(2, int(round(s(1.15)))))
    inner = (s(8.1), s(8.1), s(45.9), s(45.9))
    d.ellipse(inner, outline=(10, 36, 68, 216), width=max(1, int(round(s(0.85)))))


def render_frame(cfg: dict) -> Image.Image:
    frame = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    add_glow(frame, cfg)
    sphere = radial_sphere(cfg)
    frame.alpha_composite(sphere)
    add_gloss(frame, sphere.getchannel("A"), cfg)
    add_rim(frame)
    add_flag(frame, cfg)
    return frame


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    sheet = Image.new("RGBA", (S, S * FRAMES), (0, 0, 0, 0))
    for i, cfg in enumerate(STATES):
        frame = render_frame(cfg)
        sheet.paste(frame, (0, i * S), frame)

    atlas = sheet.resize((FRAME, FRAME * FRAMES), Image.Resampling.LANCZOS)
    atlas.save(PNG_PATH, format="PNG", optimize=True)
    RGBA_PATH.write_bytes(atlas.tobytes())
    print(f"wrote {PNG_PATH.relative_to(ROOT)} ({atlas.width}x{atlas.height})")
    print(f"wrote {RGBA_PATH.relative_to(ROOT)} ({len(atlas.tobytes())} RGBA bytes)")


if __name__ == "__main__":
    main()
