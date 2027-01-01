#!/usr/bin/env python3
"""Reproducible generator and verifier for ShiJu bundled theme WebP assets.

Generates UI-harmonious, Apple-inspired glass lighting wallpapers, gallery covers,
sidebar washes, frosted composer rim textures, and chat header banners for the
36 bundled presets under ``crates/libs/desktop-theme/assets/presets/``.

Usage:
    python3 scripts/generate_theme_assets.py --all
    python3 scripts/generate_theme_assets.py --theme obsidian-glass
    python3 scripts/generate_theme_assets.py --verify-only
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import random
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

try:
    from PIL import Image, ImageChops, ImageDraw, ImageFilter, features
except ImportError as exc:  # pragma: no cover - environment guard
    sys.stderr.write(
        "error: Pillow (PIL) is required to run scripts/generate_theme_assets.py.\n"
        f"details: {exc}\n"
        "install with: python3 -m pip install Pillow\n"
    )
    raise SystemExit(1) from exc

REPO_ROOT = Path(__file__).resolve().parent.parent
PRESETS_ROOT = REPO_ROOT / "crates" / "libs" / "desktop-theme" / "assets" / "presets"

EXPECTED_PRESET_IDS: tuple[str, ...] = (
    "ava-warfare",
    "ava-warfare-dark",
    "blue-window-messenger",
    "cherry-frost",
    "clear-cyan",
    "counter-strike",
    "counter-strike-dark",
    "cream-sage",
    "crossfire",
    "crossfire-dark",
    "dota1-ancients",
    "dota1-ancients-dark",
    "dota2-map",
    "dota2-map-dark",
    "focus-capybara",
    "hacker-zero",
    "honey-milk",
    "honor-of-kings",
    "honor-of-kings-dark",
    "ink-gold",
    "linen-rose",
    "mecha-cat-studio",
    "mirror-lake-ribbon",
    "moonlit-immortal",
    "need-for-speed",
    "need-for-speed-dark",
    "neon-star-hunter",
    "obsidian-glass",
    "peach-blush",
    "porcelain-glass",
    "potion-workshop",
    "qq-2009",
    "qq-2009-dark",
    "qq-speed",
    "qq-speed-dark",
    "qq-xuanwu",
    "audition",
    "qq-xuanwu-dark",
    "audition-dark",
    "shanhai-nexus",
    "shiju",
    "shiju-monochrome",
    "soft-moss",
    "starcap-teemo",
    "tahoe-beach-dawn",
    "tahoe-beach-day",
    "tahoe-beach-dusk",
    "tahoe-beach-night",
    "tahoe-dark",
    "tahoe-light",
    "ttplayer-classic",
    "ttplayer-classic-dark",
    "vanilla-sky",
    "velvet-plum",
    "wechat",
    "wechat-dark",
    "windows-7-aero",
    "windows-7-aero-dark",
    "windows-7-glass",
    "windows-7-glass-dark",
    "windows-xp-bliss",
    "windows-xp-bliss-dark",
    "windows-xp-classic",
    "windows-xp-classic-dark",
)

CURATED_ASSET_PRESET_IDS: frozenset[str] = frozenset(
    {
        "ava-warfare",
        "ava-warfare-dark",
        "counter-strike",
        "counter-strike-dark",
        "crossfire",
        "crossfire-dark",
        "dota1-ancients",
        "dota1-ancients-dark",
        "dota2-map",
        "dota2-map-dark",
        "honor-of-kings",
        "honor-of-kings-dark",
        "need-for-speed",
        "need-for-speed-dark",
        "qq-2009",
        "qq-2009-dark",
        "qq-speed",
        "qq-speed-dark",
        "qq-xuanwu",
        "audition",
        "qq-xuanwu-dark",
        "audition-dark",
        "ttplayer-classic",
        "ttplayer-classic-dark",
        "wechat",
        "wechat-dark",
        "windows-7-aero",
        "windows-7-aero-dark",
        "windows-xp-bliss",
        "windows-xp-bliss-dark",
        "windows-xp-classic",
        "windows-xp-classic-dark",
    }
)

TAHOE_PRESET_IDS: frozenset[str] = frozenset(
    {
        "tahoe-light",
        "tahoe-dark",
        "tahoe-beach-dawn",
        "tahoe-beach-day",
        "tahoe-beach-dusk",
        "tahoe-beach-night",
    }
)

FLAGSHIP_PRESET_IDS: frozenset[str] = frozenset({"obsidian-glass", "porcelain-glass"})

# Strict asset dimensions and binary size guardrails (bytes)
ASSET_SPECS: dict[str, tuple[tuple[int, int], int]] = {
    "background.webp": ((1920, 1200), 150 * 1024),
    "chat_body.webp": ((1920, 1200), 150 * 1024),
    "cover.webp": ((720, 450), 45 * 1024),
    "sidebar_bg.webp": ((480, 1200), 45 * 1024),
    "composer_rim_texture.webp": ((1200, 360), 50 * 1024),
    "chat_header.webp": ((1600, 240), 45 * 1024),
}

ALLOWED_GLASS_STYLES = frozenset({"solid", "frosted", "liquid", "obsidian"})
ALLOWED_AMBIENT_GLOWS = frozenset({"none", "subtle", "frost_stardust", "aurora"})
ALLOWED_WINDOW_BACKDROPS = frozenset({"none", "vibrancy", "mica", "acrylic", "liquid_glass"})
ALLOWED_CHROME_DENSITIES = frozenset({"minimal", "balanced", "compact"})
ALLOWED_ICON_FAMILIES = frozenset({"feather", "bootstrap", "shiju-glass"})
ALLOWED_ICON_STROKES = frozenset({"thin", "regular", "bold"})
ALLOWED_ICON_TINTS = frozenset({"monochrome", "accent", "adaptive_glass"})
ALLOWED_IMAGE_FITS = frozenset({"cover", "contain", "fill", "scale_down", "none"})

HEX_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
ID_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")

RGB = tuple[int, int, int]


@dataclass(frozen=True)
class ThemeVisualRecipe:
    """Curated optical lighting recipe for a single theme preset."""

    mood: str  # "obsidian" | "liquid" | "aurora" | "ceramic" | "studio" | "aero"
    glow_a: str  # primary peripheral light hue
    glow_b: str  # secondary peripheral light hue
    glow_c: str  # tertiary specular / highlight hue
    center_quiet: float = 0.68  # how strongly center reading zone calms back to base
    arc_strength: float = 0.24  # sweeping glass caustic ribbon intensity
    stardust: int = 0  # peripheral micro-sparkle count
    grain_strength: float = 2.0  # anti-banding film grain amplitude


RECIPES: dict[str, ThemeVisualRecipe] = {
    "obsidian-glass": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#3b74d9",
        glow_b="#8bb8ff",
        glow_c="#dceaff",
        center_quiet=0.78,
        arc_strength=0.22,
        stardust=56,
        grain_strength=2.2,
    ),
    "porcelain-glass": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#60a5fa",
        glow_b="#a5c8ff",
        glow_c="#ffffff",
        center_quiet=0.74,
        arc_strength=0.26,
        stardust=0,
        grain_strength=1.4,
    ),
    "shiju": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#d97b59",
        glow_b="#6c85ad",
        glow_c="#fff6eb",
        center_quiet=0.78,
        arc_strength=0.16,
        stardust=0,
        grain_strength=1.5,
    ),
    "tahoe-light": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#4b8df8",
        glow_b="#78d4ef",
        glow_c="#ffffff",
        center_quiet=0.70,
        arc_strength=0.30,
        stardust=0,
        grain_strength=1.4,
    ),
    "tahoe-dark": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#5465ff",
        glow_b="#4eb8ff",
        glow_c="#c7d8ff",
        center_quiet=0.74,
        arc_strength=0.28,
        stardust=36,
        grain_strength=2.2,
    ),
    "tahoe-beach-dawn": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#e39ac0",
        glow_b="#9cbde8",
        glow_c="#fff5f9",
        center_quiet=0.72,
        arc_strength=0.26,
        stardust=0,
        grain_strength=1.4,
    ),
    "tahoe-beach-day": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#2bb5d4",
        glow_b="#68d8bf",
        glow_c="#f2fcff",
        center_quiet=0.70,
        arc_strength=0.28,
        stardust=0,
        grain_strength=1.4,
    ),
    "tahoe-beach-dusk": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#5c7fd4",
        glow_b="#57a8c2",
        glow_c="#c7dcf5",
        center_quiet=0.74,
        arc_strength=0.25,
        stardust=24,
        grain_strength=2.1,
    ),
    "tahoe-beach-night": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#2ba89e",
        glow_b="#51d6c4",
        glow_c="#c6f5ee",
        center_quiet=0.78,
        arc_strength=0.22,
        stardust=64,
        grain_strength=2.2,
    ),
    "blue-window-messenger": ThemeVisualRecipe(
        mood="aero",
        glow_a="#3b95eb",
        glow_b="#8dd0ff",
        glow_c="#ffffff",
        center_quiet=0.72,
        arc_strength=0.26,
        stardust=0,
        grain_strength=1.4,
    ),
    "cherry-frost": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#df848a",
        glow_b="#f2b8bc",
        glow_c="#fff7f7",
        center_quiet=0.74,
        arc_strength=0.22,
        stardust=0,
        grain_strength=1.4,
    ),
    "clear-cyan": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#6eb5c4",
        glow_b="#a7dce6",
        glow_c="#f5fcfd",
        center_quiet=0.74,
        arc_strength=0.25,
        stardust=0,
        grain_strength=1.4,
    ),
    "cream-sage": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#9cb07f",
        glow_b="#d4c29a",
        glow_c="#fffcf7",
        center_quiet=0.76,
        arc_strength=0.18,
        stardust=0,
        grain_strength=1.5,
    ),
    "focus-capybara": ThemeVisualRecipe(
        mood="studio",
        glow_a="#4f88de",
        glow_b="#b38862",
        glow_c="#e8dfd4",
        center_quiet=0.76,
        arc_strength=0.18,
        stardust=0,
        grain_strength=2.0,
    ),
    "hacker-zero": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#14c95e",
        glow_b="#2eb8d9",
        glow_c="#b7ffd2",
        center_quiet=0.82,
        arc_strength=0.18,
        stardust=28,
        grain_strength=2.1,
    ),
    "honey-milk": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#dab66c",
        glow_b="#ecd29a",
        glow_c="#fffcf4",
        center_quiet=0.76,
        arc_strength=0.18,
        stardust=0,
        grain_strength=1.4,
    ),
    "ink-gold": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#c9a868",
        glow_b="#9c9382",
        glow_c="#fffaf0",
        center_quiet=0.76,
        arc_strength=0.20,
        stardust=0,
        grain_strength=1.5,
    ),
    "linen-rose": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#c98e8e",
        glow_b="#dec0b4",
        glow_c="#fff9f6",
        center_quiet=0.76,
        arc_strength=0.18,
        stardust=0,
        grain_strength=1.5,
    ),
    "mecha-cat-studio": ThemeVisualRecipe(
        mood="studio",
        glow_a="#e88735",
        glow_b="#49bfa8",
        glow_c="#d6f0ff",
        center_quiet=0.76,
        arc_strength=0.22,
        stardust=18,
        grain_strength=2.0,
    ),
    "mirror-lake-ribbon": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#d97c8a",
        glow_b="#6eb3a6",
        glow_c="#ffe6ea",
        center_quiet=0.76,
        arc_strength=0.24,
        stardust=22,
        grain_strength=2.0,
    ),
    "moonlit-immortal": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#4c8de6",
        glow_b="#7fd0f5",
        glow_c="#e6f3ff",
        center_quiet=0.76,
        arc_strength=0.26,
        stardust=44,
        grain_strength=2.1,
    ),
    "neon-star-hunter": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#784ce8",
        glow_b="#27c9eb",
        glow_c="#e6ccff",
        center_quiet=0.78,
        arc_strength=0.24,
        stardust=60,
        grain_strength=2.2,
    ),
    "peach-blush": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#e09088",
        glow_b="#f2c4a8",
        glow_c="#fff8f5",
        center_quiet=0.74,
        arc_strength=0.22,
        stardust=0,
        grain_strength=1.4,
    ),
    "potion-workshop": ThemeVisualRecipe(
        mood="studio",
        glow_a="#cf773e",
        glow_b="#52a896",
        glow_c="#ffe8c2",
        center_quiet=0.76,
        arc_strength=0.20,
        stardust=26,
        grain_strength=2.0,
    ),
    "shanhai-nexus": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#24a694",
        glow_b="#bd9651",
        glow_c="#d4f7f2",
        center_quiet=0.76,
        arc_strength=0.24,
        stardust=38,
        grain_strength=2.1,
    ),
    "soft-moss": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#8eab7e",
        glow_b="#bfd1b0",
        glow_c="#f8faf6",
        center_quiet=0.76,
        arc_strength=0.18,
        stardust=0,
        grain_strength=1.4,
    ),
    "starcap-teemo": ThemeVisualRecipe(
        mood="aurora",
        glow_a="#64c48e",
        glow_b="#e6be55",
        glow_c="#e6fff0",
        center_quiet=0.76,
        arc_strength=0.22,
        stardust=48,
        grain_strength=2.0,
    ),
    "vanilla-sky": ThemeVisualRecipe(
        mood="liquid",
        glow_a="#9cb8d9",
        glow_b="#e6cfa4",
        glow_c="#fffdf9",
        center_quiet=0.74,
        arc_strength=0.22,
        stardust=0,
        grain_strength=1.4,
    ),
    "velvet-plum": ThemeVisualRecipe(
        mood="ceramic",
        glow_a="#a07cb2",
        glow_b="#8f9ecc",
        glow_c="#fbf8fc",
        center_quiet=0.74,
        arc_strength=0.22,
        stardust=0,
        grain_strength=1.4,
    ),
    "windows-xp-bliss": ThemeVisualRecipe(
        mood="aero",
        glow_a="#0054e3",
        glow_b="#6ec024",
        glow_c="#ffffff",
        center_quiet=0.68,
        arc_strength=0.22,
        stardust=0,
        grain_strength=1.2,
    ),
    "windows-xp-bliss-dark": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#2e74e6",
        glow_b="#3a7e42",
        glow_c="#a8c8f5",
        center_quiet=0.72,
        arc_strength=0.18,
        stardust=24,
        grain_strength=1.6,
    ),
    "windows-7-aero": ThemeVisualRecipe(
        mood="aero",
        glow_a="#1e88e5",
        glow_b="#6ce0e8",
        glow_c="#ffffff",
        center_quiet=0.68,
        arc_strength=0.28,
        stardust=0,
        grain_strength=1.2,
    ),
    "windows-7-aero-dark": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#2c84e8",
        glow_b="#3888b8",
        glow_c="#b8dcf8",
        center_quiet=0.74,
        arc_strength=0.24,
        stardust=24,
        grain_strength=1.6,
    ),
    "windows-7-glass": ThemeVisualRecipe(
        mood="aero",
        glow_a="#9ba6a4",
        glow_b="#e4dccb",
        glow_c="#ffffff",
        center_quiet=0.68,
        arc_strength=0.28,
        stardust=0,
        grain_strength=1.2,
    ),
    "windows-7-glass-dark": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#697572",
        glow_b="#81796c",
        glow_c="#e6e9e7",
        center_quiet=0.74,
        arc_strength=0.24,
        stardust=0,
        grain_strength=1.6,
    ),
    "qq-2009": ThemeVisualRecipe(
        mood="aero",
        glow_a="#0f7cd6",
        glow_b="#42dcff",
        glow_c="#ffffff",
        center_quiet=0.70,
        arc_strength=0.24,
        stardust=0,
        grain_strength=1.2,
    ),
    "qq-2009-dark": ThemeVisualRecipe(
        mood="obsidian",
        glow_a="#2694eb",
        glow_b="#207bb3",
        glow_c="#b4dcfa",
        center_quiet=0.74,
        arc_strength=0.20,
        stardust=20,
        grain_strength=1.6,
    ),
}


def parse_hex(value: str) -> RGB:
    v = value.lstrip("#")
    return (int(v[0:2], 16), int(v[2:4], 16), int(v[4:6], 16))


def clamp_u8(val: float) -> int:
    return max(0, min(255, int(round(val))))


def mix_rgb(a: RGB, b: RGB, t: float) -> RGB:
    t = max(0.0, min(1.0, t))
    return (
        clamp_u8(a[0] + (b[0] - a[0]) * t),
        clamp_u8(a[1] + (b[1] - a[1]) * t),
        clamp_u8(a[2] + (b[2] - a[2]) * t),
    )


def relative_luminance(rgb: RGB) -> float:
    def linearize(channel: int) -> float:
        c = channel / 255.0
        return c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4

    r, g, b = (linearize(c) for c in rgb)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast_ratio(a: RGB, b: RGB) -> float:
    la = relative_luminance(a)
    lb = relative_luminance(b)
    lighter, darker = max(la, lb), min(la, lb)
    return (lighter + 0.05) / (darker + 0.05)


def is_dark_color(rgb: RGB) -> bool:
    return relative_luminance(rgb) < 0.22


def seeded_rng(theme_id: str, salt: str) -> random.Random:
    digest = hashlib.sha256(f"shiju-theme-v2:{theme_id}:{salt}".encode("utf-8")).digest()
    return random.Random(int.from_bytes(digest[:8], "big"))


def build_gradient_image(size: tuple[int, int], corners: tuple[RGB, RGB, RGB, RGB]) -> Image.Image:
    """Create a silky bilinear 4-corner gradient (TL, TR, BL, BR)."""
    tl, tr, bl, br = corners
    grid_w, grid_h = 48, 32
    small = Image.new("RGB", (grid_w, grid_h))
    px = small.load()
    for y in range(grid_h):
        ty = y / (grid_h - 1)
        left = mix_rgb(tl, bl, ty)
        right = mix_rgb(tr, br, ty)
        for x in range(grid_w):
            tx = x / (grid_w - 1)
            px[x, y] = mix_rgb(left, right, tx)
    return small.resize(size, Image.Resampling.BICUBIC)


def build_noise_tile(rng: random.Random, amplitude: float) -> tuple[Image.Image, Image.Image]:
    """Generate deterministic positive & negative film-grain dithering tiles."""
    tile_size = 192
    pos = Image.new("RGB", (tile_size, tile_size), (0, 0, 0))
    neg = Image.new("RGB", (tile_size, tile_size), (0, 0, 0))
    p_px = pos.load()
    n_px = neg.load()
    for y in range(tile_size):
        for x in range(tile_size):
            delta = rng.gauss(0.0, amplitude)
            mag = min(8, int(abs(delta)))
            if mag == 0:
                continue
            if delta > 0:
                p_px[x, y] = (mag, mag, mag)
            else:
                n_px[x, y] = (mag, mag, mag)
    return pos, neg


def apply_film_grain(img: Image.Image, rng: random.Random, amplitude: float) -> Image.Image:
    if amplitude <= 0.1:
        return img
    pos_tile, neg_tile = build_noise_tile(rng, amplitude)
    tw, th = pos_tile.size
    w, h = img.size
    pos_full = Image.new("RGB", (w, h))
    neg_full = Image.new("RGB", (w, h))
    for y in range(0, h, th):
        for x in range(0, w, tw):
            pos_full.paste(pos_tile, (x, y))
            neg_full.paste(neg_tile, (x, y))
    out = ImageChops.add(img, pos_full)
    out = ImageChops.subtract(out, neg_full)
    return out


def composite_glow_blob(
    canvas: Image.Image,
    bbox_norm: tuple[float, float, float, float],
    color: RGB,
    alpha: int,
    blur_ratio: float,
) -> Image.Image:
    w, h = canvas.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    x0, y0, x1, y1 = (
        int(bbox_norm[0] * w),
        int(bbox_norm[1] * h),
        int(bbox_norm[2] * w),
        int(bbox_norm[3] * h),
    )
    draw.ellipse((x0, y0, x1, y1), fill=(*color, max(0, min(255, alpha))))
    radius = max(4.0, min(w, h) * blur_ratio)
    layer = layer.filter(ImageFilter.GaussianBlur(radius=radius))
    return Image.alpha_composite(canvas, layer)


def composite_caustic_ribbon(
    canvas: Image.Image,
    points_norm: list[tuple[float, float]],
    color: RGB,
    alpha: int,
    width_ratio: float,
    blur_ratio: float,
) -> Image.Image:
    w, h = canvas.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    pts = [(int(px * w), int(py * h)) for px, py in points_norm]
    stroke_w = max(2, int(min(w, h) * width_ratio))
    draw.line(pts, fill=(*color, max(0, min(255, alpha))), width=stroke_w, joint="curve")
    layer = layer.filter(ImageFilter.GaussianBlur(radius=max(3.0, min(w, h) * blur_ratio)))
    return Image.alpha_composite(canvas, layer)


def composite_peripheral_stardust(
    canvas: Image.Image,
    rng: random.Random,
    count: int,
    tint: RGB,
    is_dark: bool,
) -> Image.Image:
    if count <= 0:
        return canvas
    w, h = canvas.size
    sharp = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    halo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ds = ImageDraw.Draw(sharp)
    dh = ImageDraw.Draw(halo)
    placed = 0
    attempts = 0
    while placed < count and attempts < count * 8:
        attempts += 1
        nx = rng.random()
        ny = rng.random()
        # Keep the center reading area ultra-calm
        dx = (nx - 0.52) / 0.36
        dy = (ny - 0.48) / 0.34
        dist = math.hypot(dx, dy)
        if dist < 0.82 and rng.random() < 0.88:
            continue
        edge_boost = min(1.0, max(0.25, (dist - 0.55) * 1.1))
        x = int(nx * w)
        y = int(ny * h)
        r = 1
        alpha = int(rng.randint(30, 108 if is_dark else 64) * edge_boost)
        star_col = mix_rgb(tint, (255, 255, 255), rng.uniform(0.55, 0.96))
        ds.point((x, y), fill=(*star_col, alpha))
        if rng.random() < 0.45:
            hr = 2
            dh.ellipse((x - hr, y - hr, x + hr, y + hr), fill=(*tint, int(alpha * 0.48)))
        placed += 1
    halo = halo.filter(ImageFilter.GaussianBlur(radius=3.5))
    out = Image.alpha_composite(canvas, halo)
    return Image.alpha_composite(out, sharp)


def apply_quiet_reading_center(
    canvas: Image.Image,
    base_rgb: RGB,
    strength: float,
) -> Image.Image:
    """Calm the central reading zone back toward base_rgb so UI text stays crisp."""
    w, h = canvas.size
    mask_layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(mask_layer)
    alpha = clamp_u8(strength * 255.0)
    draw.ellipse(
        (int(w * 0.14), int(h * 0.10), int(w * 0.88), int(h * 0.84)),
        fill=(*base_rgb, alpha),
    )
    mask_layer = mask_layer.filter(ImageFilter.GaussianBlur(radius=min(w, h) * 0.19))
    return Image.alpha_composite(canvas, mask_layer)


def render_optical_field(
    theme_id: str,
    palette: dict[str, str],
    recipe: ThemeVisualRecipe,
    work_size: tuple[int, int],
    *,
    richer: bool = False,
) -> Image.Image:
    """Render the core multi-layer Apple-style optical light field."""
    rng = seeded_rng(theme_id, "cover" if richer else "bg")
    base = parse_hex(palette["background"])
    primary = parse_hex(palette["primary"])
    dark = is_dark_color(base)
    glow_a = parse_hex(recipe.glow_a)
    glow_b = parse_hex(recipe.glow_b)
    glow_c = parse_hex(recipe.glow_c)

    # Subtle 4-corner tonal foundation
    if dark:
        tl = mix_rgb(base, glow_b, 0.08 if not richer else 0.15)
        tr = mix_rgb(base, glow_a, 0.06 if not richer else 0.12)
        bl = mix_rgb(base, glow_a, 0.14 if not richer else 0.24)
        br = mix_rgb(base, glow_b, 0.11 if not richer else 0.20)
    else:
        tl = mix_rgb(base, (255, 255, 255), 0.55)
        tr = mix_rgb(base, glow_a, 0.08 if not richer else 0.14)
        bl = mix_rgb(base, glow_b, 0.10 if not richer else 0.18)
        br = mix_rgb(base, glow_a, 0.11 if not richer else 0.20)

    canvas = build_gradient_image(work_size, (tl, tr, bl, br)).convert("RGBA")

    # Peripheral ambient light pools (kept away from center reading region)
    boost = 1.45 if richer else 1.0
    if dark:
        a1 = int(min(175, (76 if recipe.mood == "obsidian" else 96) * boost))
        a2 = int(min(165, (64 if recipe.mood == "obsidian" else 88) * boost))
        a3 = int(min(130, 52 * boost))
    else:
        a1 = int(min(170, (82 if recipe.mood == "ceramic" else 104) * boost))
        a2 = int(min(160, (70 if recipe.mood == "ceramic" else 92) * boost))
        a3 = int(min(155, 86 * boost))

    # Deterministic subtle variation per theme so no two presets share identical geometry
    jitter_x = rng.uniform(-0.06, 0.06)
    jitter_y = rng.uniform(-0.04, 0.04)

    # Bottom-left luminous pool (supports floating composer atmosphere)
    canvas = composite_glow_blob(
        canvas,
        (-0.18 + jitter_x, 0.60 + jitter_y, 0.56 + jitter_x, 1.24 + jitter_y),
        glow_a,
        a1,
        0.16,
    )
    # Bottom-right cool/warm counter-glow
    canvas = composite_glow_blob(
        canvas,
        (0.46 - jitter_x, 0.56 - jitter_y, 1.18 - jitter_x, 1.26 - jitter_y),
        glow_b,
        a2,
        0.17,
    )
    # Top-right horizon refraction pool
    canvas = composite_glow_blob(
        canvas,
        (0.58 + jitter_x * 0.5, -0.22 + jitter_y, 1.16 + jitter_x * 0.5, 0.36 + jitter_y),
        mix_rgb(glow_a, glow_c, 0.35),
        a3,
        0.15,
    )
    # Top-left soft secondary edge kiss (for sidebar fusion)
    canvas = composite_glow_blob(
        canvas,
        (-0.18, -0.20, 0.36, 0.34),
        mix_rgb(glow_b, primary, 0.35),
        int(a3 * 0.85),
        0.15,
    )

    # Sweeping liquid-glass / aurora optical caustic ribbons
    arc_alpha = int(min(150, recipe.arc_strength * 255.0 * (1.28 if richer else 0.88)))
    if arc_alpha > 10:
        curve_y = 0.82 + rng.uniform(-0.05, 0.04)
        pts_lower = [
            (-0.05, curve_y + 0.10),
            (0.22, curve_y - 0.06),
            (0.52, curve_y - 0.01),
            (0.80, curve_y - 0.09),
            (1.06, curve_y + 0.04),
        ]
        canvas = composite_caustic_ribbon(
            canvas,
            pts_lower,
            mix_rgb(glow_a, glow_c, 0.55 if not dark else 0.40),
            arc_alpha,
            width_ratio=0.055 if recipe.mood in ("liquid", "aurora") else 0.04,
            blur_ratio=0.055,
        )
        # Delicate specular rim highlight tracing the caustic curve
        pts_spec = [(x, y - 0.018) for x, y in pts_lower]
        canvas = composite_caustic_ribbon(
            canvas,
            pts_spec,
            glow_c,
            int(arc_alpha * (0.58 if dark else 0.72)),
            width_ratio=0.014,
            blur_ratio=0.018,
        )

        # Secondary upper gentle prism wave for liquid/aero/aurora moods
        if recipe.mood in ("liquid", "aurora", "aero"):
            pts_upper = [
                (-0.04, 0.14),
                (0.28, 0.05),
                (0.62, 0.12),
                (1.04, 0.02),
            ]
            canvas = composite_caustic_ribbon(
                canvas,
                pts_upper,
                mix_rgb(glow_b, glow_c, 0.5),
                int(arc_alpha * 0.65),
                width_ratio=0.036,
                blur_ratio=0.048,
            )

    # Quiet reading center (softer on cover cards so gallery thumbnails pop)
    quiet = recipe.center_quiet * (0.52 if richer else 1.0)
    canvas = apply_quiet_reading_center(canvas, base, quiet)

    # Subtle bottom-center composer halo on obsidian/flagship themes
    if recipe.mood == "obsidian":
        canvas = composite_glow_blob(
            canvas,
            (0.26, 0.80, 0.74, 1.12),
            mix_rgb(glow_a, glow_c, 0.45),
            int(58 * boost),
            0.09,
        )

    # Peripheral stardust micro-sparkles
    if recipe.stardust > 0:
        count = int(recipe.stardust * (0.65 if richer else 1.0))
        canvas = composite_peripheral_stardust(canvas, rng, count, glow_c, dark)

    return canvas.convert("RGB")


def generate_background(
    theme_id: str,
    palette: dict[str, str],
    recipe: ThemeVisualRecipe,
) -> Image.Image:
    # Render smooth optical field at 960x600 then bicubic upscale to 1920x1200 + film grain
    half = render_optical_field(theme_id, palette, recipe, (960, 600), richer=False)
    full = half.resize((1920, 1200), Image.Resampling.BICUBIC)
    rng = seeded_rng(theme_id, "bg-grain")
    return apply_film_grain(full, rng, recipe.grain_strength)


def generate_cover(
    theme_id: str,
    palette: dict[str, str],
    recipe: ThemeVisualRecipe,
) -> Image.Image:
    """720x450 gallery preview card with refined frosted-glass miniature silhouette."""
    base = parse_hex(palette["background"])
    primary = parse_hex(palette["primary"])
    dark = is_dark_color(base)
    glow_c = parse_hex(recipe.glow_c)

    img = render_optical_field(theme_id, palette, recipe, (720, 450), richer=True).convert("RGBA")
    w, h = img.size

    # Subtle floating glass composer silhouette in the lower-middle of the cover card
    card_x0, card_y0, card_x1, card_y1 = int(w * 0.14), int(h * 0.56), int(w * 0.86), int(h * 0.84)
    radius = 22

    # Soft diffused drop shadow behind the glass card
    shadow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    shadow_col = (0, 0, 0, 112 if dark else 22)
    sd.rounded_rectangle(
        (card_x0, card_y0 + 10, card_x1, card_y1 + 14),
        radius=radius,
        fill=shadow_col,
    )
    shadow = shadow.filter(ImageFilter.GaussianBlur(radius=16))
    img = Image.alpha_composite(img, shadow)

    # Frosted backdrop region sampled & blurred inside the card
    blurred_bg = img.convert("RGB").filter(ImageFilter.GaussianBlur(radius=18)).convert("RGBA")
    mask = Image.new("L", (w, h), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (card_x0, card_y0, card_x1, card_y1),
        radius=radius,
        fill=255,
    )
    card_tint = Image.new(
        "RGBA",
        (w, h),
        (*mix_rgb(base, (255, 255, 255), 0.10 if dark else 0.82), 146 if dark else 188),
    )
    frosted_fill = Image.alpha_composite(blurred_bg, card_tint)
    img.paste(frosted_fill, (0, 0), mask)

    # Specular 1px top refraction rim + delicate perimeter hairline
    rim = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    rd = ImageDraw.Draw(rim)
    hairline_col = (255, 255, 255, 44 if dark else 185)
    rd.rounded_rectangle(
        (card_x0, card_y0, card_x1, card_y1),
        radius=radius,
        outline=hairline_col,
        width=1,
    )
    # Tapered optical top specular highlight sweep
    spec_rgb = mix_rgb(glow_c, (255, 255, 255), 0.72)
    spec_peak = 190 if dark else 245
    span_x0 = card_x0 + radius
    span_x1 = card_x1 - radius
    span_len = max(1, span_x1 - span_x0)
    for x in range(span_x0, span_x1 + 1):
        u = (x - span_x0) / span_len
        taper = math.sin(u * math.pi) ** 0.55
        a = clamp_u8(spec_peak * taper)
        rd.point((x, card_y0), fill=(*spec_rgb, a))
        rd.point((x, card_y0 + 1), fill=(*spec_rgb, int(a * 0.65)))
    # Soft specular bloom right beneath the top rim
    spec_glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(spec_glow).line(
        (span_x0 + 24, card_y0 + 2, span_x1 - 24, card_y0 + 2),
        fill=(*spec_rgb, 68 if dark else 115),
        width=4,
    )
    spec_glow = spec_glow.filter(ImageFilter.GaussianBlur(radius=6))
    img = Image.alpha_composite(img, spec_glow)

    # Minimal UI hint inside the preview card: faint prompt lines + primary send pill
    bar_col = (*mix_rgb(parse_hex(palette["text"]), base, 0.45), 95 if dark else 75)
    rd.rounded_rectangle((card_x0 + 24, card_y0 + 26, card_x0 + 210, card_y0 + 36), radius=5, fill=bar_col)
    rd.rounded_rectangle((card_x0 + 24, card_y0 + 48, card_x0 + 146, card_y0 + 56), radius=4, fill=(*bar_col[:3], int(bar_col[3] * 0.65)))
    # Glowing accent send button pill
    pill_x1 = card_x1 - 22
    pill_x0 = pill_x1 - 44
    pill_y0 = card_y1 - 42
    pill_y1 = card_y1 - 18
    rd.rounded_rectangle((pill_x0, pill_y0, pill_x1, pill_y1), radius=12, fill=(*primary, 228))

    # Top subtle floating window bar whisper
    top_pill = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    td = ImageDraw.Draw(top_pill)
    td.rounded_rectangle(
        (int(w * 0.14), int(h * 0.16), int(w * 0.46), int(h * 0.24)),
        radius=14,
        fill=(*mix_rgb(base, (255, 255, 255), 0.12 if dark else 0.78), 115 if dark else 155),
        outline=(255, 255, 255, 38 if dark else 145),
        width=1,
    )
    td.ellipse((int(w * 0.165), int(h * 0.185), int(w * 0.185), int(h * 0.215)), fill=(*primary, 220))

    img = Image.alpha_composite(img, top_pill)
    img = Image.alpha_composite(img, rim)

    rng = seeded_rng(theme_id, "cover-grain")
    return apply_film_grain(img.convert("RGB"), rng, recipe.grain_strength * 0.65)


def generate_sidebar_bg(
    theme_id: str,
    palette: dict[str, str],
    recipe: ThemeVisualRecipe,
) -> Image.Image:
    """480x1200 ultra-smooth vertical atmospheric gradient for sidebar fusion."""
    base = parse_hex(palette["background"])
    dark = is_dark_color(base)
    glow_a = parse_hex(recipe.glow_a)
    glow_b = parse_hex(recipe.glow_b)

    if dark:
        top = mix_rgb(base, glow_b, 0.09)
        mid_top = mix_rgb(base, (255, 255, 255), 0.025)
        bot = mix_rgb(base, glow_a, 0.11)
        canvas = build_gradient_image((240, 600), (top, mid_top, bot, base)).convert("RGBA")
    else:
        top = mix_rgb(base, (255, 255, 255), 0.35)
        tr = mix_rgb(base, glow_b, 0.08)
        bl = mix_rgb(base, glow_a, 0.10)
        br = mix_rgb(base, (255, 255, 255), 0.22)
        canvas = build_gradient_image((240, 600), (top, tr, bl, br)).convert("RGBA")

    canvas = composite_glow_blob(canvas, (-0.30, -0.10, 0.85, 0.28), glow_b, 56 if dark else 66, 0.26)
    canvas = composite_glow_blob(canvas, (-0.25, 0.78, 0.95, 1.15), glow_a, 62 if dark else 72, 0.26)

    # Keep the middle session-list band extremely clean
    mask = Image.new("RGBA", (240, 600), (0, 0, 0, 0))
    ImageDraw.Draw(mask).rectangle((0, 120, 240, 480), fill=(*base, 145))
    mask = mask.filter(ImageFilter.GaussianBlur(radius=48))
    canvas = Image.alpha_composite(canvas, mask)

    full = canvas.convert("RGB").resize((480, 1200), Image.Resampling.BICUBIC)
    rng = seeded_rng(theme_id, "sidebar-grain")
    return apply_film_grain(full, rng, recipe.grain_strength * 0.75)


def generate_composer_rim_texture(
    theme_id: str,
    palette: dict[str, str],
    appearance: dict[str, Any],
    recipe: ThemeVisualRecipe,
) -> Image.Image:
    """1200x360 delicate frosted-glass specular rim & micro-crystal texture."""
    w, h = 1200, 360
    base = parse_hex(appearance.get("input_bg") or palette["background"])
    dark = is_dark_color(base)
    glow_a = parse_hex(recipe.glow_a)
    glow_c = parse_hex(recipe.glow_c)

    if dark:
        top = mix_rgb(base, glow_c, 0.14)
        bot = mix_rgb(base, (0, 0, 0), 0.14)
    else:
        top = mix_rgb(base, (255, 255, 255), 0.65)
        bot = mix_rgb(base, glow_a, 0.08)

    canvas = build_gradient_image((w, h), (top, mix_rgb(top, glow_a, 0.06), bot, mix_rgb(bot, glow_a, 0.04))).convert(
        "RGBA"
    )

    # Top luminous glass refraction band (softened downward)
    top_sheen = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    td = ImageDraw.Draw(top_sheen)
    td.ellipse((int(w * 0.08), -int(h * 0.25), int(w * 0.92), int(h * 0.22)), fill=(*glow_c, 74 if dark else 138))
    top_sheen = top_sheen.filter(ImageFilter.GaussianBlur(radius=34))
    canvas = Image.alpha_composite(canvas, top_sheen)

    # Left & right frost corner refraction whisper
    canvas = composite_glow_blob(canvas, (-0.08, -0.18, 0.28, 0.42), glow_a, 54 if dark else 60, 0.16)
    canvas = composite_glow_blob(canvas, (0.72, -0.18, 1.08, 0.42), glow_c, 48 if dark else 74, 0.16)

    # Ultra-fine frosted ice micro-crystals concentrated along the upper rim only
    rng = seeded_rng(theme_id, "composer-frost")
    frost = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    fd = ImageDraw.Draw(frost)
    for _ in range(180):
        x = rng.randint(12, w - 12)
        # Skew strongly toward top rim (y in 0..90) so center text input stays spotless
        y = int((rng.random() ** 2.6) * (h * 0.55))
        falloff = max(0.15, 1.0 - y / (h * 0.55))
        alpha = int(rng.randint(16, 48 if dark else 62) * falloff)
        col = mix_rgb(glow_c, (255, 255, 255), 0.7)
        rx = rng.randint(1, 3)
        ry = 1
        fd.ellipse((x - rx, y - ry, x + rx, y + ry), fill=(*col, alpha))
    frost = frost.filter(ImageFilter.GaussianBlur(radius=0.8))
    canvas = Image.alpha_composite(canvas, frost)

    # Crisp 2px top specular highlight line
    rim = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    rd = ImageDraw.Draw(rim)
    rd.line((40, 1, w - 40, 1), fill=(*mix_rgb(glow_c, (255, 255, 255), 0.75), 110 if dark else 190), width=2)
    rim = rim.filter(ImageFilter.GaussianBlur(radius=1.2))
    canvas = Image.alpha_composite(canvas, rim)

    # Calm the text-entry core
    core = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    ImageDraw.Draw(core).rounded_rectangle((36, 44, w - 36, h - 24), radius=24, fill=(*base, 130))
    core = core.filter(ImageFilter.GaussianBlur(radius=28))
    canvas = Image.alpha_composite(canvas, core)

    return apply_film_grain(canvas.convert("RGB"), rng, 1.8)


def generate_chat_header(
    theme_id: str,
    palette: dict[str, str],
    recipe: ThemeVisualRecipe,
) -> Image.Image:
    """1600x240 clean horizontal atmospheric header banner."""
    w, h = 1600, 240
    base = parse_hex(palette["background"])
    dark = is_dark_color(base)
    glow_a = parse_hex(recipe.glow_a)
    glow_b = parse_hex(recipe.glow_b)
    glow_c = parse_hex(recipe.glow_c)

    if dark:
        canvas = build_gradient_image(
            (w // 2, h // 2),
            (mix_rgb(base, glow_b, 0.12), mix_rgb(base, glow_a, 0.18), base, mix_rgb(base, glow_a, 0.10)),
        ).convert("RGBA")
    else:
        canvas = build_gradient_image(
            (w // 2, h // 2),
            (mix_rgb(base, (255, 255, 255), 0.35), mix_rgb(base, glow_a, 0.18), base, mix_rgb(base, glow_b, 0.14)),
        ).convert("RGBA")

    canvas = composite_glow_blob(canvas, (0.58, -0.35, 1.08, 1.25), glow_a, 86 if dark else 94, 0.25)
    canvas = composite_glow_blob(canvas, (0.76, -0.25, 1.15, 0.95), glow_b, 72 if dark else 82, 0.22)
    canvas = composite_caustic_ribbon(
        canvas,
        [(-0.02, 0.72), (0.38, 0.56), (0.74, 0.68), (1.03, 0.42)],
        mix_rgb(glow_a, glow_c, 0.5),
        68 if dark else 80,
        width_ratio=0.14,
        blur_ratio=0.14,
    )

    # Keep the left title zone quiet for maximum title readability
    quiet = Image.new("RGBA", (w // 2, h // 2), (0, 0, 0, 0))
    ImageDraw.Draw(quiet).rectangle((0, 0, int(w * 0.28), h // 2), fill=(*base, 140))
    quiet = quiet.filter(ImageFilter.GaussianBlur(radius=36))
    canvas = Image.alpha_composite(canvas, quiet)

    full = canvas.convert("RGB").resize((w, h), Image.Resampling.BICUBIC)
    rng = seeded_rng(theme_id, "header-grain")
    return apply_film_grain(full, rng, recipe.grain_strength * 0.7)


def save_webp_with_budget(img: Image.Image, dest: Path, max_bytes: int, initial_quality: int = 86) -> int:
    """Save WebP with high visual quality while strictly staying under max_bytes."""
    for quality in (initial_quality, 82, 78, 72, 66, 60):
        img.save(dest, format="WEBP", quality=quality, method=6)
        size = dest.stat().st_size
        if size <= max_bytes:
            return size
    raise RuntimeError(
        f"asset {dest} exceeded budget ({dest.stat().st_size} > {max_bytes} bytes) even at q=60"
    )


def load_theme_json(preset_dir: Path) -> dict[str, Any]:
    path = preset_dir / "theme.json"
    if not path.is_file():
        raise FileNotFoundError(f"missing theme.json at {path}")
    return json.loads(path.read_text(encoding="utf-8"))


def generate_for_theme(theme_id: str) -> dict[str, int]:
    preset_dir = PRESETS_ROOT / theme_id
    data = load_theme_json(preset_dir)
    assets: dict[str, str] = data.get("assets") or {}
    if theme_id == "shiju-monochrome" or not assets:
        return {}
    if theme_id in CURATED_ASSET_PRESET_IDS:
        return {
            filename: (preset_dir / filename).stat().st_size
            for filename in assets.values()
            if (preset_dir / filename).is_file()
        }

    recipe = RECIPES.get(theme_id)
    if recipe is None:
        raise KeyError(f"missing visual recipe for preset `{theme_id}`")

    palette: dict[str, str] = data["palette"]
    appearance: dict[str, Any] = data.get("appearance") or {}
    generated: dict[str, int] = {}

    if "background" in assets:
        filename = assets["background"]
        img = generate_background(theme_id, palette, recipe)
        generated[filename] = save_webp_with_budget(
            img, preset_dir / filename, ASSET_SPECS["background.webp"][1], initial_quality=85
        )
    if "cover" in assets:
        filename = assets["cover"]
        img = generate_cover(theme_id, palette, recipe)
        generated[filename] = save_webp_with_budget(
            img, preset_dir / filename, ASSET_SPECS["cover.webp"][1], initial_quality=86
        )
    if "sidebar_bg" in assets:
        filename = assets["sidebar_bg"]
        img = generate_sidebar_bg(theme_id, palette, recipe)
        generated[filename] = save_webp_with_budget(
            img, preset_dir / filename, ASSET_SPECS["sidebar_bg.webp"][1], initial_quality=85
        )
    if "composer_rim_texture" in assets:
        filename = assets["composer_rim_texture"]
        img = generate_composer_rim_texture(theme_id, palette, appearance, recipe)
        generated[filename] = save_webp_with_budget(
            img, preset_dir / filename, ASSET_SPECS["composer_rim_texture.webp"][1], initial_quality=85
        )
    if "chat_header" in assets:
        filename = assets["chat_header"]
        img = generate_chat_header(theme_id, palette, recipe)
        generated[filename] = save_webp_with_budget(
            img, preset_dir / filename, ASSET_SPECS["chat_header.webp"][1], initial_quality=85
        )

    return generated


def validate_hex(errors: list[str], ctx: str, value: Any) -> None:
    if not isinstance(value, str) or not HEX_RE.match(value):
        errors.append(f"{ctx}: invalid hex color `{value}`")


def verify_all_presets() -> tuple[list[str], dict[str, dict[str, Any]]]:
    errors: list[str] = []
    stats: dict[str, dict[str, Any]] = {}

    if not PRESETS_ROOT.is_dir():
        return [f"presets root missing: {PRESETS_ROOT}"], stats

    found_dirs = sorted(p.name for p in PRESETS_ROOT.iterdir() if p.is_dir())
    expected_sorted = sorted(EXPECTED_PRESET_IDS)
    if found_dirs != expected_sorted:
        missing = sorted(set(expected_sorted) - set(found_dirs))
        extra = sorted(set(found_dirs) - set(expected_sorted))
        errors.append(
            f"preset directory set mismatch: expected {len(expected_sorted)}, found {len(found_dirs)}; "
            f"missing={missing}, extra={extra}"
        )

    for theme_id in found_dirs:
        preset_dir = PRESETS_ROOT / theme_id
        theme_path = preset_dir / "theme.json"
        if not theme_path.is_file():
            errors.append(f"{theme_id}: missing theme.json")
            continue
        try:
            data = json.loads(theme_path.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"{theme_id}: invalid JSON in theme.json: {exc}")
            continue

        # Top-level schema check
        allowed_top = {"id", "name", "tagline", "palette", "assets", "appearance", "icons"}
        unknown_top = set(data.keys()) - allowed_top
        if unknown_top:
            errors.append(f"{theme_id}: unknown top-level keys {sorted(unknown_top)}")

        if data.get("id") != theme_id or not ID_RE.match(str(data.get("id", ""))):
            errors.append(f"{theme_id}: id `{data.get('id')}` invalid or mismatches directory")
        name = data.get("name", "")
        if not isinstance(name, str) or not (1 <= len(name) <= 80):
            errors.append(f"{theme_id}: invalid name `{name}`")
        tagline = data.get("tagline")
        if tagline is not None and (not isinstance(tagline, str) or len(tagline) > 160):
            errors.append(f"{theme_id}: invalid tagline")

        # Palette & WCAG AA contrast
        palette = data.get("palette")
        if not isinstance(palette, dict):
            errors.append(f"{theme_id}: missing palette object")
            continue
        for key in ("background", "text", "primary", "success", "warning", "danger"):
            validate_hex(errors, f"{theme_id}.palette.{key}", palette.get(key))

        contrast = 0.0
        if HEX_RE.match(str(palette.get("background", ""))) and HEX_RE.match(str(palette.get("text", ""))):
            contrast = contrast_ratio(parse_hex(palette["text"]), parse_hex(palette["background"]))
            if contrast < 4.5:
                errors.append(
                    f"{theme_id}: text/background contrast {contrast:.2f} < 4.5 (WCAG AA)"
                )

        # Appearance validation
        appearance = data.get("appearance") or {}
        if not isinstance(appearance, dict):
            errors.append(f"{theme_id}: appearance must be an object")
            appearance = {}
        for hex_field in (
            "input_bg",
            "input_border",
            "input_text",
            "panel_bg",
            "panel_border",
            "button_bg",
            "button_text",
        ):
            if hex_field in appearance and appearance[hex_field] is not None:
                validate_hex(errors, f"{theme_id}.appearance.{hex_field}", appearance[hex_field])

        glass_style = appearance.get("glass_style")
        if glass_style not in ALLOWED_GLASS_STYLES:
            errors.append(f"{theme_id}: missing or invalid appearance.glass_style `{glass_style}`")
        blur = appearance.get("blur_radius_px")
        if not isinstance(blur, int) or not (0 <= blur <= 48):
            errors.append(f"{theme_id}: invalid appearance.blur_radius_px `{blur}`")
        spec = appearance.get("specular_intensity")
        if not isinstance(spec, int) or not (0 <= spec <= 100):
            errors.append(f"{theme_id}: invalid appearance.specular_intensity `{spec}`")
        hairline = appearance.get("hairline_alpha")
        if not isinstance(hairline, int) or not (0 <= hairline <= 100):
            errors.append(f"{theme_id}: invalid appearance.hairline_alpha `{hairline}`")
        glow = appearance.get("ambient_glow")
        if glow not in ALLOWED_AMBIENT_GLOWS:
            errors.append(f"{theme_id}: invalid appearance.ambient_glow `{glow}`")
        backdrop = appearance.get("window_backdrop")
        if backdrop not in ALLOWED_WINDOW_BACKDROPS:
            errors.append(f"{theme_id}: invalid appearance.window_backdrop `{backdrop}`")
        density = appearance.get("chrome_density")
        if density not in ALLOWED_CHROME_DENSITIES:
            errors.append(f"{theme_id}: invalid appearance.chrome_density `{density}`")
        fade = appearance.get("sidebar_fade_px")
        if not isinstance(fade, int) or not (0 <= fade <= 120):
            errors.append(f"{theme_id}: invalid appearance.sidebar_fade_px `{fade}`")
        for alpha_field in (
            "panel_alpha",
            "chat_header_alpha",
            "chat_body_alpha",
            "chat_input_alpha",
            "sidebar_alpha",
            "topbar_alpha",
            "modal_alpha",
        ):
            if alpha_field in appearance and appearance[alpha_field] is not None:
                val = appearance[alpha_field]
                if not isinstance(val, int) or not (0 <= val <= 255):
                    errors.append(f"{theme_id}: invalid appearance.{alpha_field} `{val}`")
        for fit_field in ("chat_header_image_fit", "chat_body_image_fit", "chat_input_image_fit"):
            if fit_field in appearance and appearance[fit_field] is not None:
                if appearance[fit_field] not in ALLOWED_IMAGE_FITS:
                    errors.append(f"{theme_id}: invalid appearance.{fit_field}")

        # Icons validation
        icons = data.get("icons") or {}
        if not isinstance(icons, dict):
            errors.append(f"{theme_id}: icons must be an object")
            icons = {}
        if icons.get("family") not in ALLOWED_ICON_FAMILIES:
            errors.append(f"{theme_id}: invalid icons.family `{icons.get('family')}`")
        if icons.get("stroke_style") not in ALLOWED_ICON_STROKES:
            errors.append(f"{theme_id}: invalid icons.stroke_style `{icons.get('stroke_style')}`")
        if icons.get("tint_mode") not in ALLOWED_ICON_TINTS:
            errors.append(f"{theme_id}: invalid icons.tint_mode `{icons.get('tint_mode')}`")

        if glass_style != "liquid":
            errors.append(f"{theme_id}: bundled preset must use glass_style=liquid")
        if backdrop != "liquid_glass":
            errors.append(f"{theme_id}: bundled preset must use window_backdrop=liquid_glass")

        # Tahoe & flagship specific contract checks
        if theme_id in TAHOE_PRESET_IDS:
            if not (isinstance(blur, int) and 24 <= blur <= 28):
                errors.append(f"{theme_id}: tahoe preset blur_radius_px must be in 24..=28")
            if not (isinstance(spec, int) and 75 <= spec <= 88):
                errors.append(f"{theme_id}: tahoe preset specular_intensity must be in 75..=88")
            if icons.get("family") != "feather":
                errors.append(f"{theme_id}: tahoe preset icons.family must be feather")
            if (data.get("assets") or {}).get("composer_rim_texture") != "composer_rim_texture.webp":
                errors.append(f"{theme_id}: tahoe preset must declare composer_rim_texture.webp")

        if theme_id in FLAGSHIP_PRESET_IDS:
            for req_slot in ("cover", "background", "sidebar_bg", "composer_rim_texture"):
                if not (data.get("assets") or {}).get(req_slot):
                    errors.append(f"{theme_id}: flagship preset missing assets.{req_slot}")

        # Assets integrity, decoding, dimension & size guardrails
        assets = data.get("assets") or {}
        if not isinstance(assets, dict):
            errors.append(f"{theme_id}: assets must be an object")
            assets = {}

        disk_files = {p.name for p in preset_dir.iterdir() if p.is_file()}
        referenced_files = {"theme.json"}
        asset_sizes: dict[str, int] = {}

        if theme_id == "shiju-monochrome":
            if assets:
                errors.append(f"{theme_id}: monochrome must declare empty assets")
        else:
            for req_slot in ("cover", "background"):
                if not assets.get(req_slot):
                    errors.append(f"{theme_id}: missing required assets.{req_slot}")

        for slot, filename in assets.items():
            if not isinstance(filename, str) or "/" in filename or "\\" in filename or ".." in filename:
                errors.append(f"{theme_id}: unsafe asset filename `{filename}` for slot `{slot}`")
                continue
            referenced_files.add(filename)
            asset_path = preset_dir / filename
            if not asset_path.is_file():
                errors.append(f"{theme_id}: declared assets.{slot}={filename} missing on disk")
                continue
            size = asset_path.stat().st_size
            asset_sizes[filename] = size
            if filename in ASSET_SPECS:
                expected_dim, max_bytes = ASSET_SPECS[filename]
                if size > max_bytes:
                    errors.append(
                        f"{theme_id}: {filename} size {size} bytes exceeds budget {max_bytes} bytes"
                    )
                if size < 1024:
                    errors.append(f"{theme_id}: {filename} suspiciously small ({size} bytes)")
            else:
                expected_dim = None

            try:
                with Image.open(asset_path) as im:
                    im.load()
                    if expected_dim is not None and im.size != expected_dim:
                        errors.append(
                            f"{theme_id}: {filename} dimensions {im.size} != expected {expected_dim}"
                        )
            except Exception as exc:
                errors.append(f"{theme_id}: failed to decode {filename}: {exc}")

        orphans = sorted(disk_files - referenced_files)
        if orphans:
            errors.append(f"{theme_id}: unreferenced files in preset directory: {orphans}")

        stats[theme_id] = {
            "contrast": contrast,
            "glass_style": glass_style,
            "icon_family": icons.get("family"),
            "assets": asset_sizes,
        }

    return errors, stats


def print_summary(stats: dict[str, dict[str, Any]]) -> None:
    total_files = 0
    total_bytes = 0
    by_type: dict[str, list[int]] = {}
    min_contrast = 99.0
    min_contrast_id = ""

    for theme_id, entry in sorted(stats.items()):
        c = entry["contrast"]
        if c < min_contrast:
            min_contrast = c
            min_contrast_id = theme_id
        for fname, sz in entry["assets"].items():
            total_files += 1
            total_bytes += sz
            by_type.setdefault(fname, []).append(sz)

    print(f"Verified {len(stats)} bundled presets | {total_files} image assets | total {total_bytes / 1024:.1f} KB")
    print(f"Minimum text/background contrast: {min_contrast:.2f}:1 ({min_contrast_id})")
    for fname, sizes in sorted(by_type.items()):
        print(
            f"  {fname:26s}: count={len(sizes):2d}, "
            f"min={min(sizes) / 1024:5.1f} KB, max={max(sizes) / 1024:5.1f} KB, "
            f"avg={(sum(sizes) / len(sizes)) / 1024:5.1f} KB"
        )


def main() -> int:
    if not features.check("webp"):
        sys.stderr.write("error: Pillow installation lacks WebP encoder support.\n")
        return 1

    parser = argparse.ArgumentParser(
        description="Generate and verify ShiJu bundled theme WebP assets."
    )
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--all", action="store_true", help="Regenerate assets for all 36 bundled presets")
    group.add_argument("--theme", metavar="ID", help="Regenerate assets for a single preset ID")
    group.add_argument(
        "--verify-only",
        action="store_true",
        help="Validate all 36 theme.json manifests, contrast ratios, and image assets without writing",
    )
    args = parser.parse_args()

    if args.theme:
        theme_id = args.theme.strip()
        if theme_id not in EXPECTED_PRESET_IDS:
            sys.stderr.write(f"error: unknown preset id `{theme_id}`\n")
            return 1
        generated = generate_for_theme(theme_id)
        if not generated:
            print(f"[{theme_id}] monochrome/no-asset preset (0 files generated)")
        else:
            summary = ", ".join(f"{k}={v / 1024:.1f}KB" for k, v in sorted(generated.items()))
            print(f"[{theme_id}] generated: {summary}")
        return 0

    if args.all:
        for theme_id in EXPECTED_PRESET_IDS:
            generated = generate_for_theme(theme_id)
            if not generated:
                print(f"[{theme_id}] no image assets (pure palette)")
            else:
                summary = ", ".join(f"{k}={v / 1024:.1f}KB" for k, v in sorted(generated.items()))
                print(f"[{theme_id}] {summary}")

    errors, stats = verify_all_presets()
    print_summary(stats)
    if errors:
        sys.stderr.write(f"\nVerification failed with {len(errors)} error(s):\n")
        for err in errors:
            sys.stderr.write(f"  - {err}\n")
        return 1
    print(f"ALL {len(EXPECTED_PRESET_IDS)} BUNDLED PRESETS PASSED VERIFICATION.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
