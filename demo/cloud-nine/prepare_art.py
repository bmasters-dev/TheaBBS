#!/usr/bin/env python3
"""Cloud Nine BBS demo: turn the raw Flux art into screen-ready pictures.

    python3 -I demo/cloud-nine/prepare_art.py [--raw DIR] [--out DIR] [--screens DIR]

Reads demo/cloud-nine/raw/ (see PROMPTS.md) and writes demo/cloud-nine/build/art/, which the
build copies into the board as screens/shared/img/ (the screens name each file there as
"shared:img/<name>"). Needs Python 3 with Pillow; no numpy, nothing from the network. The same
raw pictures give the same files on every run (with the same Pillow).

What it makes:

    bg-*.jpg            the six backgrounds cropped to 1920x1080, and bg-signin.jpg, the
                        welcome sky moved left to leave room for the sign-in form
    icon-*.png          the 18 glossy icons cut out of their white background (256x256), and
                        three made here: icon-video, icon-upload and icon-cloud; icon-tricks
                        and icon-daily are the Five Tricks chip and the Daily Code lock, from
                        those add-ons' own pictures (addons/*/img)
    tile-<icon>-n/h/p   menu tiles (240x290) for ImageButton: the icon on its own (normal),
                        on a glass bubble (hover) and pressed in; tile-<icon>-off is grayed
    mascot.png, mascot-wave.png   the cloud mascot cut out (the screens write on its sign)
    headbar.png, footbar.png      the frosted glass bars along the top and bottom
    logo.png, title-*.png         glossy lettering for the board's name and the screen titles
    badge.png           a small glossy pill for "3 new" counts

and every size-named piece the screens ask for (it reads them out of the screens, so a new
size in a screen is made at the next build):

    paper-W-H.png       torn white paper, W x H, with its soft shadow (9-sliced from the
                        raw wide sheet, so the torn edges keep their size; tall panels use it
                        turned on its side, since paper-tall.png is the gray of its background)
    note-W-H.png        the yellow sticky note
    strip-W-H.png       the torn paper strip
    glass-<color>-W-H-n/h/p.png   a glossy glass button plate (blue, green, gray, red),
                        normal, hover and pressed
    darkglass-W-H.png   a dark smoked-glass panel, for things drawn in white
    bubble-W-H.png      a white speech bubble with its tail at the lower left
"""

import argparse
import os
import re
import shutil
import sys

from PIL import Image, ImageChops, ImageDraw, ImageEnhance, ImageFilter, ImageFont, ImageOps

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))

# How each icon is cut out: (difference from white that counts as the object, gap closing).
# White objects (the envelope, the pages, the controller) need a lower threshold and more
# closing, so their pale outline closes round them and their white faces stay opaque.
CUT = {"documents": (8, 5, None), "mail": (10, 4, None), "games": (12, 4, None), "news": (14, 3, None),
       "pictures": (14, 3, None), "signout": (18, 3, None)}

ICONS = ["chat", "documents", "files", "forums", "games", "globe", "help", "mail", "music",
         "news", "people", "pictures", "poll", "search", "settings", "signout", "transfers",
         "trivia"]
BACKGROUNDS = ["sky", "sky-soft", "welcome", "meadow", "water", "night"]

# The screen titles drawn as glossy lettering: title-<key>.png.
TITLES = {
    "main": "Main menu",
    "forums": "Forums",
    "files": "Files",
    "chat": "Chat",
    "mail": "Mail",
    "whos_online": "Who's online",
    "games": "Games corner",
    "daily": "Daily Code",
    "settings": "Your settings",
    "sign_out": "Sign out",
    "join": "Join the board",
    "two_step": "Two-step sign-in",
    "password": "Your password",
    "new_password": "New password",
    "out_of_time": "Out of time",
    "missing": "Screen missing",
    "error": "Something went wrong",
}
LOGO = "Cloud Nine BBS"

TILE = (240, 290)       # a menu tile: the icon at the top, room for its label below
TILE_ICON = 176

GLASS = {
    # top, middle, bottom of the plate, its rim, and the glow at the bottom
    "blue": ((150, 222, 255), (40, 150, 235), (8, 92, 200), (6, 60, 140), (120, 230, 255)),
    "green": ((200, 248, 150), (100, 196, 40), (40, 140, 10), (30, 96, 10), (210, 255, 140)),
    "gray": ((236, 240, 244), (196, 204, 214), (160, 170, 182), (120, 130, 142), (240, 244, 250)),
    "red": ((255, 190, 170), (236, 90, 60), (190, 40, 20), (130, 30, 10), (255, 200, 160)),
}


def font(size, bold=True):
    """Quicksand Bold (fonts-quicksand) if the system has it, else the bundled Liberation Sans."""
    names = ["/usr/share/fonts/truetype/quicksand/Quicksand-Bold.ttf"] if bold else [
        "/usr/share/fonts/truetype/quicksand/Quicksand-Medium.ttf"]
    names.append(os.path.join(REPO, "assets/fonts", "LiberationSans-Bold.ttf" if bold else
                              "LiberationSans-Regular.ttf"))
    for n in names:
        if os.path.exists(n):
            return ImageFont.truetype(n, size)
    return ImageFont.load_default()


# ---------------------------------------------------------------- small pixel helpers

def vgradient(w, h, stops):
    """A w x h RGBA image fading top to bottom through stops [(pos, (r, g, b, a)), ...]."""
    col = Image.new("RGBA", (1, h))
    px = col.load()
    for y in range(h):
        t = y / max(1, h - 1)
        for i in range(len(stops) - 1):
            (p0, c0), (p1, c1) = stops[i], stops[i + 1]
            if p0 <= t <= p1:
                f = (t - p0) / max(1e-6, p1 - p0)
                px[0, y] = tuple(round(c0[k] + (c1[k] - c0[k]) * f) for k in range(4))
                break
        else:
            px[0, y] = stops[-1][1] if t > stops[-1][0] else stops[0][1]
    return col.resize((w, h), Image.NEAREST)


def rounded_mask(w, h, r, scale=1):
    m = Image.new("L", (w * scale, h * scale), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, w * scale - 1, h * scale - 1), r * scale, fill=255)
    return m.resize((w, h), Image.LANCZOS) if scale > 1 else m


def with_alpha(img, mask):
    out = img.copy()
    a = ImageChops.multiply(out.getchannel("A"), mask)
    out.putalpha(a)
    return out


def border_color(img):
    """The median color round the edge of a picture: its background."""
    w, h = img.size
    px = img.load()
    pts = [(x, 0) for x in range(0, w, 7)] + [(x, h - 1) for x in range(0, w, 7)] + \
          [(0, y) for y in range(0, h, 7)] + [(w - 1, y) for y in range(0, h, 7)]
    chans = list(zip(*[px[p][:3] for p in pts]))
    return tuple(sorted(c)[len(c) // 2] for c in chans)


def fill_holes(binary):
    """binary: L image, 255 = object. Returns it with every hole not reachable from the
    picture's edge through background filled in."""
    work = binary.copy()
    w, h = work.size
    px = work.load()
    seeds = [(x, 0) for x in range(w)] + [(x, h - 1) for x in range(w)] + \
            [(0, y) for y in range(h)] + [(w - 1, y) for y in range(h)]
    for s in seeds:
        if px[s] == 0:
            ImageDraw.floodfill(work, s, 128)
    # 128 = background reached from outside; everything else is the object
    return work.point(lambda v: 0 if v == 128 else 255)


def cutout(img, threshold, close=2, erode=1, soften=1.2, shadow_gain=1.0, to_black=False, near_px=24,
           hard=None, chroma=10, strict_below=None):
    """Cuts an object out of a plain background (white for the icons, light gray for the
    paper). The object itself, found by its difference from the background with its holes
    filled, stays opaque; round it, color-to-alpha against the background keeps the soft
    shadows and reflections as see-through shading. to_black makes those shadows pure black
    (right for the paper's drop shadow on gray)."""
    img = img.convert("RGB")
    bg = border_color(img)
    w, h = img.size
    data = list(img.getdata())
    # how far each pixel is from the background, and color-to-alpha
    diff = []
    ca = []
    cc = []
    blum = (bg[0] * 299 + bg[1] * 587 + bg[2] * 114) / 1000
    plain = []
    for (r, g, b) in data:
        d = max(abs(r - bg[0]), abs(g - bg[1]), abs(b - bg[2]))
        plain.append(255 if d > threshold else 0)
        if hard is None:
            obj = d > threshold
        else:
            # Gray darker than the background is shadow, unless it is very dark (an outline):
            # the object is what has color, is brighter, or is far darker.
            lum = (r * 299 + g * 587 + b * 114) / 1000
            colored = max(r, g, b) - min(r, g, b) > chroma
            obj = d > hard or (d > threshold and (colored or lum > blum + threshold))
        diff.append(255 if obj else 0)
        if to_black:
            lum = (r * 299 + g * 587 + b * 114) / 1000
            blum = (bg[0] * 299 + bg[1] * 587 + bg[2] * 114) / 1000
            a = max(0.0, (blum - lum) / blum) * shadow_gain
            a = min(1.0, max(0.0, (a - 0.025) / 0.975))
            ca.append(a)
            cc.append((0, 0, 0))
            continue
        # Only what is darker than the background counts: on a near-white background a
        # pixel a shade brighter is noise, not a color to keep.
        a = max((bg[0] - r) / bg[0], (bg[1] - g) / bg[1], (bg[2] - b) / bg[2], 0.0)
        a = min(1.0, a * shadow_gain)
        a = max(0.0, (a - 0.03) / 0.97)
        ca.append(a)
        if a > 0:
            cc.append(tuple(min(255, max(0, round(bc + (c - bc) / a))) for c, bc in
                            ((r, bg[0]), (g, bg[1]), (b, bg[2]))))
        else:
            cc.append((0, 0, 0))
    def solid(values):
        m = Image.new("L", (w, h))
        m.putdata(values)
        # Opening first drops specks of noise; closing then shuts small gaps in the outline.
        m = m.filter(ImageFilter.MinFilter(5)).filter(ImageFilter.MaxFilter(5))
        if close:
            m = m.filter(ImageFilter.MaxFilter(2 * close + 1)).filter(ImageFilter.MinFilter(2 * close + 1))
        return fill_holes(m)
    m = solid(diff)
    if strict_below is not None:
        # The plain mask (anything off the background) above a line, the strict one (no gray
        # shadow) below it: keeps a pale sign the mascot holds, drops the shadow at its feet.
        box = m.getbbox() or (0, 0, w, h)
        cut = round(box[3] - (box[3] - box[1]) * strict_below)
        top = solid(plain).crop((0, 0, w, cut))
        m.paste(ImageChops.lighter(m.crop((0, 0, w, cut)), top), (0, 0))
    near = m.filter(ImageFilter.MaxFilter(2 * (near_px // 2) + 1)).filter(ImageFilter.MaxFilter(2 * (near_px // 2) + 1))
    near = list(near.filter(ImageFilter.GaussianBlur(near_px / 3)).getdata())
    ca = [a * n / 255 for a, n in zip(ca, near)]
    if erode:
        m = m.filter(ImageFilter.MinFilter(2 * erode + 1))
    if soften:
        m = m.filter(ImageFilter.GaussianBlur(soften))
    mv = list(m.getdata())
    out = []
    for i, (r, g, b) in enumerate(data):
        k = mv[i] / 255
        a = ca[i]
        A = k + (1 - k) * a
        if A <= 0.002:
            out.append((0, 0, 0, 0))
            continue
        cr, cg, cb = cc[i]
        out.append((round((k * r + (1 - k) * a * cr) / A), round((k * g + (1 - k) * a * cg) / A),
                    round((k * b + (1 - k) * a * cb) / A), round(A * 255)))
    res = Image.new("RGBA", (w, h))
    res.putdata(out)
    return res


def trim(img, pad=0, square=False, floor=6):
    box = img.getchannel("A").point(lambda v: 255 if v > floor else 0).getbbox()
    img = img.crop(box) if box else img
    w, h = img.size
    W, H = (max(w, h), max(w, h)) if square else (w, h)
    W, H = W + 2 * pad, H + 2 * pad
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    out.alpha_composite(img, ((W - w) // 2, (H - h) // 2))
    return out


def fit(img, size):
    """Shrinks a (square) RGBA picture to size x size, premultiplied so edges stay clean."""
    return premul_resize(img, (size, size))


def premul_resize(img, size):
    r, g, b, a = img.split()
    rgb = Image.merge("RGB", (r, g, b))
    black = Image.new("RGB", img.size, (0, 0, 0))
    pre = Image.composite(rgb, black, a)
    pre = pre.resize(size, Image.LANCZOS)
    a2 = a.resize(size, Image.LANCZOS)
    pd = list(pre.getdata())
    ad = list(a2.getdata())
    out = []
    for (pr, pg, pb), av in zip(pd, ad):
        if av == 0:
            out.append((0, 0, 0, 0))
        else:
            f = 255 / av
            out.append((min(255, round(pr * f)), min(255, round(pg * f)), min(255, round(pb * f)), av))
    res = Image.new("RGBA", size)
    res.putdata(out)
    return res


def brighten(img, f):
    a = img.getchannel("A")
    rgb = ImageEnhance.Brightness(img.convert("RGB")).enhance(f)
    rgb.putalpha(a)
    return rgb


def gray(img):
    a = img.getchannel("A")
    g = ImageOps.grayscale(img.convert("RGB"))
    g = ImageEnhance.Contrast(g).enhance(0.6).point(lambda v: round(110 + v * 0.5))
    out = Image.merge("RGBA", (g, g, g, a.point(lambda v: round(v * 0.6))))
    return out


def glow(img, color, radius, strength):
    """A soft halo of color round the picture's shape, under it."""
    a = img.getchannel("A").filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(radius))
    a = a.point(lambda v: min(255, round(v * strength)))
    halo = Image.new("RGBA", img.size, color + (0,))
    halo.putalpha(a)
    halo.alpha_composite(img)
    return halo


# ---------------------------------------------------------------- the pieces

def backgrounds(raw, out):
    for name in BACKGROUNDS:
        src = os.path.join(raw, f"bg-{name}.png")
        im = Image.open(src).convert("RGB")
        im = ImageOps.fit(im, (1920, 1080), Image.LANCZOS, centering=(0.5, 0.5))
        im.save(os.path.join(out, f"bg-{name}.jpg"), quality=88, optimize=True, progressive=False)
    # The sign-in sky: the welcome lettering (x 480-1450) moved 360 px left, and the right
    # edge filled with the sky's own right edge mirrored, so the form has the right side.
    im = Image.open(os.path.join(raw, "bg-welcome.png")).convert("RGB")
    im = ImageOps.fit(im, (1920, 1080), Image.LANCZOS, centering=(0.5, 0.5))
    shift = 360
    out_im = Image.new("RGB", (1920, 1080))
    out_im.paste(im.crop((shift, 0, 1920, 1080)), (0, 0))
    out_im.paste(ImageOps.mirror(im.crop((1920 - shift, 0, 1920, 1080))), (1920 - shift, 0))
    out_im.save(os.path.join(out, "bg-signin.jpg"), quality=88, optimize=True)


def icons(raw, out):
    made = {}
    for name in ICONS:
        im = Image.open(os.path.join(raw, f"icon-{name}.png"))
        im = im.convert("RGB").resize((512, 512), Image.LANCZOS)
        thr, close, hard = CUT.get(name, (26, 2, None))
        cut = cutout(im, threshold=thr, close=close, erode=1, soften=1.0, hard=hard)
        cut = trim(cut, pad=6, square=True)
        made[name] = fit(cut, 256)
    # Upload: the blue arrow, the right half of the transfers icon.
    t = made["transfers"]
    a = t.getchannel("A")
    cols = [sum(a.crop((x, 0, x + 1, t.height)).getdata()) for x in range(t.width // 3, 2 * t.width // 3)]
    gap = t.width // 3 + cols.index(min(cols))
    up = only_hue(t.crop((gap + 1, 0, t.width, t.height)), "blue")
    made["upload"] = fit(trim(up, pad=6, square=True), 256)
    # Download: the green arrow, its left half.
    down = only_hue(t.crop((0, 0, gap, t.height)), "green")
    made["download"] = fit(trim(down, pad=6, square=True), 256)
    # The mascot's head, for the cloud rooms.
    m = Image.open(os.path.join(raw, "mascot.png")).convert("RGB").resize((512, 512), Image.LANCZOS)
    made["cloud"] = fit(trim(cutout(m, threshold=10, close=3, erode=1, soften=1.0, hard=70, chroma=12), pad=6,
                             square=True), 256)
    made["video"] = video_icon(raw)
    for name, im in made.items():
        im.save(os.path.join(out, f"icon-{name}.png"), optimize=True)
    return made


def only_hue(img, keep):
    """Clears the strongly colored pixels of the other arrow (blue or green) that reach
    across the split."""
    out = []
    for r, g, b, a in img.getdata():
        other = (g > b + 25 and g > r) if keep == "blue" else (b > g + 25 and b > r + 40)
        out.append((r, g, b, 0) if other and a > 0 else (r, g, b, a))
    res = Image.new("RGBA", img.size)
    res.putdata(out)
    return res


def bar(w, h, flip, S=2):
    """The glass bar along the top (flip False) or bottom of a screen: frosted white glass,
    a gloss band, an aqua edge and a soft shadow on the sky."""
    W, H = w * S, h * S
    sh_h = 10 * S
    body = H - sh_h
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    face = vgradient(W, body, [(0, (255, 255, 255, 236)), (0.5, (236, 247, 255, 214)),
                               (1, (206, 232, 252, 205))])
    gloss = vgradient(W, body // 2, [(0, (255, 255, 255, 150)), (1, (255, 255, 255, 0))])
    face.alpha_composite(gloss)
    d = ImageDraw.Draw(face)
    d.rectangle((0, body - 3 * S, W, body), fill=(40, 160, 235, 255))
    d.rectangle((0, body - 4 * S, W, body - 3 * S), fill=(255, 255, 255, 200))
    shadow = vgradient(W, sh_h, [(0, (0, 40, 90, 70)), (1, (0, 40, 90, 0))])
    img.alpha_composite(face, (0, 0))
    img.alpha_composite(shadow, (0, body))
    if flip:
        img = img.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
    return img.resize((w, h), Image.LANCZOS)


def video_icon(raw):
    """A glossy little screen with the sky on it and a glass play button."""
    S = 4
    W = 256 * S
    img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    x0, y0, x1, y1 = 18 * S, 46 * S, 238 * S, 196 * S
    # shadow
    sh = Image.new("L", (W, W), 0)
    ImageDraw.Draw(sh).rounded_rectangle((x0 + 4 * S, y0 + 12 * S, x1 + 2 * S, y1 + 16 * S), 22 * S, fill=110)
    sh = sh.filter(ImageFilter.GaussianBlur(9 * S))
    img.putalpha(sh)
    img = Image.merge("RGBA", (Image.new("L", (W, W), 0),) * 3 + (sh,))
    # frame
    frame = vgradient(x1 - x0, y1 - y0, [(0, (250, 252, 255, 255)), (0.5, (214, 226, 238, 255)),
                                         (1, (170, 186, 204, 255))])
    img.alpha_composite(with_alpha(frame, rounded_mask(x1 - x0, y1 - y0, 22 * S)), (x0, y0))
    # the sky in it
    sky = Image.open(os.path.join(raw, "bg-sky.png")).convert("RGBA")
    iw, ih = x1 - x0 - 24 * S, y1 - y0 - 24 * S
    sky = ImageOps.fit(sky, (iw, ih), Image.LANCZOS, centering=(0.6, 0.6))
    img.alpha_composite(with_alpha(sky, rounded_mask(iw, ih, 12 * S)), (x0 + 12 * S, y0 + 12 * S))
    # glass play button
    cx, cy, r = (x0 + x1) // 2, (y0 + y1) // 2, 44 * S
    btn = Image.new("RGBA", (2 * r, 2 * r), (0, 0, 0, 0))
    disc = vgradient(2 * r, 2 * r, [(0, (130, 220, 255, 240)), (1, (10, 100, 210, 240))])
    dm = Image.new("L", (2 * r, 2 * r), 0)
    ImageDraw.Draw(dm).ellipse((0, 0, 2 * r - 1, 2 * r - 1), fill=255)
    btn.alpha_composite(with_alpha(disc, dm))
    d = ImageDraw.Draw(btn)
    d.ellipse((0, 0, 2 * r - 1, 2 * r - 1), outline=(255, 255, 255, 230), width=3 * S)
    d.polygon([(r - 14 * S, r - 22 * S), (r - 14 * S, r + 22 * S), (r + 24 * S, r)], fill=(255, 255, 255, 255))
    gl = Image.new("L", (2 * r, 2 * r), 0)
    ImageDraw.Draw(gl).ellipse((10 * S, 4 * S, 2 * r - 10 * S, r), fill=120)
    gl = gl.filter(ImageFilter.GaussianBlur(3 * S))
    shine = Image.new("RGBA", (2 * r, 2 * r), (255, 255, 255, 0))
    shine.putalpha(ImageChops.multiply(gl, dm))
    btn.alpha_composite(shine)
    img.alpha_composite(btn, (cx - r, cy - r))
    # gloss over the frame's top
    g = Image.new("L", (x1 - x0, y1 - y0), 0)
    ImageDraw.Draw(g).rounded_rectangle((4 * S, 4 * S, x1 - x0 - 4 * S, (y1 - y0) // 2), 18 * S, fill=70)
    g = g.filter(ImageFilter.GaussianBlur(4 * S))
    gloss = Image.new("RGBA", (x1 - x0, y1 - y0), (255, 255, 255, 0))
    gloss.putalpha(g)
    img.alpha_composite(gloss, (x0, y0))
    return img.resize((256, 256), Image.LANCZOS)


def bubble_plate(w, h, state, S=3):
    """The glass bubble behind a tile on hover or press, like a selected icon in 2007."""
    W, H = w * S, h * S
    r = 26 * S
    if state == "h":
        stops = [(0, (255, 255, 255, 200)), (0.5, (220, 244, 255, 150)), (1, (170, 226, 255, 170))]
        rim = (90, 190, 255, 230)
    else:
        stops = [(0, (190, 230, 255, 210)), (0.5, (120, 200, 250, 190)), (1, (80, 170, 240, 210))]
        rim = (30, 120, 220, 240)
    face = vgradient(W, H, stops)
    plate = with_alpha(face, rounded_mask(W, H, r))
    d = ImageDraw.Draw(plate)
    d.rounded_rectangle((0, 0, W - 1, H - 1), r, outline=rim, width=2 * S)
    d.rounded_rectangle((3 * S, 3 * S, W - 3 * S - 1, H - 3 * S - 1), r - 3 * S,
                        outline=(255, 255, 255, 170), width=S)
    # gloss on the upper half
    g = Image.new("L", (W, H), 0)
    ImageDraw.Draw(g).rounded_rectangle((6 * S, 6 * S, W - 6 * S, int(H * 0.42)), r - 6 * S, fill=110)
    g = g.filter(ImageFilter.GaussianBlur(4 * S))
    gl = Image.new("RGBA", (W, H), (255, 255, 255, 0))
    gl.putalpha(g)
    plate.alpha_composite(gl)
    return plate.resize((w, h), Image.LANCZOS)


def tiles(icon_imgs, out):
    w, h = TILE
    for name, icon in icon_imgs.items():
        def place(ic, size, dy=0):
            t = Image.new("RGBA", (w, h), (0, 0, 0, 0))
            s = premul_resize(ic, (size, size))
            t.alpha_composite(s, ((w - size) // 2, 14 + (TILE_ICON - size) // 2 + dy))
            return t
        n = place(icon, TILE_ICON)
        n.save(os.path.join(out, f"tile-{name}-n.png"), optimize=True)
        hv = bubble_plate(w, h, "h")
        hv.alpha_composite(place(glow(brighten(icon, 1.06), (255, 255, 255), 8, 1.6), TILE_ICON + 10, -3))
        hv.save(os.path.join(out, f"tile-{name}-h.png"), optimize=True)
        p = bubble_plate(w, h, "p")
        p.alpha_composite(place(brighten(icon, 0.9), TILE_ICON - 8, 4))
        p.save(os.path.join(out, f"tile-{name}-p.png"), optimize=True)
        place(gray(icon), TILE_ICON).save(os.path.join(out, f"tile-{name}-off.png"), optimize=True)


def mascots(raw, out):
    for name in ["mascot", "mascot-wave"]:
        im = Image.open(os.path.join(raw, f"{name}.png")).convert("RGB")
        cut = cutout(im, threshold=12, close=3, erode=1, soften=1.2, hard=70, chroma=12,
                     strict_below=0.12 if name == "mascot-wave" else None)
        cut = trim(cut, pad=8)
        k = 640 / max(cut.size)
        cut = premul_resize(cut, (round(cut.width * k), round(cut.height * k)))
        cut.save(os.path.join(out, f"{name}.png"), optimize=True)


def papers(raw, out):
    """The torn paper cut out of its gray background, at full size (for slicing)."""
    cuts = {}
    # (The raw tall sheet is the same gray as its background, so it can't be cut out
    # cleanly: tall panels are sliced from the wide sheet turned on its side.)
    for name, thr in [("wide", 6), ("strip", 6), ("note", 14)]:
        im = Image.open(os.path.join(raw, f"paper-{name}.png")).convert("RGB")
        k = 0.75 if name != "note" else 1.0
        im = im.resize((round(im.width * k), round(im.height * k)), Image.LANCZOS)
        cut = cutout(im, threshold=thr, close=2, erode=1, soften=0.8, shadow_gain=2.2, to_black=True,
                     hard=90, chroma=14)
        cut = levels(cut, 252)
        cuts[name] = trim(cut, pad=2, floor=40)
    cuts["tall"] = cuts["wide"].transpose(Image.Transpose.ROTATE_90)
    return cuts


def levels(img, white):
    """Lifts the paper's light gray to near white: the brightest tenth goes to `white`."""
    lum = sorted(ImageOps.grayscale(img.convert("RGB")).getdata())
    a = img.getchannel("A")
    top = lum[int(len(lum) * 0.9)]
    k = white / max(1, top)
    rgb = img.convert("RGB").point(lambda v: min(255, round(v * k)))
    rgb.putalpha(a)
    return rgb


def slice9(src, w, h, edge):
    """Stretches src to w x h, keeping the corners (edge pixels square) as they are."""
    sw, sh = src.size
    e = min(edge, w // 2, h // 2)
    E = edge
    out = Image.new("RGBA", (w, h), (0, 0, 0, 0))

    def put(box, dest):
        x0, y0, x1, y1 = box
        dx0, dy0, dx1, dy1 = dest
        if dx1 <= dx0 or dy1 <= dy0:
            return
        piece = src.crop((x0, y0, x1, y1))
        out.alpha_composite(premul_resize(piece, (dx1 - dx0, dy1 - dy0)), (dx0, dy0))

    put((0, 0, E, E), (0, 0, e, e))
    put((sw - E, 0, sw, E), (w - e, 0, w, e))
    put((0, sh - E, E, sh), (0, h - e, e, h))
    put((sw - E, sh - E, sw, sh), (w - e, h - e, w, h))
    put((E, 0, sw - E, E), (e, 0, w - e, e))
    put((E, sh - E, sw - E, sh), (e, h - e, w - e, h))
    put((0, E, E, sh - E), (0, e, e, h - e))
    put((sw - E, E, sw, sh - E), (w - e, e, w, h - e))
    put((E, E, sw - E, sh - E), (e, e, w - e, h - e))
    return out


def glass_plate(w, h, color, state, S=3):
    """A glossy glass pill for a button: its face, a rim, gloss on the top half, a glow at
    the bottom and a soft shadow (inside the picture, 6 px)."""
    top, mid, bot, rim, glow_c = GLASS[color]
    if state == "h":
        top = tuple(min(255, c + 25) for c in top)
        mid = tuple(min(255, c + 30) for c in mid)
        bot = tuple(min(255, c + 30) for c in bot)
    elif state == "p":
        top, mid, bot = tuple(round(c * 0.78) for c in top), tuple(round(c * 0.8) for c in mid), \
            tuple(round(c * 0.85) for c in bot)
    W, H = w * S, h * S
    pad = 5 * S
    pw, ph = W - 2 * pad, H - 2 * pad
    r = min(ph // 2, 22 * S)
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    # shadow
    sh = Image.new("L", (W, H), 0)
    off = S if state == "p" else 3 * S
    ImageDraw.Draw(sh).rounded_rectangle((pad, pad + off, pad + pw, pad + ph + off), r, fill=120)
    sh = sh.filter(ImageFilter.GaussianBlur(3 * S))
    img = Image.merge("RGBA", (Image.new("L", (W, H), 0),) * 3 + (sh,))
    dy = S if state == "p" else 0
    face = vgradient(pw, ph, [(0, top + (255,)), (0.5, mid + (255,)), (1, bot + (255,))])
    mask = rounded_mask(pw, ph, r)
    plate = with_alpha(face, mask)
    # the glow at the bottom
    gm = Image.new("L", (pw, ph), 0)
    ImageDraw.Draw(gm).ellipse((pw * 0.12, ph * 0.55, pw * 0.88, ph * 1.35), fill=150 if state != "p" else 70)
    gm = ImageChops.multiply(gm.filter(ImageFilter.GaussianBlur(ph * 0.18)), mask)
    gl = Image.new("RGBA", (pw, ph), glow_c + (0,))
    gl.putalpha(gm)
    plate.alpha_composite(gl)
    # gloss on the top half
    g = vgradient(pw - 6 * S, int(ph * 0.48), [(0, (255, 255, 255, 235 if state != "p" else 120)),
                                                (1, (255, 255, 255, 40 if state != "p" else 15))])
    g = with_alpha(g, rounded_mask(g.width, g.height, max(1, r - 3 * S)))
    plate.alpha_composite(g, (3 * S, 3 * S))
    d = ImageDraw.Draw(plate)
    d.rounded_rectangle((0, 0, pw - 1, ph - 1), r, outline=rim + (255,), width=max(1, round(1.6 * S)))
    d.rounded_rectangle((2 * S, 2 * S, pw - 2 * S - 1, ph - 2 * S - 1), r - 2 * S,
                        outline=(255, 255, 255, 110), width=S)
    img.alpha_composite(plate, (pad, pad + dy))
    return img.resize((w, h), Image.LANCZOS)


def dark_glass(w, h, S=2):
    W, H = w * S, h * S
    r = 26 * S
    pad = 8 * S
    pw, ph = W - 2 * pad, H - 2 * pad
    sh = Image.new("L", (W, H), 0)
    ImageDraw.Draw(sh).rounded_rectangle((pad + 2 * S, pad + 8 * S, pad + pw, pad + ph + 6 * S), r, fill=130)
    sh = sh.filter(ImageFilter.GaussianBlur(6 * S))
    img = Image.merge("RGBA", (Image.new("L", (W, H), 0),) * 3 + (sh,))
    face = vgradient(pw, ph, [(0, (40, 90, 150, 235)), (0.12, (16, 52, 104, 235)), (1, (6, 26, 64, 240))])
    mask = rounded_mask(pw, ph, r)
    plate = with_alpha(face, mask)
    g = vgradient(pw - 8 * S, 70 * S, [(0, (255, 255, 255, 90)), (1, (255, 255, 255, 0))])
    plate.alpha_composite(with_alpha(g, rounded_mask(g.width, g.height, r - 4 * S)), (4 * S, 4 * S))
    d = ImageDraw.Draw(plate)
    d.rounded_rectangle((0, 0, pw - 1, ph - 1), r, outline=(140, 210, 255, 200), width=2 * S)
    d.rounded_rectangle((3 * S, 3 * S, pw - 3 * S - 1, ph - 3 * S - 1), r - 3 * S, outline=(255, 255, 255, 50), width=S)
    img.alpha_composite(plate, (pad, pad))
    return img.resize((w, h), Image.LANCZOS)


def speech_bubble(w, h, S=3):
    """A white glossy speech bubble, its tail at the lower left (inside the picture)."""
    W, H = w * S, h * S
    tail = 60 * S
    bw, bh = W - 12 * S, H - tail - 12 * S
    r = min(bh // 2, 60 * S)
    m = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(m)
    d.rounded_rectangle((6 * S, 6 * S, 6 * S + bw, 6 * S + bh), r, fill=255)
    d.polygon([(70 * S, 6 * S + bh - 30 * S), (150 * S, 6 * S + bh - 10 * S), (20 * S, H - 8 * S)], fill=255)
    sh = m.filter(ImageFilter.GaussianBlur(6 * S)).point(lambda v: v * 90 // 255)
    sh = ImageChops.offset(sh, 3 * S, 7 * S)
    img = Image.merge("RGBA", (Image.new("L", (W, H), 0),) * 3 + (sh,))
    face = vgradient(W, H, [(0, (255, 255, 255, 255)), (0.7, (244, 250, 255, 255)), (1, (214, 236, 252, 255))])
    img.alpha_composite(with_alpha(face, m))
    edge = m.filter(ImageFilter.FIND_EDGES).filter(ImageFilter.MaxFilter(2 * S + 1))
    rim = Image.new("RGBA", (W, H), (60, 160, 235, 0))
    rim.putalpha(edge.point(lambda v: 220 if v > 40 else 0))
    img.alpha_composite(rim)
    return img.resize((w, h), Image.LANCZOS)


def lettering(text, size, out_path, palette="aqua"):
    """Glossy lettering: a vertical aqua gradient, a white gloss on the top half, a dark rim,
    a white outline and a soft shadow."""
    S = 2
    f = font(size * S)
    probe = ImageDraw.Draw(Image.new("L", (1, 1)))
    x0, y0, x1, y1 = probe.textbbox((0, 0), text, font=f, stroke_width=0)
    tw, th = x1 - x0, y1 - y0
    pad = 26 * S
    W, H = tw + 2 * pad, th + 2 * pad
    m = Image.new("L", (W, H), 0)
    ImageDraw.Draw(m).text((pad - x0, pad - y0), text, font=f, fill=255)
    outline = m.filter(ImageFilter.MaxFilter(2 * 4 * S + 1))
    rim = m.filter(ImageFilter.MaxFilter(2 * 1 * S + 1))
    sh = outline.filter(ImageFilter.GaussianBlur(5 * S)).point(lambda v: v * 150 // 255)
    sh = ImageChops.offset(sh, 2 * S, 5 * S)
    img = Image.merge("RGBA", (Image.new("L", (W, H), 10), Image.new("L", (W, H), 40),
                               Image.new("L", (W, H), 90), sh))
    white = Image.new("RGBA", (W, H), (255, 255, 255, 0))
    white.putalpha(outline)
    img.alpha_composite(white)
    if palette == "aqua":
        stops = [(0, (190, 245, 255, 255)), (0.45, (60, 190, 250, 255)), (0.55, (20, 140, 230, 255)),
                 (1, (10, 80, 180, 255))]
        rimc = (8, 60, 140, 255)
    else:
        stops = [(0, (230, 255, 190, 255)), (0.45, (130, 220, 60, 255)), (0.55, (80, 180, 30, 255)),
                 (1, (40, 120, 10, 255))]
        rimc = (30, 90, 10, 255)
    rimimg = Image.new("RGBA", (W, H), rimc[:3] + (0,))
    rimimg.putalpha(rim)
    img.alpha_composite(rimimg)
    ty0 = pad
    face = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    face.alpha_composite(vgradient(W, th, stops), (0, ty0))
    face.putalpha(ImageChops.multiply(face.getchannel("A"), m))
    img.alpha_composite(face)
    # gloss: a white band over the top half of the letters
    gm = Image.new("L", (W, H), 0)
    gm.paste(vgradient(W, th // 2, [(0, (255, 255, 255, 230)), (1, (255, 255, 255, 60))]).getchannel("A"),
             (0, ty0))
    gm = ImageChops.multiply(gm, m.filter(ImageFilter.MinFilter(2 * S + 1)))
    gl = Image.new("RGBA", (W, H), (255, 255, 255, 0))
    gl.putalpha(gm)
    img.alpha_composite(gl)
    img = img.resize((W // S, H // S), Image.LANCZOS)
    img.save(out_path, optimize=True)
    return img.size


def badge(out):
    w, h = 120, 52
    p = glass_plate(w, h, "red", "n")
    p.save(os.path.join(out, "badge.png"), optimize=True)


SIZED = re.compile(r"shared:img/((paper|note|strip|darkglass|bubble)-(\d+)-(\d+)|"
                   r"glass-(blue|green|gray|red)-(\d+)-(\d+)-([nhp]))\.png")


def sized_pieces(screens, cuts, out):
    wanted = set()
    for root, _dirs, files in os.walk(screens):
        for f in files:
            if f.endswith(".ron"):
                with open(os.path.join(root, f), encoding="utf-8") as fh:
                    for m in SIZED.finditer(fh.read()):
                        wanted.add(m.groups())
    for g in sorted(wanted, key=lambda t: t[0]):
        name = g[0]
        path = os.path.join(out, name + ".png")
        if g[1]:
            kind, w, h = g[1], int(g[2]), int(g[3])
            if kind == "paper":
                src = cuts["tall"] if h > w * 1.15 else cuts["wide"]
                img = slice9(src, w, h, 110)
            elif kind == "note":
                img = slice9(cuts["note"], w, h, 150)
            elif kind == "strip":
                img = slice9(cuts["strip"], w, h, 70)
            elif kind == "darkglass":
                img = dark_glass(w, h)
            else:
                img = speech_bubble(w, h)
        else:
            color, w, h, state = g[4], int(g[5]), int(g[6]), g[7]
            img = glass_plate(w, h, color, state)
        img.save(path, optimize=True)
    return len(wanted)


def addon_icons(out):
    """Icons for the games corner from the sample add-ons' own pictures, on a square."""
    for name, src in [("tricks", "tricks/img/chip.png"), ("daily", "daily_code/img/lock.png")]:
        im = Image.open(os.path.join(REPO, "addons", src)).convert("RGBA")
        side = max(im.size)
        sq = Image.new("RGBA", (side, side), (0, 0, 0, 0))
        sq.paste(im, ((side - im.width) // 2, (side - im.height) // 2))
        sq.save(os.path.join(out, f"icon-{name}.png"), optimize=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--raw", default=os.path.join(HERE, "raw"))
    ap.add_argument("--out", default=os.path.join(HERE, "build", "art"))
    ap.add_argument("--screens", default=os.path.join(HERE, "screens"))
    a = ap.parse_args()
    missing = [n for n in [f"bg-{b}.png" for b in BACKGROUNDS] + [f"icon-{i}.png" for i in ICONS] +
               ["mascot.png", "mascot-wave.png", "paper-wide.png", "paper-strip.png",
                "paper-note.png"] if not os.path.exists(os.path.join(a.raw, n))]
    if missing:
        sys.exit(f"prepare_art: missing in {a.raw}: {', '.join(missing)} (see PROMPTS.md)")
    if os.path.isdir(a.out):
        shutil.rmtree(a.out)
    os.makedirs(a.out)
    print("prepare_art: backgrounds", flush=True)
    backgrounds(a.raw, a.out)
    print("prepare_art: icons and tiles", flush=True)
    made = icons(a.raw, a.out)
    tiles(made, a.out)
    addon_icons(a.out)
    print("prepare_art: the mascot", flush=True)
    mascots(a.raw, a.out)
    print("prepare_art: lettering", flush=True)
    lettering(LOGO, 64, os.path.join(a.out, "logo.png"))
    for key, text in TITLES.items():
        lettering(text, 50, os.path.join(a.out, f"title-{key}.png"))
    badge(a.out)
    bar(1920, 128, False).save(os.path.join(a.out, "headbar.png"), optimize=True)
    bar(1920, 96, True).save(os.path.join(a.out, "footbar.png"), optimize=True)
    print("prepare_art: paper and glass", flush=True)
    cuts = papers(a.raw, a.out)
    n = sized_pieces(a.screens, cuts, a.out)
    print(f"prepare_art: {n} sized pieces; everything in {a.out}")


if __name__ == "__main__":
    main()
