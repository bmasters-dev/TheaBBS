#!/usr/bin/env python3
"""Cloud Nine BBS demo: make the sample media for the board's libraries.

    python3 demo/cloud-nine/make_media.py [--only pictures,music,videos,documents,avatars]
                                          [--jobs N] [--no-raw | --raw DIR]

Writes everything into demo/cloud-nine/build/media/ (scratch files go to build/work/).
Needs Python 3 with Pillow, and the `ffmpeg`, `ffprobe` and `sox` commands. Nothing comes
from the network: every fallback picture is drawn and every fallback sound synthesized here
from a fixed seed, so the same files come out on every run (with the same Pillow, ffmpeg and
sox versions).

Raw art in demo/cloud-nine/raw/ (Flux pictures, ACE-Step songs, Wan videos; see PROMPTS.md)
replaces the drawn/synthesized fallback for its slot, keeping the slot's output name:

    raw/pic-NN.png      picture slot NN (1..24): cover-cropped to the slot's size and saved
                        in the slot's format (JPEG quality 90). For the two GIF slots the raw
                        picture becomes the still background the animation runs over.
    raw/avatar-NN.png   avatar NN (1..30), resized to 512x512 PNG
    raw/cover-N.png     album cover N (1..8), resized to 600x600 JPEG
    raw/song-N.mp3      song N (1..8): transcoded to the slot's format, tagged, cover embedded;
                        its length comes from the file
    raw/video-N.mp4     video N (1..6): transcoded to the slot's format and size

manifest.json
-------------
build/media/manifest.json is one JSON object:

    {"format": "cloud-nine-media/1", "seed": 20070530, "files": [entry, ...]}

The entries are sorted by path. Every entry has:

    path         path under build/media with forward slashes, e.g. "pictures/first-light.png"
    kind         "picture" | "music" | "video" | "document" | "avatar"
    title        short human title
    description  one or two sentences in the voice of the member who uploaded it
    mime         MIME type, e.g. "image/jpeg", "audio/mpeg", "video/webm"
    bytes        file size
    source       "drawn" (made by this script) or "raw" (from raw/)

and, by kind (a reader may ignore any of these):

    picture   width, height; "animated": true for the GIFs; "camera": {make, model, taken,
              latitude, longitude} for the two JPEGs that carry EXIF camera notes.
              Album covers are pictures too, with "role": "cover" and "cover_for": song path.
    music     band, album, song (same as title), track, year, duration_seconds, cover (path)
    video     width, height, duration_seconds
    avatar    width, height, number (1..30)
"""

import argparse
import base64
import io
import json
import math
import os
import random
import shutil
import struct
import subprocess
import sys
import textwrap
import time
import zipfile
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont, ImageOps
from PIL.ExifTags import GPS, IFD, Base

HERE = Path(__file__).resolve().parent
RAW = Path(os.environ.get("CLOUD_NINE_RAW") or HERE / "raw")
BUILD = HERE / "build"
OUT = BUILD / "media"
WORK = BUILD / "work"
SEED = 20070530
SR = 44100
R_ = Image.Resampling


def rng_for(*parts):
    # str seeds are hashed with SHA-512 by `random`, so this is stable across runs.
    return random.Random(f"{SEED}:" + ":".join(str(p) for p in parts))


def run(cmd, cwd=None, inp=None):
    p = subprocess.run([str(c) for c in cmd], cwd=cwd, input=inp, stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE)
    if p.returncode != 0:
        raise RuntimeError(f"{cmd[0]} failed: {' '.join(map(str, cmd))[:400]}\n"
                           f"{p.stderr.decode(errors='replace')[-2000:]}")
    return p.stdout


def probe_duration(path):
    out = run(["ffprobe", "-v", "error", "-show_entries", "format=duration",
               "-of", "default=nw=1:nk=1", path])
    return round(float(out.decode().strip()), 2)


# --------------------------------------------------------------------------------------------
# English-sounding gibberish
# --------------------------------------------------------------------------------------------

ADJ = ("quiet gentle patient glossy borrowed sleepy polite careful sunny tidy humble cheerful "
       "folded spare silver soft distant brave honest tiny generous curious lukewarm friendly "
       "modest second-hand velvet early luminous sincere reliable bashful").split()
NOUN = ("folder morning kettle window meadow promise puddle ladder envelope teaspoon harbor "
        "ribbon lantern cardigan bicycle afternoon pebble umbrella notebook doorstep postcard "
        "balloon orchard staircase sandwich compass blanket garden whistle modem").split()
PLURAL = ("clouds bubbles spoons pebbles mornings postcards ladders kites puddles mittens "
          "buttons raindrops sandwiches umbrellas pigeons slippers floppy-disks").split()
VERB_PAST = ("kept borrowed folded admired remembered polished forgave misplaced returned "
             "explained painted ignored welcomed").split()
VERB = "agree wander settle glow hum behave drift sparkle apologize rest wait".split()
ADV = "politely quietly almost gently happily slowly mostly proudly".split()
PLACE = ["behind the bakery", "under the second hill", "near the good bench",
         "past the water tower", "on the top shelf", "beside the duck pond",
         "at the end of the pier", "inside the blue folder"]
WHEN = ["on Tuesday", "every spring", "after lunch", "before the rain", "last Saturday",
        "most mornings", "around teatime", "during the long weekend"]
PERSON = ["my cousin", "the mailman", "our neighbor", "my aunt Doris", "the club treasurer",
          "a man with a kite", "the lady from the bakery", "the sysop"]

TEMPLATES = [
    "The {adj} {noun} {vp} its promise to the {adj2} {noun2}, and nobody minded the extra {pl}.",
    "{when}, I {vp} a {adj} {noun} {place}.",
    "If the {noun} stays {adj}, the {pl} will {verb} {adv} by {when}.",
    "{person} says the {pl} {verb} better when the {noun} is {adj}.",
    "Every {adj} {noun} deserves a {adj2} {noun2}, at least {when}.",
    "We {vp} the {pl} {place} and they {adv} agreed with the {noun}.",
    "It is mostly {pl}, but the {noun} in the corner is {adj} on purpose.",
    "Nobody {vp} the {noun}, so it {vp2} the {pl} instead.",
    "The {pl} were {adj} {when}, which is more than the {noun} can say.",
    "Please be {adj} with the {noun}; it has seen a great many {pl}.",
]


def sentence(r):
    a, b = r.sample(ADJ, 2)
    n1, n2 = r.sample(NOUN, 2)
    v1, v2 = r.sample(VERB_PAST, 2)
    s = r.choice(TEMPLATES).format(adj=a, adj2=b, noun=n1, noun2=n2, vp=v1, vp2=v2,
                                   pl=r.choice(PLURAL), verb=r.choice(VERB), adv=r.choice(ADV),
                                   place=r.choice(PLACE), when=r.choice(WHEN),
                                   person=r.choice(PERSON))
    return s[0].upper() + s[1:]


def paragraph(r, n):
    return " ".join(sentence(r) for _ in range(n))


OPENERS = [
    "Here is {s}, fresh from my good folder.",
    "My best attempt at {s} so far.",
    "Another one for the wallpaper drawer: {s}.",
    "{P} asked for {s}, so here you go.",
    "Found {s} {place}, and it waited for me politely.",
    "Took this one {when}; {s}, more or less.",
]


def describe(r, subject):
    o = r.choice(OPENERS).format(s=subject, P=r.choice(PERSON).capitalize(),
                                 place=r.choice(PLACE), when=r.choice(WHEN))
    return o[0].upper() + o[1:] + " " + sentence(r)


# --------------------------------------------------------------------------------------------
# Drawing helpers
# --------------------------------------------------------------------------------------------

def mix(c1, c2, t):
    return tuple(int(round(a + (b - a) * t)) for a, b in zip(c1, c2))


def sample_stops(stops, t):
    if t <= stops[0][0]:
        return stops[0][1]
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        if t <= p1:
            return mix(c0, c1, (t - p0) / (p1 - p0) if p1 > p0 else 0)
    return stops[-1][1]


def vgrad(w, h, stops):
    strip = Image.new("RGB", (1, h))
    strip.putdata([sample_stops(stops, y / max(1, h - 1)) for y in range(h)])
    return strip.resize((w, h), R_.NEAREST).convert("RGBA")


def vmask(w, h, stops):
    strip = Image.new("L", (1, h))
    strip.putdata([sample_stops([(p, (v,)) for p, v in stops], y / max(1, h - 1))[0]
                   for y in range(h)])
    return strip.resize((w, h), R_.NEAREST)


@lru_cache(maxsize=None)
def _radial(power):
    n = 256
    c = (n - 1) / 2
    data = []
    for y in range(n):
        for x in range(n):
            d = math.hypot(x - c, y - c) / (n / 2)
            data.append(int(255 * max(0.0, 1 - d) ** power))
    m = Image.new("L", (n, n))
    m.putdata(data)
    return m


def radial_mask(w, h, power=1.0, alpha=1.0):
    m = _radial(round(power, 2)).resize((max(1, int(w)), max(1, int(h))), R_.BICUBIC)
    if alpha < 1:
        m = m.point(lambda v: int(v * alpha))
    return m


def comp(base, layer, x, y):
    """alpha_composite that accepts off-canvas positions."""
    x, y = int(round(x)), int(round(y))
    lw, lh = layer.size
    bw, bh = base.size
    x0, y0, x1, y1 = max(0, x), max(0, y), min(bw, x + lw), min(bh, y + lh)
    if x1 <= x0 or y1 <= y0:
        return
    base.alpha_composite(layer.crop((x0 - x, y0 - y, x1 - x, y1 - y)), (x0, y0))


def paint(base, mask, fill, x=0, y=0, alpha=1.0):
    if isinstance(fill, tuple):
        layer = Image.new("RGBA", mask.size, tuple(fill[:3]) + (255,))
    else:
        layer = fill.convert("RGBA").copy()
    m = mask if alpha >= 1 else mask.point(lambda v: int(v * alpha))
    layer.putalpha(ImageChops.multiply(m, layer.getchannel("A")))
    comp(base, layer, x, y)


def glow(base, cx, cy, rx, ry=None, color=(255, 255, 255), alpha=1.0, power=1.5, angle=0):
    ry = ry or rx
    m = radial_mask(2 * rx, 2 * ry, power, alpha)
    if angle:
        m = m.rotate(angle, expand=True, resample=R_.BICUBIC)
    layer = Image.new("RGBA", m.size, tuple(color) + (255,))
    layer.putalpha(m)
    comp(base, layer, cx - m.size[0] / 2, cy - m.size[1] / 2)


def black(w, h):
    return Image.new("RGBA", (w, h), (0, 0, 0, 255))


def screen(base, light):
    return ImageChops.screen(base.convert("RGB"), light.convert("RGB")).convert("RGBA")


def poly_mask(pts, ss=3):
    """Anti-aliased mask of a polygon, cropped to its bounding box: (mask, x0, y0)."""
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    x0, y0 = int(math.floor(min(xs))) - 2, int(math.floor(min(ys))) - 2
    w, h = int(math.ceil(max(xs))) - x0 + 3, int(math.ceil(max(ys))) - y0 + 3
    m = Image.new("L", (w * ss, h * ss))
    ImageDraw.Draw(m).polygon([((x - x0) * ss, (y - y0) * ss) for x, y in pts], fill=255)
    return m.resize((w, h), R_.LANCZOS), x0, y0


def font(size):
    for p in ["/usr/share/fonts/truetype/quicksand/Quicksand-Bold.ttf",
              "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"]:
        if Path(p).exists():
            return ImageFont.truetype(p, size)
    found = sorted(Path("/usr/share/fonts").rglob("*.ttf"))
    return ImageFont.truetype(str(found[0]), size) if found else ImageFont.load_default()


# --- scenery ---------------------------------------------------------------------------------

SKIES = {
    "day": [(0, (28, 105, 215)), (0.5, (95, 170, 245)), (1, (205, 235, 255))],
    "soft": [(0, (90, 160, 230)), (1, (225, 242, 255))],
    "sunset": [(0, (40, 55, 130)), (0.45, (235, 120, 110)), (0.7, (255, 190, 120)),
               (1, (255, 225, 160))],
    "dusk": [(0, (25, 30, 85)), (0.5, (110, 70, 140)), (0.8, (240, 140, 110)),
             (1, (255, 200, 140))],
    "night": [(0, (3, 6, 28)), (0.6, (10, 35, 75)), (1, (25, 70, 110))],
    "deep": [(0, (2, 4, 20)), (1, (10, 20, 50))],
    "sea": [(0, (40, 170, 210)), (0.5, (15, 95, 160)), (1, (5, 35, 95))],
    "aero": [(0, (0, 30, 95)), (0.6, (0, 85, 160)), (1, (0, 140, 190))],
    "leaf": [(0, (20, 70, 30)), (0.5, (70, 140, 40)), (1, (160, 205, 70))],
    "winter": [(0, (40, 110, 210)), (0.6, (130, 190, 245)), (1, (225, 240, 255))],
}


def cloud_specs(W, H, r, n, y0, y1, wmin, wmax, period=None):
    out = []
    for _ in range(n):
        cw = W * r.uniform(wmin, wmax)
        ch = cw * r.uniform(0.28, 0.42)
        cx = r.uniform(0, period) if period else r.uniform(-0.1 * W, 1.1 * W)
        out.append((cx, H * r.uniform(y0, y1), cw, ch))
    return sorted(out, key=lambda c: c[2])


def draw_clouds(img, r, specs, shade=(196, 212, 236), lit=(255, 255, 255), opacity=1.0,
                period=None, scale=4):
    W, H = img.size
    w, h = math.ceil(W / scale), math.ceil(H / scale)
    body, light = Image.new("L", (w, h)), Image.new("L", (w, h))
    db, dl = ImageDraw.Draw(body), ImageDraw.Draw(light)
    shifts = [0] if not period else [k * period for k in range(-1, int(W / period) + 2)]
    s = scale
    for cx, cy, cw, ch in specs:
        base = cy + ch * 0.5
        n = max(4, int(cw / ch * 3.2))
        puffs = []
        for i in range(n):
            t = min(1, max(0, (i + r.uniform(-0.35, 0.35)) / (n - 1)))
            hump = math.sin(math.pi * (0.08 + 0.84 * t))
            rad = ch * (0.18 + 0.42 * hump) * r.uniform(0.75, 1.15)
            puffs.append((cx - cw / 2 + cw * t, base - rad * r.uniform(0.75, 1.05), rad))
        for _ in range(max(1, n // 3)):
            rad = ch * r.uniform(0.25, 0.4)
            puffs.append((cx - cw / 2 + cw * r.uniform(0.25, 0.75), base - ch * 0.55 - rad * 0.3,
                          rad))
        for dx in shifts:
            for px, py, rad in puffs:
                px += dx
                db.ellipse(((px - rad) / s, (py - rad) / s, (px + rad) / s, (py + rad) / s),
                           fill=255)
                lx, ly, lr = px - rad * 0.12, py - rad * 0.22, rad * 0.8
                dl.ellipse(((lx - lr) / s, (ly - lr) / s, (lx + lr) / s, (ly + lr) / s), fill=255)
            db.ellipse(((cx - cw * 0.48 + dx) / s, (base - ch * 0.22) / s,
                        (cx + cw * 0.48 + dx) / s, (base + ch * 0.04) / s), fill=255)
    rb = max(0.8, H / s * 0.004)
    body = body.filter(ImageFilter.GaussianBlur(rb)).resize((W, H), R_.BICUBIC)
    light = light.filter(ImageFilter.GaussianBlur(rb * 2.5)).resize((W, H), R_.BICUBIC)
    light = ImageChops.multiply(light, body)
    paint(img, body, shade, alpha=opacity)
    paint(img, light, lit, alpha=opacity)


def ridge(W, r, base_y, amp, waves=3):
    comps = [(r.uniform(0.6, 2.4) * (k + 1), r.uniform(0, 6.28), r.uniform(0.5, 1) / (k + 1))
             for k in range(waves)]
    tot = sum(a for *_, a in comps)
    return lambda x: base_y - amp * sum(a * math.sin(f * x / W * math.pi + p)
                                        for f, p, a in comps) / tot


def draw_hill(img, f, top, bottom, rim=None, step=8):
    W, H = img.size
    top_pts = [(x, f(x)) for x in range(-step, W + 2 * step, step)]
    pts = top_pts + [(W + step, H + 2), (-step, H + 2)]
    mask = Image.new("L", (W, H))
    ImageDraw.Draw(mask).polygon(pts, fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(1.0))
    ytop = max(0, min(p[1] for p in top_pts))
    paint(img, mask, vgrad(W, H, [(ytop / H, top), (1, bottom)]))
    if rim:
        rm = Image.new("L", (W, H))
        ImageDraw.Draw(rm).line(top_pts, fill=255, width=max(2, int(H * 0.014)))
        rm = ImageChops.multiply(rm.filter(ImageFilter.GaussianBlur(H * 0.012)), mask)
        paint(img, rm, rim, alpha=0.8)
    return mask


def draw_water(img, r, y0, stops, sun_x=None, n=None):
    W, H = img.size
    y0 = int(y0)
    img.paste(vgrad(W, H - y0, stops), (0, y0))
    lay = Image.new("RGBA", (W, H - y0), (0, 0, 0, 0))
    d = ImageDraw.Draw(lay)
    n = n or int(W * 0.6)
    for _ in range(n):
        p = r.random() ** 1.6
        y = p * (H - y0)
        ln = W * (0.008 + 0.06 * p) * r.uniform(0.5, 1.5)
        x = r.uniform(-ln, W)
        if sun_x is not None and r.random() < 0.35:
            x = sun_x + r.gauss(0, W * (0.02 + 0.12 * p)) - ln / 2
        th = 1 + 3 * p
        col = (255, 255, 255, int(r.uniform(40, 120))) if r.random() < 0.7 else (0, 30, 70, 50)
        d.ellipse((x, y - th / 2, x + ln, y + th / 2), fill=col)
    comp(img, lay.filter(ImageFilter.GaussianBlur(0.7)), 0, y0)


def bokeh(light, r, n, rmin, rmax, colors, alpha=0.35, area=None):
    W, H = light.size
    x0, y0, x1, y1 = area or (0, 0, W, H)
    for _ in range(n):
        rad = r.uniform(rmin, rmax)
        col = r.choice(colors)
        a = alpha * r.uniform(0.5, 1)
        d = int(2 * rad) + 6
        im = Image.new("RGBA", (d, d), (0, 0, 0, 0))
        ImageDraw.Draw(im).ellipse((3, 3, d - 3, d - 3), fill=col + (int(a * 160),),
                                   outline=col + (int(a * 255),), width=max(1, int(rad * 0.08)))
        im = im.filter(ImageFilter.GaussianBlur(max(0.6, rad * 0.04)))
        comp(light, im, r.uniform(x0, x1) - d / 2, r.uniform(y0, y1) - d / 2)


def lens_flare(light, sx, sy):
    W, H = light.size
    dx, dy = W / 2 - sx, H / 2 - sy
    glow(light, sx, sy, W * 0.09, color=(255, 245, 220), alpha=0.9, power=2.0)
    glow(light, sx, sy, W * 0.32, H * 0.007, color=(255, 240, 220), alpha=0.7, power=1.2)
    for t, rr, col, a in [(0.35, 0.025, (120, 255, 200), .35), (0.65, 0.05, (120, 180, 255), .22),
                          (1.0, 0.018, (255, 200, 120), .45), (1.3, 0.08, (160, 120, 255), .15),
                          (1.6, 0.035, (120, 255, 160), .3)]:
        glow(light, sx + dx * t, sy + dy * t, W * rr, color=col, alpha=a, power=0.35)


def sunburst(img, cx, cy, n=18, color=(255, 255, 240), alpha=0.16, rot=0.0):
    W, H = img.size
    s = 4
    reach = math.hypot(W, H)
    m = Image.new("L", (W // s, H // s))
    d = ImageDraw.Draw(m)
    for i in range(n):
        a0 = rot + 2 * math.pi * i / n
        a1 = a0 + math.pi / n * 0.9
        d.polygon([(cx / s, cy / s), ((cx + reach * math.cos(a0)) / s, (cy + reach * math.sin(a0)) / s),
                   ((cx + reach * math.cos(a1)) / s, (cy + reach * math.sin(a1)) / s)], fill=255)
    m = m.filter(ImageFilter.GaussianBlur(2)).resize((W, H), R_.BICUBIC)
    fall = Image.new("L", (W, H))
    rm = radial_mask(reach * 1.4, reach * 1.4, 1.0)
    fall.paste(rm, (int(cx - reach * 0.7), int(cy - reach * 0.7)))
    paint(img, ImageChops.multiply(m, fall), color, alpha=alpha)


def stars(img, r, n, ymax=1.0):
    W, H = img.size
    d = ImageDraw.Draw(img, "RGBA")
    for _ in range(n):
        x, y = r.uniform(0, W), r.uniform(0, H * ymax)
        s = r.random() ** 3
        rad = 0.5 + 1.8 * s
        d.ellipse((x - rad, y - rad, x + rad, y + rad),
                  fill=(235, 240, 255, int(255 * (0.3 + 0.7 * s))))


def aurora(W, H, r, ribbons=3):
    s = 4
    w, h = W // s, H // s
    im = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(im, "RGBA")
    for k in range(ribbons):
        y0 = h * r.uniform(0.25, 0.5)
        a1, f1, p1 = h * r.uniform(0.05, 0.12), r.uniform(1, 3), r.uniform(0, 6.3)
        a2, f2, p2 = h * r.uniform(0.02, 0.05), r.uniform(4, 9), r.uniform(0, 6.3)
        L = h * r.uniform(0.2, 0.35)
        for x in range(w):
            u = x / w
            y = y0 + a1 * math.sin(f1 * u * 6.28 + p1) + a2 * math.sin(f2 * u * 6.28 + p2)
            amp = 0.5 + 0.5 * math.sin(u * 6.28 * r.uniform(0.9, 1.1) + p2 + k)
            ln = L * (0.6 + 0.4 * math.sin(u * 13 + p1))
            for j in range(10):
                t = j / 10
                col = mix((80, 255, 150), (150, 80, 255), t ** 1.3)
                a = int(150 * amp * (1 - t) ** 1.5)
                d.line((x, y - ln * t, x, y - ln * (t + 0.1)), fill=col + (a,))
    return im.filter(ImageFilter.GaussianBlur(2)).resize((W, H), R_.BICUBIC).convert("RGBA")


def ribbons(light, r, n=4):
    W, H = light.size
    s = 2
    w, h = W // s, H // s
    im = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(im, "RGBA")
    for k in range(n):
        col = r.choice([(90, 255, 230), (140, 255, 120), (120, 200, 255), (230, 255, 255)])
        y0 = h * r.uniform(0.3, 0.75)
        A, f, ph = h * r.uniform(0.08, 0.2), r.uniform(0.6, 1.4), r.uniform(0, 6.3)
        S, g, ph2 = h * r.uniform(0.05, 0.12), r.uniform(1, 2.5), r.uniform(0, 6.3)
        for j in range(36):
            o = (j / 35 - 0.5)
            pts = [(x, y0 + A * math.sin(f * x / w * 6.28 + ph)
                    + o * S * math.cos(g * x / w * 6.28 + ph2)) for x in range(0, w + 8, 8)]
            d.line(pts, fill=col + (int(28 + 40 * (1 - abs(o) * 2)),), width=1)
    light.alpha_composite(im.filter(ImageFilter.GaussianBlur(1.2)).resize((W, H), R_.BICUBIC)
                          .convert("RGBA"))


@lru_cache(maxsize=None)
def _bubble_base():
    n = 384
    c = (n - 1) / 2
    data = []
    import colorsys
    for y in range(n):
        for x in range(n):
            d = math.hypot(x - c, y - c) / (n / 2)
            if d > 1:
                data.append((0, 0, 0, 0))
                continue
            hue = (math.atan2(y - c, x - c) / 6.283 + d * 0.6) % 1
            rr, gg, bb = colorsys.hsv_to_rgb(hue, 0.35, 1.0)
            a = 255 * min(1, 0.07 + 0.9 * d ** 3.5)
            if d > 0.985:
                a *= (1 - d) / 0.015
            data.append((int(rr * 255), int(gg * 255), int(bb * 255), int(a)))
    im = Image.new("RGBA", (n, n))
    im.putdata(data)
    glow(im, n * 0.36, n * 0.28, n * 0.2, n * 0.12, alpha=0.9, power=0.9, angle=35)
    glow(im, n * 0.7, n * 0.74, n * 0.06, n * 0.04, alpha=0.6, power=1.0, angle=35)
    return im


def bubble(rad):
    return _bubble_base().resize((max(2, int(2 * rad)),) * 2, R_.LANCZOS)


def orb(rad, col, dark):
    n = max(8, int(2 * rad)) * 2
    im = Image.new("RGBA", (n, n), tuple(dark) + (255,))
    glow(im, n * 0.5, n * 0.62, n * 0.55, color=col, alpha=1, power=1.0)
    hl = vgrad(int(n * 0.7), int(n * 0.45), [(0, (255, 255, 255)), (1, (255, 255, 255))])
    hm = Image.new("L", hl.size)
    ImageDraw.Draw(hm).ellipse((0, 0, hl.size[0] - 1, hl.size[1] - 1), fill=255)
    hm = ImageChops.multiply(hm, vmask(hl.size[0], hl.size[1], [(0, 220), (1, 15)]))
    paint(im, hm, (255, 255, 255), int(n * 0.15), int(n * 0.04))
    m = Image.new("L", (n, n))
    ImageDraw.Draw(m).ellipse((1, 1, n - 2, n - 2), fill=255)
    im.putalpha(m)
    return im.resize((n // 2, n // 2), R_.LANCZOS)


def pine(img, x, ground, h, col, snow=True):
    d = ImageDraw.Draw(img, "RGBA")
    d.rectangle((x - h * 0.03, ground - h * 0.12, x + h * 0.03, ground), fill=(80, 55, 40, 255))
    tiers = 5
    for i in range(tiers):
        t = i / tiers
        yb = ground - h * 0.1 - h * 0.85 * t
        hw = h * 0.32 * (1 - t * 0.8)
        top = yb - h * 0.32
        d.polygon([(x - hw, yb), (x, top), (x + hw, yb)], fill=col + (255,))
        if snow:
            d.polygon([(x - hw * 0.7, yb - h * 0.1), (x, top), (x + hw * 0.55, yb - h * 0.12),
                       (x, yb - h * 0.16)], fill=(245, 250, 255, 235))


def round_tree(img, x, ground, h, r, leaf=(60, 160, 40), light=(170, 230, 80)):
    d = ImageDraw.Draw(img, "RGBA")
    glow(img, x + h * 0.15, ground, h * 0.45, h * 0.06, color=(20, 60, 20), alpha=0.5)
    d.polygon([(x - h * 0.06, ground), (x - h * 0.025, ground - h * 0.55),
               (x + h * 0.025, ground - h * 0.55), (x + h * 0.06, ground)], fill=(105, 72, 45, 255))
    cy = ground - h * 0.68
    blobs = [(x + r.gauss(0, h * 0.16), cy + r.gauss(0, h * 0.09), h * r.uniform(0.1, 0.17))
             for _ in range(26)]
    for shift, scale, c in [(0, 1, mix(leaf, (0, 0, 0), 0.35)), (0.15, 0.8, leaf),
                            (0.32, 0.45, light)]:
        for bx, by, br in blobs:
            bx, by, br = bx - br * shift, by - br * shift, br * scale
            d.ellipse((bx - br, by - br, bx + br, by + br), fill=c + (255,))


def meadow(W, H, r, sky="day", sun=(0.18, 0.12)):
    img = vgrad(W, H, SKIES[sky])
    light = black(W, H)
    if sun:
        glow(light, W * sun[0], H * sun[1], W * 0.35, color=(255, 250, 220), alpha=0.8, power=1.6)
    img = screen(img, light)
    draw_clouds(img, r, cloud_specs(W, H, r, 7, 0.08, 0.45, 0.12, 0.3))
    draw_hill(img, ridge(W, r, H * 0.62, H * 0.06), (175, 220, 130), (115, 180, 95))
    draw_hill(img, ridge(W, r, H * 0.73, H * 0.07), (160, 232, 70), (60, 160, 40), (220, 255, 150))
    f = ridge(W, r, H * 0.87, H * 0.06)
    draw_hill(img, f, (140, 222, 45), (30, 120, 30), (210, 255, 130))
    d = ImageDraw.Draw(img, "RGBA")
    for _ in range(int(W * 0.25)):
        x = r.uniform(0, W)
        y = r.uniform(f(x) + 8, H)
        rad = 1 + 4 * (y - H * 0.8) / (H * 0.2)
        c = r.choice([(255, 255, 255), (255, 240, 90), (255, 170, 210)])
        d.ellipse((x - rad, y - rad, x + rad, y + rad), fill=c + (230,))
    return img


# --------------------------------------------------------------------------------------------
# Pictures: 24 slots named after PROMPTS.md section 6, so a raw/pic-NN.png fits its name.
# --------------------------------------------------------------------------------------------

def scene(W, H, r, sky="day", clouds=7, sun=None, flare=False, burst=False, hills=0,
          water=None, aurora_=False, n_stars=0, bubbles=0, orbs=0, bokeh_=0,
          ribbons_=0, rainbow=False, pines=0, trees=0, nebula=False, droplets=0,
          snow_hills=False):
    img = vgrad(W, H, SKIES[sky])
    if n_stars:
        stars(img, r, n_stars, 0.7)
    light = black(W, H)
    if nebula:
        for _ in range(40):
            c = r.choice([(255, 60, 200), (60, 200, 255), (140, 70, 255), (60, 255, 200)])
            glow(light, r.gauss(W / 2, W * 0.25), r.gauss(H / 2, H * 0.2), W * r.uniform(0.08, 0.2),
                 color=c, alpha=0.25, power=1.6)
    if aurora_:
        light.alpha_composite(aurora(W, H, r))
    if sun:
        glow(light, W * sun[0], H * sun[1], W * 0.3, color=(255, 245, 215), alpha=0.85, power=1.4)
    if ribbons_:
        glow(light, W * 0.3, H * 0.4, W * 0.6, color=(0, 150, 200), alpha=0.5, power=1.2)
        ribbons(light, r, ribbons_)
    img = screen(img, light)
    if burst and sun:
        sunburst(img, W * sun[0], H * sun[1], rot=r.uniform(0, 1))
    if clouds:
        draw_clouds(img, r, cloud_specs(W, H, r, clouds, 0.06, 0.5, 0.1, 0.3),
                    opacity=0.9 if sky in ("day", "soft", "winter") else 0.55,
                    shade=(196, 212, 236) if sky in ("day", "soft", "winter") else (200, 150, 170))
    if rainbow:
        lay = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        d = ImageDraw.Draw(lay)
        cx, cy, R0 = W * 0.55, H * 0.95, H * 0.62
        bw = H * 0.018
        for i, c in enumerate([(255, 60, 60), (255, 150, 40), (255, 240, 60), (80, 220, 80),
                               (60, 160, 255), (90, 80, 220), (170, 80, 220)]):
            R = R0 - i * bw
            d.ellipse((cx - R, cy - R, cx + R, cy + R), outline=c + (120,), width=int(bw) + 1)
        lay = lay.filter(ImageFilter.GaussianBlur(bw * 0.4))
        lay.putalpha(ImageChops.multiply(lay.getchannel("A"),
                                         vmask(W, H, [(0, 255), (0.55, 200), (0.9, 0)])))
        img.alpha_composite(lay)
    horizon = H * water if water else H
    for k in range(hills):
        t = k / max(1, hills - 1)
        base = H * (0.6 + 0.27 * t) if not water else horizon - H * 0.01 * (hills - k)
        f = ridge(W, r, base, H * (0.05 + 0.03 * t))
        if snow_hills:
            draw_hill(img, f, mix((200, 220, 245), (250, 252, 255), t), (170, 200, 235))
        else:
            draw_hill(img, f, mix((175, 220, 130), (140, 225, 45), t),
                      mix((115, 180, 95), (30, 120, 30), t), (220, 255, 140) if t > 0 else None)
    if water:  # after the hills, so they stay on the far shore
        draw_water(img, r, horizon, SKIES["sea"] if sky != "sunset" else
                   [(0, (250, 160, 110)), (0.3, (120, 70, 110)), (1, (30, 30, 80))],
                   sun_x=W * sun[0] if sun else None)
    if pines:
        for k in range(pines):
            far = k < pines * 0.6
            x = r.uniform(0, W)
            g = H * (0.68 if far else r.uniform(0.82, 0.98))
            pine(img, x, g, H * (r.uniform(0.12, 0.2) if far else r.uniform(0.35, 0.6)),
                 (90, 130, 140) if far else (25, 80, 55))
    for _ in range(trees):
        round_tree(img, W * r.uniform(0.3, 0.7), H * 0.8, H * 0.6, r)
    if bubbles or orbs or bokeh_ or droplets:
        light = black(W, H)
        if bokeh_:
            bokeh(light, r, bokeh_, H * 0.02, H * 0.1,
                  [(200, 255, 220), (150, 220, 255), (255, 250, 180)])
        img = screen(img, light)
        for _ in range(bubbles):
            b = bubble(H * r.uniform(0.03, 0.14))
            comp(img, b, r.uniform(-0.05, 1) * W, r.uniform(0.05, 0.8) * H)
        for _ in range(droplets):
            rad = H * r.uniform(0.01, 0.045)
            x, y = r.uniform(0, W), r.uniform(0, H)
            glow(img, x + rad * 0.3, y + rad * 0.4, rad * 1.2, color=(10, 40, 10), alpha=0.5)
            comp(img, orb(rad, (210, 255, 160), (80, 150, 50)), x - rad, y - rad)
        for _ in range(orbs):
            c = r.choice([((120, 220, 255), (0, 70, 170)), ((170, 255, 120), (20, 120, 40)),
                          ((255, 200, 120), (170, 70, 20)), ((230, 160, 255), (90, 30, 150))])
            rad = H * r.uniform(0.06, 0.2)
            comp(img, orb(rad, *c), r.uniform(0.05, 0.85) * W, r.uniform(0.1, 0.7) * H)
    if flare and sun:
        light = black(W, H)
        lens_flare(light, W * sun[0], H * sun[1])
        img = screen(img, light)
    return img


PICTURES = [
    # slot, file name, title, subject (for the description), size, scene arguments
    (1, "dewdrops-on-a-leaf.jpg", "Dewdrops on a leaf", "dewdrops on a very green leaf",
     (1920, 1080), dict(sky="leaf", clouds=0, sun=(0.8, 0.15), bokeh_=40, droplets=24)),
    (2, "goldfish-parade.jpg", "Goldfish parade", "a goldfish parade in clear water",
     (1920, 1080), dict(sky="sea", clouds=0, sun=(0.5, -0.1), bubbles=22, bokeh_=30)),
    (3, "sunset-leap.jpg", "Sunset leap", "a leap into the sunset",
     (1920, 1080), dict(sky="sunset", clouds=5, sun=(0.5, 0.58), water=0.62, flare=True)),
    (4, "bubbles-over-the-meadow.gif", "Bubbles over the meadow",
     "soap bubbles floating over the meadow", (800, 450), None),
    (5, "the-tree-on-the-hill.png", "The tree on the hill", "a lone tree on a grassy hill",
     (1920, 1080), dict(sky="day", sun=(0.8, 0.15), flare=True, hills=2, trees=1)),
    (6, "aurora-at-the-lake.jpg", "Aurora at the lake", "an aurora over a snowy mountain lake",
     (1920, 1080), dict(sky="night", clouds=0, aurora_=True, n_stars=600, water=0.68,
                        hills=2, snow_hills=True)),
    (7, "beach-in-a-marble.png", "Beach in a marble", "a glass marble holding a sunny beach",
     (1200, 1200), dict(sky="day", sun=(0.25, 0.2), water=0.6, orbs=1, bubbles=6)),
    (8, "balloon-day.jpg", "Balloon day", "a hot air balloon among cotton clouds",
     (1920, 1080), dict(sky="day", clouds=12, sun=(0.15, 0.1), orbs=2, flare=True)),
    (9, "rainforest-falls.webp", "Rainforest falls", "a waterfall deep in the rainforest",
     (1920, 1080), dict(sky="leaf", clouds=0, sun=(0.5, 0.0), bokeh_=60, droplets=10,
                        trees=3)),
    (10, "lighthouse-point.jpg", "Lighthouse Point", "the lighthouse on the point",
     (1920, 1080), dict(sky="day", clouds=9, sun=(0.75, 0.2), water=0.6)),
    (11, "tulip-rows.jpg", "Tulip rows", "rows and rows of tulips",
     (1920, 1080), dict(sky="day", clouds=8, sun=(0.2, 0.15), hills=4)),
    (12, "glass-towers-at-dusk.jpg", "Glass towers at dusk", "the glass towers at dusk",
     (1920, 1080), dict(sky="dusk", clouds=5, sun=(0.7, 0.72), water=0.75, bokeh_=50)),
    (13, "koi-pond.png", "Koi pond", "the koi pond from above",
     (1200, 1200), dict(sky="sea", clouds=0, bokeh_=40, droplets=14, bubbles=8)),
    (14, "calm-bay-sailing.jpg", "Calm bay sailing", "a sailboat on a calm blue bay",
     (1920, 1080), dict(sky="day", clouds=7, sun=(0.3, 0.2), water=0.58)),
    (15, "aero-ribbons.jpg", "Aero ribbons", "flowing aqua and green light ribbons",
     (1920, 1080), dict(sky="aero", clouds=0, ribbons_=5, bokeh_=35, orbs=1)),
    (16, "sunflower-hello.jpg", "Sunflower hello", "a sunflower saying hello to the sky",
     (1920, 1080), dict(sky="day", sun=(0.2, 0.18), burst=True, flare=True, hills=3)),
    (17, "blue-wings.jpg", "Blue wings", "a butterfly with very blue wings",
     (1920, 1080), dict(sky="soft", clouds=4, bokeh_=70, bubbles=5)),
    (18, "snowy-pines.bmp", "Snowy pines", "a snowy pine forest under a clear sky",
     (1920, 1080), dict(sky="winter", clouds=3, sun=(0.7, 0.18), burst=True, hills=2,
                        snow_hills=True, pines=26)),
    (19, "jellyfish-glow.jpg", "Jellyfish glow", "a jellyfish glowing in deep water",
     (1080, 1920), dict(sky="deep", clouds=0, sun=(0.5, -0.05), bokeh_=80, bubbles=10)),
    (20, "rainbow-after-rain.jpg", "Rainbow after rain", "a rainbow over the hills after rain",
     (1920, 1080), dict(sky="day", clouds=9, sun=(0.12, 0.2), rainbow=True, hills=4)),
    (21, "red-car-by-the-sea.jpg", "Red car by the sea", "the red car parked by the sea",
     (1920, 1080), dict(sky="day", clouds=8, sun=(0.8, 0.15), water=0.55, flare=True)),
    (22, "treehouse-afternoon.png", "Treehouse afternoon", "the treehouse on a long afternoon",
     (1920, 1080), dict(sky="sunset", clouds=6, sun=(0.85, 0.5), hills=3, trees=2)),
    (23, "space-marbles.jpg", "Space marbles", "planets and a glowing nebula",
     (1920, 1080), dict(sky="deep", clouds=0, nebula=True, n_stars=1500, orbs=3)),
    (24, "paper-plane-in-the-clouds.gif", "Paper plane in the clouds",
     "a paper airplane flying through the clouds", (480, 270), None),
]

EXIF_NOTES = {
    10: dict(make="Lumina Optics", model="Lumina S70 Zoom", taken="2007:06:16 17:42:08",
             latitude=43.6231, longitude=-70.2079),
    14: dict(make="Corvo", model="Corvo DX-7", taken="2007:08:04 11:15:31",
             latitude=37.8590, longitude=-122.4785),
}


def raw_picture(name, size):
    p = RAW / name
    if p.exists():
        return ImageOps.fit(Image.open(p).convert("RGBA"), size, R_.LANCZOS)
    return None


def make_exif(note):
    ex = Image.Exif()
    ex[Base.Make] = note["make"]
    ex[Base.Model] = note["model"]
    ex[Base.DateTime] = note["taken"]
    ex[Base.Software] = "Cloud Nine Photo Shoebox 1.2"
    sub = ex.get_ifd(IFD.Exif)
    sub[Base.DateTimeOriginal] = note["taken"]
    sub[Base.DateTimeDigitized] = note["taken"]
    gps = ex.get_ifd(IFD.GPSInfo)

    def dms(v):
        v = abs(v)
        d = int(v)
        m = int((v - d) * 60)
        return (float(d), float(m), round(((v - d) * 60 - m) * 60, 2))
    gps[GPS.GPSVersionID] = b"\x02\x02\x00\x00"
    gps[GPS.GPSLatitudeRef] = "N" if note["latitude"] >= 0 else "S"
    gps[GPS.GPSLatitude] = dms(note["latitude"])
    gps[GPS.GPSLongitudeRef] = "E" if note["longitude"] >= 0 else "W"
    gps[GPS.GPSLongitude] = dms(note["longitude"])
    return ex


def paper_plane(w):
    h = int(w * 0.6)
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    nose, top, fold, bot, keel = (w, h * 0.35), (0, 0), (w * 0.3, h * 0.45), (w * 0.05, h * 0.8), (w * 0.28, h * 0.62)
    d.polygon([nose, top, fold], fill=(255, 255, 255, 255))
    d.polygon([nose, fold, keel, bot], fill=(205, 222, 245, 255))
    d.polygon([nose, keel, (w * 0.32, h * 0.75)], fill=(170, 195, 230, 255))
    return im


def make_gif(slot, name, size, r):
    W, H = size
    bg = raw_picture(f"pic-{slot:02d}.png", size)
    source = "raw" if bg is not None else "drawn"
    frames = []
    if slot == 4:
        if bg is None:
            bg = meadow(W, H, r)
        N = 30
        bubs = [(r.uniform(0, W), r.uniform(0, 1), H * r.uniform(0.03, 0.09), r.choice([1, 1, 2]),
                 r.uniform(0, 6.3)) for _ in range(16)]
        sprites = {i: bubble(b[2]) for i, b in enumerate(bubs)}
        for f in range(N):
            fr = bg.copy()
            for i, (x0, y0, rad, k, ph) in enumerate(bubs):
                span = H + 2 * rad
                y = H + rad - ((y0 + k * f / N) % 1) * span
                x = x0 + W * 0.02 * math.sin(2 * math.pi * f / N + ph)
                comp(fr, sprites[i], x - rad, y - rad)
            frames.append(fr)
        delay = 90
    else:
        if bg is None:
            bg = scene(W, H, r, sky="day", clouds=0, sun=(0.85, 0.15))
        N = 48
        far = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        draw_clouds(far, r, cloud_specs(W, H, r, 4, 0.1, 0.5, 0.12, 0.2, period=W // 2),
                    period=W // 2, opacity=0.7, scale=2)
        near = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        draw_clouds(near, r, cloud_specs(W, H, r, 4, 0.4, 0.95, 0.25, 0.45, period=W),
                    period=W, scale=2)
        plane = paper_plane(int(W * 0.18))
        for f in range(N):
            fr = bg.copy()
            fr.alpha_composite(ImageChops.offset(far, -int(f * (W // 2) / N), 0))
            bob = H * 0.03 * math.sin(2 * math.pi * f / N)
            d = ImageDraw.Draw(fr, "RGBA")
            for k in range(6):
                x = W * 0.38 - k * W * 0.06 - (f * 3 % int(W * 0.06))
                y = H * 0.48 + bob + k * 2
                d.line((x, y, x - W * 0.025, y + 1), fill=(255, 255, 255, 170), width=2)
            comp(fr, plane, W * 0.38, H * 0.33 + bob)
            fr.alpha_composite(ImageChops.offset(near, -int(f * W / N), 0))
            frames.append(fr)
        delay = 70
    rgb = [f.convert("RGB") for f in frames]
    strip = Image.new("RGB", (W, H * 4))
    for i in range(4):
        strip.paste(rgb[i * len(rgb) // 4], (0, H * i))
    pal = strip.quantize(colors=255, method=Image.Quantize.MEDIANCUT)
    q = [f.quantize(palette=pal, dither=Image.Dither.NONE) for f in rgb]
    path = OUT / "pictures" / name
    q[0].save(path, save_all=True, append_images=q[1:], duration=delay, loop=0, disposal=1)
    return source


def make_picture(slot):
    slot, name, title, subject, size, args = PICTURES[slot - 1]
    r = rng_for("picture", slot)
    path = OUT / "pictures" / name
    entry = dict(path=f"pictures/{name}", kind="picture", title=title,
                 description=describe(rng_for("pdesc", slot), subject),
                 width=size[0], height=size[1])
    if name.endswith(".gif"):
        entry["source"] = make_gif(slot, name, size, r)
        entry["animated"] = True
        return [entry]
    img = raw_picture(f"pic-{slot:02d}.png", size)
    entry["source"] = "drawn" if img is None else "raw"
    if img is None:
        img = scene(size[0], size[1], r, **args)
    img = img.convert("RGB")
    ext = path.suffix
    if ext == ".jpg":
        kw = dict(quality=90, optimize=True)
        if slot in EXIF_NOTES:
            kw["exif"] = make_exif(EXIF_NOTES[slot])
            entry["camera"] = EXIF_NOTES[slot]
        img.save(path, "JPEG", **kw)
    elif ext == ".png":
        img.save(path, "PNG")
    elif ext == ".webp":
        img.save(path, "WEBP", quality=88, method=6)
    elif ext == ".bmp":
        img.save(path, "BMP")
    return [entry]


# --------------------------------------------------------------------------------------------
# Avatars
# --------------------------------------------------------------------------------------------

SKIN = [(255, 222, 196), (241, 194, 160), (205, 150, 110), (150, 100, 70), (110, 72, 50)]
# (body color, ears, extras...)  Animals follow PROMPTS.md section 5's order.
AVATARS = [
    ((245, 140, 50), "pointy", "snout headphones"), ((150, 105, 70), "tufts", "bigeyes beak"),
    (SKIN[0], None, "hair:curly:200,80,40 scarf:60,170,70"), ((40, 50, 80), None, "face beak beanie:220,50,50"),
    (SKIN[1], None, "beard bucket"), ((150, 155, 170), "pointy", "whiskers bowtie"),
    (SKIN[0], None, "freckles beanie:60,120,220"), ((250, 250, 250), "bear", "patches"),
    (SKIN[3], None, "hair:short:200,205,215 earrings"), ((140, 140, 150), "pointy", "mask goggles"),
    (SKIN[2], None, "cap:220,60,60 braces"), ((230, 175, 80), "floppy", "snout scarf:220,40,40"),
    (SKIN[1], None, "hair:long:30,30,35 scarf:250,210,40"), ((110, 200, 80), "frog", "wide straw"),
    (SKIN[0], None, "mustache bowler"), ((200, 160, 110), "spikes", "snout"),
    (SKIN[1], None, "hair:bun:200,200,205 glasses scarf:240,150,190"), ((190, 200, 215), None, "screen antenna"),
    (SKIN[2], None, "hair:pigtails:110,70,40"), ((160, 165, 175), "koala", "bignose"),
    (SKIN[4], None, "hair:dreads:40,30,25 scarf:70,170,80"), ((220, 50, 50), None, "beak pirate"),
    (SKIN[2], None, "helmet"), ((250, 230, 240), "long", "sunglasses"),
    (SKIN[0], None, "chef"), ((190, 160, 120), None, "face sleepy"),
    (SKIN[1], None, "hair:mohawk:50,120,255 earrings"), ((90, 170, 90), None, "spots"),
    (SKIN[0], None, "beard wizard"), ((252, 252, 255), None, "carrot scarf:220,40,40 tophat"),
]


def parse_col(s):
    return tuple(int(v) for v in s.split(","))


def draw_avatar(n, r):
    S = 1024
    hue_tops = [(40, 120, 220), (60, 170, 220), (120, 120, 230), (40, 170, 170), (90, 150, 240)]
    img = vgrad(S, S, [(0, hue_tops[n % len(hue_tops)]), (1, (215, 240, 255))])
    draw_clouds(img, r, [(S * 0.25, S * 0.86, S * 0.6, S * 0.2), (S * 0.8, S * 0.9, S * 0.55, S * 0.2)],
                opacity=0.85)
    light = black(S, S)
    bokeh(light, r, 12, S * 0.02, S * 0.06, [(255, 255, 255), (200, 255, 230)], alpha=0.4)
    img = screen(img, light)
    body, ears, extras = AVATARS[n - 1]
    ex = dict((e.split(":", 1) + [""])[:2] for e in extras.split())
    dark = mix(body, (0, 0, 0), 0.3)
    cx, cy, R = S * 0.5, S * 0.56, S * 0.3
    d = ImageDraw.Draw(img, "RGBA")

    def ell(x, y, rx, ry, col, **kw):
        d.ellipse((x - rx, y - ry, x + rx, y + ry), fill=col, **kw)
    inner = (255, 190, 200)
    if ears in ("pointy", "tufts"):
        for sx in (-1, 1):
            k = 0.6 if ears == "tufts" else 1
            d.polygon([(cx + sx * R * 0.35, cy - R * 0.7), (cx + sx * R * 0.85, cy - R * (0.8 + 0.5 * k)),
                       (cx + sx * R * 0.85, cy - R * 0.25)], fill=dark)
            d.polygon([(cx + sx * R * 0.5, cy - R * 0.62), (cx + sx * R * 0.8, cy - R * (0.8 + 0.4 * k)),
                       (cx + sx * R * 0.78, cy - R * 0.4)], fill=inner)
    elif ears in ("bear", "koala"):
        k = 1.5 if ears == "koala" else 1
        for sx in (-1, 1):
            col = (30, 30, 35) if "patches" in ex else dark
            ell(cx + sx * R * 0.78, cy - R * 0.72, R * 0.3 * k, R * 0.3 * k, col)
            ell(cx + sx * R * 0.78, cy - R * 0.72, R * 0.16 * k, R * 0.16 * k, (235, 225, 230))
    elif ears == "long":
        for sx in (-1, 1):
            ell(cx + sx * R * 0.38, cy - R * 1.25, R * 0.2, R * 0.6, body)
            ell(cx + sx * R * 0.38, cy - R * 1.22, R * 0.1, R * 0.45, inner)
    elif ears == "floppy":
        for sx in (-1, 1):
            ell(cx + sx * R * 0.92, cy - R * 0.05, R * 0.25, R * 0.55, dark)
    elif ears == "spikes":
        for i in range(15):
            a = math.pi * (1.05 + 0.9 * i / 14)
            d.polygon([(cx + R * 0.8 * math.cos(a - 0.2), cy + R * 0.8 * math.sin(a - 0.2)),
                       (cx + R * 1.3 * math.cos(a), cy + R * 1.3 * math.sin(a)),
                       (cx + R * 0.8 * math.cos(a + 0.2), cy + R * 0.8 * math.sin(a + 0.2))],
                      fill=(110, 80, 60))
    elif ears == "frog":
        for sx in (-1, 1):
            ell(cx + sx * R * 0.45, cy - R * 0.8, R * 0.3, R * 0.3, body)
    hair = ex.get("hair")
    if hair:
        style, col = hair.split(":", 1)
        hc = parse_col(col)
        if style == "long":
            d.rounded_rectangle((cx - R * 1.1, cy - R * 0.6, cx + R * 1.1, cy + R * 0.95), R * 0.4, fill=hc)
        if style == "pigtails":
            for sx in (-1, 1):
                ell(cx + sx * R * 1.1, cy + R * 0.1, R * 0.25, R * 0.4, hc)
        if style == "dreads":
            for i in range(14):
                x = cx - R * 1.0 + R * 2.0 * i / 13
                d.line((x, cy - R * 0.5, x + r.uniform(-10, 10), cy + R * 0.85), fill=hc, width=int(R * 0.12))
        if style == "bun":
            ell(cx, cy - R * 1.1, R * 0.3, R * 0.25, hc)
    # glossy body
    comp(img, orb(R, mix(body, (255, 255, 255), 0.25), dark), cx - R, cy - R)
    for sx in (-1, 1):
        glow(img, cx + sx * R * 0.55, cy + R * 0.25, R * 0.16, R * 0.1, color=(255, 120, 140), alpha=0.6)
    d = ImageDraw.Draw(img, "RGBA")
    ey, ex_ = cy - R * 0.05, R * 0.34
    if "face" in ex:
        ell(cx, cy + R * 0.15, R * 0.7, R * 0.62, (250, 245, 235))
    if "patches" in ex:
        for sx in (-1, 1):
            ell(cx + sx * ex_, ey, R * 0.2, R * 0.26, (30, 30, 35))
    if "mask" in ex:
        ell(cx, ey, R * 0.75, R * 0.2, (50, 50, 60))
    if "snout" in ex or "bignose" in ex:
        ell(cx, cy + R * 0.32, R * 0.34, R * 0.24, (250, 235, 215))
        ell(cx, cy + R * 0.22, R * (0.16 if "bignose" in ex else 0.09), R * 0.08, (40, 30, 30))
    eye_y = cy - R * 0.85 if ears == "frog" else ey
    if "screen" in ex:
        d.rounded_rectangle((cx - R * 0.7, cy - R * 0.4, cx + R * 0.7, cy + R * 0.5), R * 0.2,
                            fill=(20, 40, 60))
        for sx in (-1, 1):
            d.rounded_rectangle((cx + sx * ex_ - R * 0.1, ey - R * 0.12, cx + sx * ex_ + R * 0.1, ey + R * 0.12),
                                R * 0.05, fill=(90, 240, 255))
    elif "sleepy" in ex:
        for sx in (-1, 1):
            ell(cx + sx * ex_, ey, R * 0.2, R * 0.14, (110, 80, 55))
            d.arc((cx + sx * ex_ - R * 0.1, ey - R * 0.08, cx + sx * ex_ + R * 0.1, ey + R * 0.08),
                  200, 340, fill=(20, 20, 25), width=int(R * 0.035))
    elif "sunglasses" in ex:
        for sx in (-1, 1):
            d.rounded_rectangle((cx + sx * ex_ - R * 0.22, ey - R * 0.14, cx + sx * ex_ + R * 0.22,
                                 ey + R * 0.16), R * 0.08, fill=(20, 25, 40))
            ell(cx + sx * ex_ - R * 0.08, ey - R * 0.04, R * 0.06, R * 0.03, (255, 255, 255, 180))
        d.line((cx - R * 0.12, ey - R * 0.05, cx + R * 0.12, ey - R * 0.05), fill=(20, 25, 40), width=int(R * 0.04))
    else:
        big = "bigeyes" in ex or ears == "frog"
        for sx in (-1, 1):
            x = cx + sx * (ex_ if ears != "frog" else R * 0.45)
            if big:
                ell(x, eye_y, R * 0.2, R * 0.2, (255, 255, 255))
                ell(x, eye_y, R * 0.11, R * 0.11, (20, 20, 25))
            else:
                ell(x, eye_y, R * 0.075, R * 0.105, (20, 20, 25))
            ell(x - R * 0.03, eye_y - R * 0.04, R * 0.03, R * 0.03, (255, 255, 255))
    if "glasses" in ex or "goggles" in ex:
        col, gy = ((160, 110, 60), cy - R * 0.6) if "goggles" in ex else ((60, 60, 70), ey)
        for sx in (-1, 1):
            d.ellipse((cx + sx * ex_ - R * 0.2, gy - R * 0.2, cx + sx * ex_ + R * 0.2, gy + R * 0.2),
                      outline=col, width=int(R * 0.05), fill=(200, 230, 255, 60))
        d.line((cx - R * 0.14, gy, cx + R * 0.14, gy), fill=col, width=int(R * 0.04))
    if "freckles" in ex:
        for sx in (-1, 1):
            for k in range(4):
                ell(cx + sx * R * (0.45 + 0.07 * (k % 2)), cy + R * (0.15 + 0.05 * k), 5, 5, (190, 120, 90))
    if "whiskers" in ex:
        for sx in (-1, 1):
            for k in (-1, 0, 1):
                d.line((cx + sx * R * 0.25, cy + R * 0.25, cx + sx * R * 0.75, cy + R * (0.2 + 0.1 * k)),
                       fill=(60, 60, 70), width=4)
    my = cy + R * 0.38
    if "beak" in ex:
        d.polygon([(cx - R * 0.14, my - R * 0.2), (cx + R * 0.14, my - R * 0.2), (cx, my + R * 0.05)],
                  fill=(255, 175, 40))
    elif "carrot" in ex:
        d.polygon([(cx, cy + R * 0.05), (cx, cy + R * 0.25), (cx + R * 0.5, cy + R * 0.2)], fill=(255, 130, 30))
        for k in range(5):
            ell(cx - R * 0.3 + R * 0.15 * k, my + R * 0.05 * math.sin(k / 4 * math.pi), 8, 8, (30, 30, 35))
    else:
        w = 0.4 if "wide" in ex else 0.22
        col = (150, 240, 255) if "screen" in ex else (60, 25, 30)
        d.arc((cx - R * w, my - R * 0.25, cx + R * w, my + R * 0.1), 20, 160, fill=col, width=int(R * 0.05))
        if "braces" in ex:
            d.line((cx - R * 0.12, my + R * 0.06, cx + R * 0.12, my + R * 0.06), fill=(190, 195, 210), width=6)
    if "beard" in ex:
        for k in range(9):
            a = math.pi * (0.1 + 0.8 * k / 8)
            ell(cx + R * 0.6 * math.cos(a), cy + R * 0.5 + R * 0.3 * math.sin(a), R * 0.22, R * 0.2, (245, 245, 250))
    if "mustache" in ex:
        for sx in (-1, 1):
            d.arc((cx + sx * R * 0.14 - R * 0.16, my - R * 0.32, cx + sx * R * 0.14 + R * 0.16, my - R * 0.05),
                  0, 180, fill=(70, 45, 30), width=int(R * 0.07))
    if "spots" in ex:
        for a in range(6):
            ang = math.pi * (1.15 + 0.7 * a / 5)
            ell(cx + R * 0.75 * math.cos(ang), cy + R * 0.75 * math.sin(ang), R * 0.12, R * 0.1, (60, 130, 60))
    if hair:
        style, col = hair.split(":", 1)
        hc = parse_col(col)
        if style == "curly":
            for k in range(16):
                a = math.pi * (1.0 + k / 15)
                ell(cx + R * 0.9 * math.cos(a), cy + R * 0.85 * math.sin(a), R * 0.24, R * 0.24, hc)
        elif style in ("short", "long", "pigtails", "dreads", "bun"):
            d.chord((cx - R * 1.02, cy - R * 1.05, cx + R * 1.02, cy + R * 0.2), 180, 360, fill=hc)
        elif style == "mohawk":
            for k in range(6):
                x = cx - R * 0.18 + R * 0.07 * k
                d.polygon([(x - R * 0.12, cy - R * 0.9), (x + R * 0.02, cy - R * (1.45 + 0.1 * (k % 2))),
                           (x + R * 0.12, cy - R * 0.9)], fill=hc)
    if "earrings" in ex:
        for sx in (-1, 1):
            ell(cx + sx * R * 0.98, cy + R * 0.3, R * 0.07, R * 0.07, (255, 205, 60))
    if "headphones" in ex:
        d.arc((cx - R * 1.05, cy - R * 1.1, cx + R * 1.05, cy + R * 0.9), 190, 350, fill=(40, 40, 50), width=int(R * 0.1))
        for sx in (-1, 1):
            d.rounded_rectangle((cx + sx * R * 1.0 - R * 0.14, cy - R * 0.3, cx + sx * R * 1.0 + R * 0.14, cy + R * 0.2),
                                R * 0.08, fill=(60, 170, 255))
    hat_y = cy - R * 0.72
    if "beanie" in ex:
        hc = parse_col(ex["beanie"])
        d.chord((cx - R * 0.95, hat_y - R * 0.55, cx + R * 0.95, hat_y + R * 0.5), 180, 360, fill=hc)
        d.rounded_rectangle((cx - R * 0.95, hat_y - R * 0.05, cx + R * 0.95, hat_y + R * 0.12), R * 0.06,
                            fill=mix(hc, (0, 0, 0), 0.2))
        ell(cx, hat_y - R * 0.6, R * 0.14, R * 0.14, (255, 255, 255))
    if "cap" in ex:
        hc = parse_col(ex["cap"])
        d.chord((cx - R * 0.9, hat_y - R * 0.5, cx + R * 0.9, hat_y + R * 0.45), 180, 360, fill=hc)
        d.ellipse((cx - R * 0.2, hat_y - R * 0.08, cx + R * 1.2, hat_y + R * 0.12), fill=mix(hc, (0, 0, 0), 0.25))
    if "bucket" in ex or "straw" in ex:
        hc = (215, 195, 140) if "bucket" in ex else (240, 215, 120)
        ell(cx, hat_y, R * 1.15, R * 0.18, mix(hc, (0, 0, 0), 0.15))
        d.chord((cx - R * 0.65, hat_y - R * 0.5, cx + R * 0.65, hat_y + R * 0.3), 180, 360, fill=hc)
    if "bowler" in ex or "tophat" in ex:
        ell(cx, hat_y + R * 0.02, R * 0.95, R * 0.13, (25, 25, 30))
        if "tophat" in ex:
            d.rectangle((cx - R * 0.5, hat_y - R * 0.75, cx + R * 0.5, hat_y), fill=(25, 25, 30))
            d.rectangle((cx - R * 0.5, hat_y - R * 0.18, cx + R * 0.5, hat_y - R * 0.06), fill=(200, 40, 40))
        else:
            d.chord((cx - R * 0.6, hat_y - R * 0.6, cx + R * 0.6, hat_y + R * 0.3), 180, 360, fill=(25, 25, 30))
    if "pirate" in ex:
        d.polygon([(cx - R * 1.0, hat_y), (cx, hat_y - R * 0.75), (cx + R * 1.0, hat_y)], fill=(25, 25, 30))
        ell(cx, hat_y - R * 0.3, R * 0.1, R * 0.1, (255, 255, 255))
    if "chef" in ex:
        for k in range(3):
            ell(cx - R * 0.4 + R * 0.4 * k, hat_y - R * 0.55, R * 0.35, R * 0.35, (252, 252, 255))
        d.rectangle((cx - R * 0.6, hat_y - R * 0.5, cx + R * 0.6, hat_y + R * 0.05), fill=(252, 252, 255))
    if "wizard" in ex:
        d.polygon([(cx - R * 0.9, hat_y + R * 0.05), (cx + R * 0.15, hat_y - R * 1.25), (cx + R * 0.9, hat_y + R * 0.05)],
                  fill=(50, 70, 190))
        for k in range(4):
            ell(cx - R * 0.3 + R * 0.25 * k, hat_y - R * (0.15 + 0.2 * (k % 2)), 9, 9, (255, 230, 80))
    if "antenna" in ex:
        d.line((cx, cy - R, cx, cy - R * 1.35), fill=(150, 160, 175), width=10)
        ell(cx, cy - R * 1.38, R * 0.08, R * 0.08, (255, 80, 80))
    if "bowtie" in ex or "scarf" in ex:
        if "scarf" in ex:
            sc = parse_col(ex["scarf"])
            d.rounded_rectangle((cx - R * 0.85, cy + R * 0.82, cx + R * 0.85, cy + R * 1.05), R * 0.1, fill=sc)
            d.rounded_rectangle((cx + R * 0.3, cy + R * 0.9, cx + R * 0.55, cy + R * 1.4), R * 0.08, fill=mix(sc, (0, 0, 0), 0.15))
        else:
            d.polygon([(cx, cy + R * 0.95), (cx - R * 0.3, cy + R * 0.8), (cx - R * 0.3, cy + R * 1.1)], fill=(220, 40, 60))
            d.polygon([(cx, cy + R * 0.95), (cx + R * 0.3, cy + R * 0.8), (cx + R * 0.3, cy + R * 1.1)], fill=(220, 40, 60))
    if "helmet" in ex:
        comp(img, bubble(R * 1.3), cx - R * 1.3, cy - R * 1.3)
        d = ImageDraw.Draw(img, "RGBA")
        d.rounded_rectangle((cx - R * 0.9, cy + R * 1.05, cx + R * 0.9, cy + R * 1.35), R * 0.1, fill=(240, 240, 248))
    return img.resize((512, 512), R_.LANCZOS)


def make_avatars(nums):
    out = []
    for n in nums:
        name = f"avatar-{n:02d}.png"
        raw = raw_picture(f"avatar-{n:02d}.png", (512, 512))
        img = raw if raw is not None else draw_avatar(n, rng_for("avatar", n))
        img.convert("RGB").save(OUT / "avatars" / name, "PNG")
        r = rng_for("adesc", n)
        out.append(dict(path=f"avatars/{name}", kind="avatar", title=f"Member picture {n}",
                        description=r.choice(["My face on a good cloud day.", "This is me, more or less.",
                                              "Me, after a long nap in the meadow.",
                                              "The most flattering bubble I could find."]) + " " + sentence(r),
                        width=512, height=512, number=n, source="drawn" if raw is None else "raw"))
    return out


# --------------------------------------------------------------------------------------------
# Music
# --------------------------------------------------------------------------------------------

SONGS = [
    dict(n=1, band="Aqua Lagoon", album="Glass Horizon", title="Postcard From the Shallows", track=3,
         fmt="mp3", bpm=92, key=62, prog=[0, 4, 5, 3], sev=False, lead="pluck", pad="pad", bass="bass",
         arp=None, drums="pop", line="half", target=72, cover=dict(sky="day", water=0.6, sun=(0.3, 0.3), bubbles=5)),
    dict(n=2, band="The Cumulus Club", album="Sky High", title="Up Where the Kites Nap", track=1,
         fmt="mp3", bpm=120, key=67, prog=[0, 5, 3, 4], sev=False, lead="chip", pad="saw_pad", bass="bass_sq",
         arp="arp", drums="four", line="eighths", target=64, cover=dict(sky="day", clouds=9, sun=(0.5, 0.4), burst=True)),
    dict(n=3, band="Bubbleworks", album="Fizz", title="Soda Pop Satellite", track=5,
         fmt="ogg", bpm=132, key=69, prog=[5, 3, 0, 4], sev=False, lead="chip_tri", pad="pad", bass="bass_sq",
         arp="arp", drums="four", line="octaves", target=58, cover=dict(sky="aero", clouds=0, bubbles=18)),
    dict(n=4, band="Neon Meadow", album="Daydream Static", title="Field Trip to Nowhere", track=2,
         fmt="flac", bpm=82, key=65, prog=[1, 4, 0, 5], sev=True, lead="bell", pad="pad", bass="bass",
         arp=None, drums="lofi", line="walk", target=80, cover=dict(sky="dusk", hills=3, sun=(0.7, 0.5), flare=True)),
    dict(n=5, band="Polar Pixel", album="Snow Mode", title="Mittens at Midnight", track=7,
         fmt="ogg", bpm=104, key=60, prog=[0, 3, 5, 4], sev=False, lead="bell", pad="saw_pad", bass="bass",
         arp="arp", drums="pop", line="half", target=66, cover=dict(sky="night", clouds=0, n_stars=300, aurora_=True,
                                                                    hills=2, snow_hills=True, pines=10)),
    dict(n=6, band="Dial-Up Dreams", album="56K", title="Handshake Song", track=4,
         fmt="mp3", bpm=112, key=70, prog=[0, 4, 5, 3], sev=False, lead="chip", pad="pad", bass="bass_sq",
         arp="arp", drums="chip", line="eighths", target=70, cover=dict(sky="aero", clouds=0, ribbons_=4, orbs=2)),
    dict(n=7, band="Lakeside Radio", album="Ripples", title="Skipping Stones on Sunday", track=6,
         fmt="opus", bpm=88, key=63, prog=[3, 4, 2, 5], sev=True, lead="pluck", pad="pad", bass="bass",
         arp=None, drums="lofi", line="walk", target=76, cover=dict(sky="sunset", water=0.6, sun=(0.5, 0.55))),
    dict(n=8, band="Silver Lining", album="After the Rain", title="Puddles Full of Sky", track=1,
         fmt="wav", bpm=76, key=60, prog=[0, 5, 3, 4], sev=True, lead="bell", pad="pad", bass="bass",
         arp=None, drums="half", line="whole", target=50, cover=dict(sky="day", rainbow=True, hills=3, clouds=6)),
]

INSTR = {
    # waves: (type, frequency multiple); decay instruments ring through to the next note.
    "pluck": dict(waves=[("pluck", 1)], att=.002, decay=True, max_ring=1.6, fx=[], gain=0),
    "bell": dict(waves=[("sine", 1), ("sine", 2.0)], att=.003, decay=True, max_ring=1.8, fx=[], gain=-1),
    "chip": dict(waves=[("square", 1)], att=.004, rel=.04, gate=.85, fx=["lowpass", "3000"], gain=-8),
    "chip_tri": dict(waves=[("triangle", 1)], att=.004, rel=.05, gate=.9, fx=[], gain=-1),
    "arp": dict(waves=[("square", 1)], att=.002, decay=True, max_ring=.22, fx=["lowpass", "2200"], gain=-10),
    "pad": dict(waves=[("sine", 1), ("triangle", 1.004)], att=.25, rel=.5, gate=1.0,
                fx=["lowpass", "2000", "tremolo", "4.5", "12"], gain=-3),
    "saw_pad": dict(waves=[("sawtooth", 1), ("sawtooth", 1.006)], att=.3, rel=.5, gate=1.0,
                    fx=["lowpass", "1000"], gain=-6),
    "bass": dict(waves=[("triangle", 1), ("sine", 1)], att=.005, rel=.06, gate=.9, fx=["lowpass", "900"], gain=0),
    "bass_sq": dict(waves=[("square", 1)], att=.004, rel=.05, gate=.8, fx=["lowpass", "700"], gain=-7),
    "kick": dict(fixed=["synth", "{n}s", "sine", "150:40"], natural=.3, fx=[], gain=0),
    "snare": dict(fixed=["synth", "{n}s", "whitenoise", "sine", "190"], natural=.16,
                  fx=["highpass", "900", "lowpass", "7000"], gain=-3),
    "hat": dict(fixed=["synth", "{n}s", "whitenoise"], natural=.05, fx=["highpass", "7500"], gain=-8),
}
SCALE = [0, 2, 4, 5, 7, 9, 11]
DRUMS = {
    "pop": dict(kick=[0, 8, 10], snare=[4, 12], hat=[0, 2, 4, 6, 8, 10, 12, 14]),
    "four": dict(kick=[0, 4, 8, 12], snare=[4, 12], hat=[2, 6, 10, 14]),
    "chip": dict(kick=[0, 6, 8], snare=[4, 12], hat=[0, 2, 4, 6, 8, 10, 12, 14]),
    "lofi": dict(kick=[0, 7, 10], snare=[4, 12], hat=[0, 2, 4, 6, 8, 10, 12, 14, 15]),
    "half": dict(kick=[0, 10], snare=[8], hat=[0, 4, 8, 12]),
}
RHYTHMS = [[1, 1, 1, 1], [1.5, .5, 1, 1], [.5, .5, 1, 2], [1, .5, .5, 2], [2, 1, 1],
           [.5, .5, .5, .5, 1, 1], [1, 1, 2], [1.5, .5, 2], [.75, .75, .5, 2]]


def sdeg(key, d):
    return key + 12 * (d // 7) + SCALE[d % 7]


def hz(m):
    return 440.0 * 2 ** ((m - 69) / 12)


class Sox:
    def __init__(self, work):
        self.work = work
        self.cache = {}

    def _new(self):
        name = f"s{len(self.cache):05d}.wav"
        return name

    def seg(self, inst, midis, slot_n, ring_n, vel):
        key = (inst, tuple(midis), slot_n, ring_n, round(vel, 2))
        if key in self.cache:
            return self.cache[key]
        name = self._new()
        out = ["-n", "-r", SR, "-c", 1, "-b", 16, name]
        if inst is None:
            cmd = out + ["trim", "0", f"{slot_n}s"]
        else:
            sp = INSTR[inst]
            gain = sp["gain"] + 20 * math.log10(max(vel, 0.05))
            if "fixed" in sp:
                ring = min(ring_n, int(sp["natural"] * SR))
                cmd = out + [a.format(n=ring) for a in sp["fixed"]] + sp["fx"] + [
                    "fade", "q", "0.001", f"{ring}s", f"{int(ring * 0.95)}s"]
            else:
                if sp.get("decay"):
                    ring = min(slot_n, int(sp["max_ring"] * SR))
                    rel = int(ring * 0.9)
                else:
                    ring = max(64, min(slot_n, int(ring_n * sp["gate"])))
                    rel = min(int(sp["rel"] * SR), ring // 2)
                waves = []
                for m in midis:
                    for typ, mult in sp["waves"]:
                        waves += [typ, f"{hz(m) * mult:.3f}"]
                att = min(int(sp["att"] * SR), ring // 3)
                cmd = out + ["synth", f"{ring}s"] + waves + sp["fx"] + [
                    "fade", "q", f"{att}s", f"{ring}s", f"{rel}s"]
            cmd += ["gain", f"{gain:.2f}"]
            if slot_n > ring:
                cmd += ["pad", "0", f"{slot_n - ring}s"]
        run(["sox", "-R", *cmd], cwd=self.work)
        self.cache[key] = name
        return name

    def concat(self, names, out):
        names = list(names)
        chunks = []
        for i in range(0, len(names), 200):
            c = f"c{len(self.cache)}_{i}_{out}"
            run(["sox", "-R", *names[i:i + 200], c], cwd=self.work)
            chunks.append(c)
        if len(chunks) == 1:
            (self.work / chunks[0]).rename(self.work / out)
        else:
            run(["sox", "-R", *chunks, out], cwd=self.work)

    def track(self, events, total_beats, bpm, out):
        """events: (start_beat, dur_beats, inst, [midi], vel), not overlapping."""
        spb = 60.0 / bpm
        S = lambda b: int(round(b * spb * SR))
        names, t = [], 0.0
        for start, dur, inst, midis, vel in sorted(events, key=lambda e: e[0]):
            if start > t + 1e-6:
                names.append(self.seg(None, [], S(start) - S(t), 0, 1))
                t = start
            nxt = min([e[0] for e in events if e[0] > start + 1e-6] + [total_beats])
            names.append(self.seg(inst, midis, S(nxt) - S(start), S(start + dur) - S(start), vel))
            t = nxt
        if t < total_beats:
            names.append(self.seg(None, [], S(total_beats) - S(t), 0, 1))
        self.concat(names, out)
        run(["sox", "-R", out, "n_" + out, "gain", "-n", "-1"], cwd=self.work)
        return "n_" + out


def chord_notes(key, deg, sev):
    return [sdeg(key, deg + i) for i in ((0, 2, 4, 6) if sev else (0, 2, 4))]


def compose(song, r):
    key, bpm, prog = song["key"], song["bpm"], song["prog"]
    bar_sec = 240 / bpm
    k = max(2, round((song["target"] - 5 * bar_sec) / (4 * bar_sec)))
    form = ["intro"] + [["A", "A2", "B", "A", "B2", "A"][i % 6] for i in range(k)] + ["outro"]
    lens = {"intro": 2, "outro": 3}

    def phrase(seed):
        rr = random.Random(seed)
        evs, deg = [], 7 + rr.choice([0, 2, 4])
        for bar in range(4):
            chord_degs = [prog[bar] + i for i in (0, 2, 4)]
            pat = rr.choice(RHYTHMS)
            t = 0.0
            for i, d in enumerate(pat):
                if t in (0.0, 2.0):
                    deg = min(range(3, 15), key=lambda x: min(abs(x - c - 7 * o) for c in chord_degs
                                                             for o in (-1, 0, 1, 2)) * 10 + abs(x - deg))
                else:
                    deg = max(3, min(14, deg + rr.choice([-2, -1, -1, 1, 1, 2, 0])))
                if bar == 3 and i == len(pat) - 1:
                    deg = 7
                if not (i > 0 and rr.random() < 0.1):
                    evs.append((bar * 4 + t, d, deg))
                t += d
        return evs
    phrases = {"A": phrase(r.random()), "B": phrase(r.random())}
    phrases["A2"] = [e for e in phrases["A"] if e[0] < 12] + [e for e in phrase(r.random()) if e[0] >= 12]
    phrases["B2"] = phrases["B"]
    oct_ = 12 if song["lead"] in ("bell", "chip", "chip_tri") else 0
    tracks = {n: [] for n in ("lead", "pad", "bass", "arp", "kick", "snare", "hat")}
    b0 = 0
    for sec in form:
        bars = lens.get(sec, 4)
        for bar in range(bars):
            deg = prog[bar % 4] if sec != "outro" or bar < 2 else 0
            beat = (b0 + bar) * 4
            notes = chord_notes(key, deg, song["sev"])
            pad = [m if m < key + 9 else m - 12 for m in notes]
            tracks["pad"].append((beat, 4 if sec != "outro" or bar < 2 else 3.5, song["pad"], pad, 0.8))
            root = key - 24 + SCALE[deg % 7] + (12 if key - 24 + SCALE[deg % 7] < 36 else 0)
            if sec == "outro" and bar == 2:
                tracks["bass"].append((beat, 3, song["bass"], [root], 1))
                continue
            line = song["line"]
            if line == "whole":
                tracks["bass"].append((beat, 4, song["bass"], [root], 1))
            elif line == "half":
                tracks["bass"] += [(beat, 2, song["bass"], [root], 1), (beat + 2, 2, song["bass"], [root + 7], .9)]
            elif line == "eighths":
                tracks["bass"] += [(beat + i / 2, .5, song["bass"], [root], 1 if i % 2 == 0 else .8) for i in range(8)]
            elif line == "octaves":
                tracks["bass"] += [(beat + i / 2, .5, song["bass"], [root + 12 * (i % 2)], .9) for i in range(8)]
            else:  # walk
                walk = [root + sdeg(0, deg + i) - sdeg(0, deg) for i in (0, 2, 4, 5)]
                tracks["bass"] += [(beat + i, 1, song["bass"], [walk[i]], .9) for i in range(4)]
            if song["arp"] and sec != "intro":
                up = notes + [notes[0] + 12]
                tracks["arp"] += [(beat + i / 4, .25, "arp", [up[[0, 1, 2, 3, 2, 1, 0, 1][i % 8]] + 12], .7)
                                  for i in range(16)]
            if sec not in ("intro", "outro", "B2"):
                pat = DRUMS[song["drums"]]
                for part in ("kick", "snare", "hat"):
                    for s in pat[part]:
                        tracks[part].append((beat + s / 4, .25, part, [0], 1 if part != "hat" or s % 4 == 2 else .6))
        if sec in phrases:
            for t, d, deg in phrases[sec]:
                tracks["lead"].append((b0 * 4 + t, d, song["lead"], [sdeg(key, deg) + oct_ - 12], .9))
        b0 += bars
    return tracks, b0 * 4


def render_mix(tracks, total_beats, bpm, work, out_wav, vols, master_fx):
    sx = Sox(work)
    files = []
    for name, evs in tracks.items():
        if evs:
            files += ["-v", vols.get(name, .5), sx.track(evs, total_beats, bpm, name + ".wav")]
    run(["sox", "-R", *(["-m"] if len(files) > 3 else []), *files, "mix.wav"], cwd=work)
    total = total_beats * 60 / bpm
    run(["sox", "-R", "mix.wav", "-c", 2, Path(out_wav).resolve(), *master_fx, "gain", "-n", "-1.5",
         "fade", "q", "0.05", f"{total + 1.5:.3f}", "2.5"], cwd=work)


SONG_VOLS = dict(lead=.6, pad=.35, bass=.5, arp=.18, kick=.6, snare=.32, hat=.16)
MIME = {".jpg": "image/jpeg", ".png": "image/png", ".gif": "image/gif", ".webp": "image/webp",
        ".bmp": "image/bmp", ".mp3": "audio/mpeg", ".ogg": "audio/ogg", ".opus": "audio/ogg",
        ".flac": "audio/flac", ".wav": "audio/wav", ".mp4": "video/mp4", ".webm": "video/webm",
        ".txt": "text/plain", ".md": "text/markdown", ".rtf": "application/rtf",
        ".zip": "application/zip"}


def slug(s):
    return "".join(c if c.isalnum() else "-" for c in s.lower()).strip("-").replace("--", "-")


def draw_cover(song):
    r = rng_for("cover", song["n"])
    S = 600
    args = dict(song["cover"])
    img = scene(S, S, r, **args)
    d = ImageDraw.Draw(img, "RGBA")
    f1 = font(34)
    band = song["band"]
    bw = d.textlength(band, font=f1)
    d.rounded_rectangle((24, 24, 24 + bw + 40, 84), 30, fill=(255, 255, 255, 190))
    glow(img, 24 + (bw + 40) / 2, 36, (bw + 40) / 2, 12, alpha=0.6, power=0.8)
    d = ImageDraw.Draw(img, "RGBA")
    d.text((44, 54), band, font=f1, fill=(20, 70, 150), anchor="lm")
    title = song["album"]
    size = 96
    while size > 30 and font(size).getlength(title) > S * 0.86:
        size -= 4
    f2 = font(size)
    y = S - 40 - size
    d.text((S / 2 + 3, y + 4), title, font=f2, fill=(0, 30, 80, 120), anchor="mm")
    d.text((S / 2, y), title, font=f2, fill=(255, 255, 255), anchor="mm", stroke_width=3,
           stroke_fill=(20, 80, 170))
    return img.convert("RGB")


def picture_block(jpg_bytes, w, h):
    mime, desc = b"image/jpeg", b"Cover (front)"
    return base64.b64encode(struct.pack(">II", 3, len(mime)) + mime + struct.pack(">I", len(desc)) + desc
                            + struct.pack(">IIIII", w, h, 24, 0, len(jpg_bytes)) + jpg_bytes).decode()


def ffmeta_escape(s):
    return "".join("\\" + c if c in "=;#\\\n" else c for c in s)


def make_song(n):
    song = SONGS[n - 1]
    work = WORK / f"song-{n}"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    # cover
    cover = raw_picture(f"cover-{n}.png", (600, 600))
    cover_src = "raw" if cover is not None else "drawn"
    cover = (cover.convert("RGB") if cover is not None else draw_cover(song))
    cover_path = OUT / "music" / "covers" / f"cover-{n}.jpg"
    cover.save(cover_path, "JPEG", quality=85, optimize=True)
    # audio
    raw = RAW / f"song-{n}.mp3"
    wav = work / "master.wav"
    if raw.exists():
        run(["ffmpeg", "-y", "-v", "error", "-i", raw, "-map", "0:a", "-ar", SR, "-ac", 2, wav])
        src = "raw"
    else:
        tracks, beats = compose(song, rng_for("song", n))
        render_mix(tracks, beats, song["bpm"], work, wav, SONG_VOLS,
                   ["lowpass", "9000", "reverb", "35", "50", "80", "100", "10"])
        src = "drawn"
    fmt = song["fmt"]
    name = f"{slug(song['band'])}-{slug(song['title'])}.{fmt}"
    out = OUT / "music" / name
    tags = dict(title=song["title"], artist=song["band"], album=song["album"], track=str(song["track"]),
                date="2007", genre="Lo-Fi")
    tagargs = sum([["-metadata", f"{k}={v}"] for k, v in tags.items()], [])
    base = ["ffmpeg", "-y", "-v", "error", "-i", wav]
    pic = ["-i", cover_path, "-map", "0:a", "-map", "1:v", "-c:v", "copy", "-disposition:v", "attached_pic",
           "-metadata:s:v", "title=Album cover", "-metadata:s:v", "comment=Cover (front)"]
    has_cover = True
    if fmt == "mp3":
        run(base + pic + ["-c:a", "libmp3lame", "-q:a", "3", "-id3v2_version", "3", *tagargs, out])
    elif fmt == "flac":
        run(base + pic + ["-c:a", "flac", "-compression_level", "8", *tagargs, out])
    elif fmt in ("ogg", "opus"):
        meta = work / "meta.txt"
        lines = [";FFMETADATA1"] + [f"{k}={ffmeta_escape(v)}" for k, v in tags.items()]
        lines.append("METADATA_BLOCK_PICTURE=" + ffmeta_escape(picture_block(cover_path.read_bytes(), 600, 600)))
        meta.write_text("\n".join(lines) + "\n")
        codec = ["-c:a", "libvorbis", "-q:a", "5"] if fmt == "ogg" else ["-c:a", "libopus", "-b:a", "128k"]
        run(base + ["-f", "ffmetadata", "-i", meta, "-map", "0:a", "-map_metadata", "1", *codec,
                    "-fflags", "+bitexact", out])
    else:  # wav: RIFF INFO tags, no picture
        run(base + ["-c:a", "pcm_s16le", *tagargs, out])
        has_cover = False
    r = rng_for("mdesc", n)
    entry = dict(path=f"music/{name}", kind="music", title=song["title"],
                 description=f"Track {song['track']} off {song['album']}, the one I hum at the bus stop. "
                             + sentence(r),
                 band=song["band"], album=song["album"], song=song["title"], track=song["track"], year=2007,
                 duration_seconds=probe_duration(out), source=src)
    if has_cover:
        entry["cover"] = f"music/covers/cover-{n}.jpg"
    centry = dict(path=f"music/covers/cover-{n}.jpg", kind="picture", title=f"{song['album']} cover",
                  description=f"The cover of {song['album']} by {song['band']}. " + sentence(r),
                  width=600, height=600, role="cover", cover_for=f"music/{name}", source=cover_src)
    return [entry, centry]


# --------------------------------------------------------------------------------------------
# Videos
# --------------------------------------------------------------------------------------------

# Named for what comfy_wan.py films in each slot (raw/video-N.mp4); without those, the drawn
# stand-ins fill the same slots. "bounce" plays a raw clip forward then backward, for the
# calm ones (a leaping dolphin can't go backward).
VIDEOS = [
    (1, "drifting-clouds.mp4", "Drifting clouds", 20, "clouds"),
    (2, "bubbles-over-the-meadow.webm", "Bubbles over the meadow", 15, "bubbles"),
    (3, "dolphin-at-sunset.mp4", "Dolphin at sunset", 18, "kenburns"),
    (4, "balloon-above-the-clouds.webm", "Balloon above the clouds", 16, "sunrise"),
    (5, "rainforest-waterfall.mp4", "Rainforest waterfall", 15, "grass"),
    (6, "lily-pond.webm", "Lily pond", 15, "ripples"),
]
BOUNCE = {1, 2, 4, 5, 6}
VW, VH, FPS = 1280, 720, 25


def ambient(work, dur, n, kind, out):
    r = rng_for("ambient", n)
    key = [60, 62, 65, 67, 57, 64][n - 1]
    prog = [[0, 3, 5, 4], [0, 4, 3, 4], [5, 3, 0, 4], [0, 5, 3, 4], [3, 0, 4, 0], [0, 3, 0, 4]][n - 1]
    tracks = {"pad": [], "lead": []}
    t = 0
    while t < dur:
        deg = prog[(t // 4) % 4]
        tracks["pad"].append((t, 4, "pad", chord_notes(key, deg, True), .8))
        t += 4
    if kind in ("bubbles", "ripples", "sunrise", "kenburns"):
        t = 1.0
        while t < dur - 1:
            tracks["lead"].append((t, 1, "bell", [sdeg(key, r.choice([7, 8, 9, 11, 12, 14]))], .5))
            t += r.choice([0.75, 1, 1.5, 2])
    beats = int(math.ceil(dur / 4) * 4)
    render_mix(tracks, beats, 60, work, work / "music.wav", dict(pad=.5, lead=.25),
               ["reverb", "60", "50", "100", "100", "20"])
    noise = {"clouds": ["brownnoise", "lowpass", "500"], "grass": ["brownnoise", "lowpass", "700"],
             "ripples": ["pinknoise", "highpass", "300", "lowpass", "2000"]}.get(kind)
    if noise:
        run(["sox", "-R", "-n", "-r", SR, "-c", 2, "-b", 16, "noise.wav", "synth", f"{beats + 4}", noise[0],
             *noise[1:], "tremolo", "0.12", "60", "gain", "-n", "-10"], cwd=work)
        run(["sox", "-R", "-m", "-v", ".8", "music.wav", "-v", ".5", "noise.wav", out, "trim", "0", f"{dur}"],
            cwd=work)
    else:
        run(["sox", "-R", "music.wav", out, "trim", "0", f"{dur}"], cwd=work)


def pipe_frames(frames_iter, out, extra_in, enc):
    cmd = ["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{VW}x{VH}",
           "-r", FPS, "-i", "-", *extra_in, *enc, out]
    p = subprocess.Popen([str(c) for c in cmd], stdin=subprocess.PIPE, stderr=subprocess.PIPE)
    for fr in frames_iter:
        p.stdin.write(fr.convert("RGB").tobytes())
    p.stdin.close()
    err = p.stderr.read()
    if p.wait() != 0:
        raise RuntimeError(err.decode(errors="replace")[-2000:])


def encoder(name):
    if name.endswith(".mp4"):
        return ["-c:v", "libx264", "-preset", "slow", "-crf", "22", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart", "-shortest",
                "-fflags", "+bitexact", "-flags:v", "+bitexact", "-flags:a", "+bitexact"]
    if name == "water-ripples.webm":
        return ["-c:v", "libvpx", "-b:v", "2500k", "-crf", "10", "-deadline", "good", "-cpu-used", "2",
                "-pix_fmt", "yuv420p", "-c:a", "libvorbis", "-q:a", "4", "-shortest", "-fflags", "+bitexact"]
    return ["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "34", "-deadline", "good", "-cpu-used", "4",
            "-row-mt", "1", "-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", "96k", "-shortest",
            "-fflags", "+bitexact"]


def make_video(n):
    _, name, title, dur, kind = VIDEOS[n - 1]
    work = WORK / f"video-{n}"
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    out = OUT / "videos" / name
    enc = encoder(name)
    if kind == "grass":  # busy detail: a little more compression keeps it under 8 MB
        enc[enc.index("-crf") + 1] = "27"
    r = rng_for("video", n)
    raw = RAW / f"video-{n}.mp4"
    src = "drawn"
    fade = f"fade=in:0:{FPS},fade=out:st={dur - 1}:d=1"
    if raw.exists():
        src = "raw"
        fit = f"scale={VW}:{VH}:force_original_aspect_ratio=increase,crop={VW}:{VH},fps={FPS}"
        if n in BOUNCE:
            bounced = work / "bounced.mp4"
            run(["ffmpeg", "-y", "-v", "error", "-i", raw, "-filter_complex",
                 f"[0:v]{fit},split[a][b];[b]reverse,trim=start_frame=1,setpts=PTS-STARTPTS[r];"
                 "[a][r]concat=n=2:v=1:a=0[v]", "-map", "[v]", "-an", "-c:v", "libx264", "-crf", "12",
                 "-preset", "fast", "-pix_fmt", "yuv420p", bounced])
            raw = bounced
            fit = "null"
        vf = ["-vf", fit]
        has_audio = run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index",
                         "-of", "csv=p=0", raw]).strip()
        if has_audio:
            run(["ffmpeg", "-y", "-v", "error", "-i", raw, "-map", "0:v:0", "-map", "0:a:0", *vf,
                 *[a for a in enc if a != "-shortest"], out])
        else:  # a silent clip gets the same soft synthesized track as the drawn one
            ambient(work, math.ceil(probe_duration(raw)), n, kind, work / "audio.wav")
            run(["ffmpeg", "-y", "-v", "error", "-i", raw, "-i", work / "audio.wav", "-map", "0:v:0",
                 "-map", "1:a", *vf, *enc, out])
    else:
        ambient(work, dur, n, kind, work / "audio.wav")
        aud = ["-i", work / "audio.wav"]
        if kind == "clouds":
            sky = scene(VW, VH, r, sky="day", clouds=0, sun=(0.2, 0.15))
            sky.convert("RGB").save(work / "sky.png")
            for lname, period, specs, op in [("far", VW, cloud_specs(VW, VH, r, 6, 0.05, 0.4, 0.1, 0.18, VW), .75),
                                             ("near", VW, cloud_specs(VW, VH, r, 5, 0.35, 0.85, 0.22, 0.4, VW), 1)]:
                lay = Image.new("RGBA", (VW * 2, VH), (0, 0, 0, 0))
                draw_clouds(lay, r, specs, period=period, opacity=op)
                lay.save(work / f"{lname}.png")
            run(["ffmpeg", "-y", "-v", "error", "-loop", "1", "-framerate", FPS, "-i", work / "sky.png",
                 "-loop", "1", "-framerate", FPS, "-i", work / "far.png",
                 "-loop", "1", "-framerate", FPS, "-i", work / "near.png", *aud,
                 "-filter_complex",
                 f"[0][1]overlay=x='-mod(n*1,{VW})':y=0[a];[a][2]overlay=x='-mod(n*2,{VW})':y=0,{fade}[v]",
                 "-map", "[v]", "-map", "3:a", "-t", dur, *enc, out])
        elif kind == "kenburns":
            pic = OUT / "pictures" / PICTURES[5][1]
            frames = dur * FPS
            run(["ffmpeg", "-y", "-v", "error", "-loop", "1", "-framerate", FPS, "-i", pic, *aud,
                 "-filter_complex",
                 f"[0]scale=3840:2160,zoompan=z='1+0.3*on/{frames}':x='(iw-iw/zoom)*(0.3+0.4*on/{frames})'"
                 f":y='(ih-ih/zoom)*0.4':d=1:s={VW}x{VH}:fps={FPS},{fade}[v]",
                 "-map", "[v]", "-map", "1:a", "-t", dur, *enc, out])
        elif kind == "sunrise":
            tall = vgrad(VW, VH * 3, [(0, (70, 150, 235)), (0.25, (150, 205, 250)), (0.42, (255, 205, 150)),
                                      (0.52, (250, 130, 95)), (0.66, (110, 60, 120)), (0.82, (25, 25, 70)),
                                      (1, (6, 8, 30))])
            tall.convert("RGB").save(work / "sky.png")
            sun = Image.new("RGBA", (500, 500), (0, 0, 0, 0))
            glow(sun, 250, 250, 250, color=(255, 230, 170), alpha=0.8, power=2.2)
            glow(sun, 250, 250, 60, color=(255, 255, 235), alpha=1, power=0.25)
            sun.save(work / "sun.png")
            hills = Image.new("RGBA", (VW, VH), (0, 0, 0, 0))
            draw_hill(hills, ridge(VW, r, VH * 0.72, VH * 0.06), (40, 60, 70), (20, 30, 40))
            draw_hill(hills, ridge(VW, r, VH * 0.85, VH * 0.05), (30, 45, 50), (10, 20, 25))
            hills.save(work / "dark.png")
            lit = Image.new("RGBA", (VW, VH), (0, 0, 0, 0))
            r2 = rng_for("video", n)
            draw_hill(lit, ridge(VW, r2, VH * 0.72, VH * 0.06), (150, 215, 90), (80, 160, 60), (220, 255, 150))
            draw_hill(lit, ridge(VW, r2, VH * 0.85, VH * 0.05), (120, 210, 50), (30, 120, 30), (210, 255, 130))
            lit.putalpha(ImageChops.multiply(lit.getchannel("A"), hills.getchannel("A")))
            lit.save(work / "lit.png")
            run(["ffmpeg", "-y", "-v", "error", "-loop", "1", "-framerate", FPS, "-i", work / "sky.png",
                 "-loop", "1", "-framerate", FPS, "-i", work / "sun.png",
                 "-loop", "1", "-framerate", FPS, "-i", work / "dark.png",
                 "-loop", "1", "-framerate", FPS, "-i", work / "lit.png", *aud,
                 "-filter_complex",
                 f"[0]crop={VW}:{VH}:0:'{VH * 2}*(1-min(1,t/{dur - 2}))'[s];"
                 f"[s][1]overlay=x={VW * 0.62 - 250}:y='{VH * 0.95}-{VH * 0.75}*min(1,t/{dur - 2})-250'[a];"
                 f"[a][2]overlay=0:0[b];[3]format=rgba,fade=in:st=2:d={dur - 5}:alpha=1[l];"
                 f"[b][l]overlay=0:0,{fade}[v]",
                 "-map", "[v]", "-map", "4:a", "-t", dur, *enc, out])
        else:
            N = dur * FPS
            if kind == "bubbles":
                bg = meadow(VW, VH, r)
                bubs = [(r.uniform(0, VW), r.uniform(0, 1), VH * r.uniform(0.02, 0.08), r.uniform(0.05, 0.12),
                         r.uniform(0, 6.3)) for _ in range(22)]
                sprites = [bubble(b[2]) for b in bubs]

                def frames():
                    for f in range(N):
                        fr = bg.copy()
                        t = f / FPS
                        for (x0, y0, rad, sp, ph), sp_im in zip(bubs, sprites):
                            span = VH + 2 * rad
                            y = VH + rad - ((y0 + sp * t) % 1) * span
                            comp(fr, sp_im, x0 + 25 * math.sin(t * 1.1 + ph) - rad, y - rad)
                        yield fr
            elif kind == "grass":
                bg = scene(VW, VH, r, sky="day", sun=(0.8, 0.15), hills=2)
                blades = []
                for _ in range(1100):
                    depth = r.random()
                    blades.append((r.uniform(-20, VW + 20), VH * (0.62 + 0.4 * depth) + 10,
                                   VH * (0.08 + 0.3 * depth) * r.uniform(0.6, 1.2), 2 + 7 * depth,
                                   mix((150, 220, 90), (30, 120, 30), depth * r.uniform(0.6, 1)),
                                   r.uniform(-0.2, 0.2), depth))
                blades.sort(key=lambda b: b[6])

                def frames():
                    for f in range(N):
                        t = f / FPS
                        fr = bg.copy()
                        d = ImageDraw.Draw(fr)
                        for bx, by, h, w, col, lean, depth in blades:
                            a = lean + 0.22 * math.sin(t * 1.6 - bx / VW * 5) + 0.06 * math.sin(t * 3.1 + bx)
                            left, right = [], []
                            for i in range(6):
                                s = i / 5
                                cx = bx + h * math.sin(a) * s ** 1.8
                                cy = by - h * s * math.cos(a * s)
                                ww = w * (1 - s) / 2
                                left.append((cx - ww, cy))
                                right.append((cx + ww, cy))
                            d.polygon(left + right[::-1], fill=col)
                        yield fr
            else:  # ripples
                bg = scene(VW, VH, r, sky="day", clouds=6, sun=(0.6, 0.12), water=0.33, hills=1)
                y0 = VH * 0.36
                drops = sorted((r.uniform(0, dur + 2) - 2, r.uniform(0, VW), r.uniform(y0 + 20, VH))
                               for _ in range(26))

                def frames():
                    for f in range(N):
                        t = f / FPS
                        lay = Image.new("RGBA", (VW, VH), (0, 0, 0, 0))
                        d = ImageDraw.Draw(lay)
                        for t0, x, y in drops:
                            age = t - t0
                            if age < 0 or age > 4:
                                continue
                            persp = 0.25 + 0.25 * (y - y0) / (VH - y0)
                            for k in range(3):
                                rad = 70 * age - 22 * k
                                if rad <= 8:
                                    continue
                                a = int(150 * math.exp(-age / 1.4))
                                box = (x - rad, y - rad * persp, x + rad, y + rad * persp)
                                d.ellipse(box, outline=(255, 255, 255, a), width=3)
                                d.ellipse((box[0] + 3, box[1] + 3, box[2] - 3, box[3] + 3),
                                          outline=(0, 40, 80, a // 2), width=2)
                        fr = bg.copy()
                        fr.alpha_composite(lay.filter(ImageFilter.GaussianBlur(1.2)))
                        dd = ImageDraw.Draw(fr, "RGBA")
                        gr = random.Random(f"{SEED}:glint:{f // 3}")
                        for _ in range(30):
                            gx = VW * 0.6 + gr.gauss(0, 60)
                            gy = gr.uniform(y0, VH)
                            dd.ellipse((gx - 3, gy - 1, gx + 3, gy + 1), fill=(255, 255, 240, 200))
                        yield fr
            pipe_frames(frames(), out, aud, ["-map", "0:v", "-map", "1:a", "-vf", fade, *enc])
    return [dict(path=f"videos/{name}", kind="video", title=title,
                 description=describe(rng_for("vdesc", n), title.lower() + ", filmed very patiently"),
                 width=VW, height=VH, duration_seconds=probe_duration(out), source=src)]


# --------------------------------------------------------------------------------------------
# Documents
# --------------------------------------------------------------------------------------------

def wrap(s):
    return textwrap.fill(s, 72)


def make_documents():
    r = rng_for("documents")
    D = OUT / "documents"
    out = []

    def add(name, title, desc):
        out.append(dict(path=f"documents/{name}", kind="document", title=title, description=desc,
                        source="drawn"))

    sections = [
        ("CUMULUS", "Cumulus clouds are the fluffy, flat-bottomed heaps of a fair afternoon."),
        ("STRATUS", "Stratus is the gray blanket that turns a whole morning into one long hallway."),
        ("CIRRUS", "Cirrus are the thin, feathery streaks very high up, made of ice."),
        ("ALTOCUMULUS", "Altocumulus is the 'mackerel sky': rows of small puffs like fish scales."),
        ("CUMULONIMBUS", "The tall anvil-topped storm tower. Admire it from indoors."),
        ("THE NINTH CLOUD", "Nobody has formally identified the ninth cloud. Keep looking."),
    ]
    txt = ["THE CLOUD NINE CLOUD-SPOTTING GUIDE", "(second edition, now with fewer typos)",
           "=" * 38, "", wrap("Compiled by the Sky Committee for members of Cloud Nine BBS. "
                              + paragraph(r, 2)), ""]
    for i, (h, fact) in enumerate(sections, 1):
        txt += [f"{i}. {h}", "-" * (len(h) + 3), wrap(fact + " " + paragraph(r, 4)), ""]
    txt += ["A CHECKLIST FOR THE BENCH", ""] + [f"  [ ] {sentence(r)}" for _ in range(6)] + [
        "", wrap("Remember: " + sentence(r)), ""]
    (D / "cloud-spotting-guide.txt").write_text("\n".join(txt), newline="\r\n")
    add("cloud-spotting-guide.txt", "Cloud-spotting guide",
        "The official guide from the Sky Committee, two pages, no pictures. " + sentence(r))

    items = ["Picnic blanket (the blue one)", "Thermos of cocoa", "Six cucumber sandwiches",
             "Kite and spare string", "Sun hat", "Bubble wand and refill", "Binoculars for clouds",
             "One spare cloud, folded", "Lemonade (pink)", "Bug spray", "Paper plates",
             "Portable radio tuned to Lakeside Radio", "A good book nobody will read",
             "Something polite for the ducks"]
    lst = ["PACKING LIST FOR THE PICNIC", "Saturday, by the duck pond, rain or shine", ""]
    lst += [f"[{'x' if r.random() < 0.4 else ' '}] {it}" for it in items]
    lst += ["", wrap("Notes: " + paragraph(r, 3)), ""]
    (D / "packing-list-for-the-picnic.txt").write_text("\n".join(lst), newline="\r\n")
    add("packing-list-for-the-picnic.txt", "Packing list for the picnic",
        "What to bring on Saturday; tick off what you've got. " + sentence(r))

    md = ["# Screensaver ideas", "", "Ideas from the Tuesday chat, tidied up a little.", ""]
    for head in ["Bubbles", "Weather", "Night sky", "Odd ones"]:
        md += [f"## {head}", ""]
        for _ in range(4):
            md.append(f"- **{r.choice(ADJ).capitalize()} {r.choice(PLURAL)}**: {sentence(r)}")
        md.append("")
    md += ["> " + sentence(r), ""]
    (D / "screensaver-ideas.md").write_text("\n".join(md))
    add("screensaver-ideas.md", "Screensaver ideas",
        "Everything we came up with for the club screensaver. " + sentence(r))

    def rtf_esc(s):
        return s.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}")
    rtf = [r"{\rtf1\ansi\deff0{\fonttbl{\f0\fswiss Arial;}}",
           r"{\colortbl;\red0\green102\blue204;\red51\green153\blue51;}",
           r"\f0\fs40\cf1\b Cloud Nine Club Newsletter\b0\par",
           r"\fs24\cf2 Spring 2007 edition\cf0\par\par"]
    for h in ["From the sysop", "Picnic news", "Member of the month", "Lost and found"]:
        rtf.append(r"\fs28\cf1\b " + rtf_esc(h) + r"\b0\cf0\fs22\par")
        rtf.append(rtf_esc(paragraph(r, 4)) + r"\par\par")
    rtf.append(r"\i " + rtf_esc(sentence(r)) + r"\i0\par}")
    (D / "club-newsletter-spring.rtf").write_text("\n".join(rtf) + "\n")
    add("club-newsletter-spring.rtf", "Club newsletter, spring",
        "The spring newsletter, opens in any word processor. " + sentence(r))

    picks = [15, 5, 20, 8, 18, 23]
    zpath = D / "aero-wallpaper-pack.zip"
    with zipfile.ZipFile(zpath, "w") as z:
        def zadd(arc, data, comp_type):
            zi = zipfile.ZipInfo(arc, date_time=(2007, 5, 12, 10, 30, 0))
            zi.external_attr = 0o644 << 16
            zi.compress_type = comp_type
            z.writestr(zi, data)
        zadd("Aero Wallpaper Pack/README.txt",
             wrap("Six wallpapers from the Cloud Nine picture library, made smaller for older "
                  "screens. " + paragraph(r, 2)) + "\n", zipfile.ZIP_DEFLATED)
        for s in picks:
            name = PICTURES[s - 1][1]
            im = Image.open(OUT / "pictures" / name).convert("RGB")
            im = ImageOps.fit(im, (1280, 720), R_.LANCZOS)
            buf = io.BytesIO()
            im.save(buf, "JPEG", quality=82, optimize=True)
            zadd(f"Aero Wallpaper Pack/{Path(name).stem}.jpg", buf.getvalue(), zipfile.ZIP_STORED)
    add("aero-wallpaper-pack.zip", "Aero wallpaper pack",
        "Six of the library pictures at 1280x720, zipped for the old computers. " + sentence(r))
    return out


# --------------------------------------------------------------------------------------------

def task(kind, arg):
    if kind == "picture":
        return make_picture(arg)
    if kind == "avatars":
        return make_avatars(arg)
    if kind == "song":
        return make_song(arg)
    if kind == "video":
        return make_video(arg)
    if kind == "documents":
        return make_documents()
    raise ValueError(kind)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--only", default="pictures,music,videos,documents,avatars")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--no-raw", action="store_true", help="ignore raw/ and draw everything")
    ap.add_argument("--raw", help="read raw art from this folder instead of raw/")
    a = ap.parse_args()
    global RAW
    if a.raw or a.no_raw:
        RAW = Path(a.raw).resolve() if a.raw else HERE / "raw-ignored"
        os.environ["CLOUD_NINE_RAW"] = str(RAW)
    only = set(a.only.split(","))
    t0 = time.time()
    dirs = {"pictures": ["pictures"], "music": ["music"], "videos": ["videos"],
            "documents": ["documents"], "avatars": ["avatars"]}
    for k in only:
        for d in dirs[k]:
            shutil.rmtree(OUT / d, ignore_errors=True)
            (OUT / d).mkdir(parents=True)
    (OUT / "music" / "covers").mkdir(parents=True, exist_ok=True)
    WORK.mkdir(parents=True, exist_ok=True)

    first = []
    if "pictures" in only:
        first += [("picture", s[0]) for s in PICTURES]
    if "avatars" in only:
        first += [("avatars", list(range(i, 31, 6))) for i in range(1, 7)]
    if "music" in only:
        first += [("song", s["n"]) for s in SONGS]
    if "videos" in only:
        first += [("video", v[0]) for v in VIDEOS if v[4] != "kenburns"]
    second = []
    if "videos" in only:
        second += [("video", v[0]) for v in VIDEOS if v[4] == "kenburns"]
    if "documents" in only:
        second += [("documents", None)]

    entries = []
    with ProcessPoolExecutor(max_workers=a.jobs) as ex:
        for wave in (first, second):
            for res in ex.map(task, *zip(*wave)) if wave else []:
                entries += res

    mpath = OUT / "manifest.json"
    kinds_done = {"pictures": "pictures/", "music": "music/", "videos": "videos/",
                  "documents": "documents/", "avatars": "avatars/"}
    if mpath.exists() and only != set(dirs):
        old = json.loads(mpath.read_text())["files"]
        prefixes = tuple(kinds_done[k] for k in only)
        entries = [e for e in old if not e["path"].startswith(prefixes)] + entries
    for e in entries:
        p = OUT / e["path"]
        e["mime"] = MIME[p.suffix]
        e["bytes"] = p.stat().st_size
    keyorder = ["path", "kind", "title", "description", "mime", "bytes", "source"]
    entries = [dict(sorted(e.items(), key=lambda kv: (keyorder.index(kv[0]) if kv[0] in keyorder else 99, kv[0])))
               for e in sorted(entries, key=lambda e: e["path"])]
    mpath.write_text(json.dumps(dict(format="cloud-nine-media/1", seed=SEED, files=entries),
                                indent=2, ensure_ascii=False) + "\n")
    shutil.rmtree(WORK, ignore_errors=True)
    total = sum(e["bytes"] for e in entries)
    print(f"{len(entries)} files, {total / 1e6:.1f} MB in {OUT}, {time.time() - t0:.0f} s")


if __name__ == "__main__":
    sys.exit(main())
